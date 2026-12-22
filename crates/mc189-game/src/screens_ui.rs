//! Vanilla 1.8.9 pause / options / video / controls / mouse / language /
//! music-&-sounds / chat / snooper screens, rebuilt in original Rust on
//! egui 0.29. **Not wired yet**: `main.rs` declares
//! `mod screens_ui;` once the `play.rs` wiring lands (see
//! "Integrator wiring" at the bottom of this doc).
//!
//! All rendering/layout/interaction code here is original. The only
//! vanilla data used is (a) short English UI strings and lang keys
//! read from the user's own `en_US.lang` at runtime (with a built-in
//! English fallback table containing the same short labels), and
//! (b) at most two runtime-loaded PNGs decoded with the sanctioned
//! `mc189_render::atlas::decode_png` (never committed):
//! `textures/gui/widgets.png` (buttons/sliders) and
//! `textures/blocks/dirt.png` (screen background tiles).
//!
//! # Evidence (measured in the prepared asset tree, 2026-12)
//!
//! - `widgets.png` is 256x256 RGBA (colour type 6). Button rows are
//!   exactly 200x20 at `y=46` (disabled, mean interior ~42),
//!   `y=66` (normal, ~110), `y=86` (hover, pale blue-grey) — matching the measured
//!   layout.
//!   Buttons are drawn in two halves (`(0,row,w/2,20)` +
//!   `(200-w/2,row,w/2,20)`), so 98px and 150px buttons sample the
//!   texture edges correctly. Text colours (measured):
//!   normal `0xE0E0E0`, hover `0xFFFFA0`, disabled `0xA0A0A0`, drawn
//!   with a `(c & 0xFCFCFC) >> 2` shadow offset (+1,+1).
//! - Sliders: measured the drag mapping
//!   `value = clamp((mx - (x+4)) / (w-8))`, i.e. an 8px travel inset.
//!   Implemented as: dark track = two halves of the y=46 row, knob =
//!   8x20 slice `(0,66,8,20)` (normal) / `(0,86,8,20)` (hover/drag).
//!   Confidence MED (the notes list "thumb sprite" as an open
//!   differential; the 20x20 sprites at `(0,106)`/`(0,126)` are a
//!   globe icon button, unrelated, and bands at y=146+ are 40x20
//!   icon/check sprites, also unused here).
//! - Background: `textures/gui/options_background.png` exists (16x16)
//!   but is colour-type 3 (palette), which `decode_png` rejects, so
//!   the decodable `textures/blocks/dirt.png` (16x16 RGBA) is tiled
//!   at 32 GUI px with a `0x40` (64/255) tint — the vanilla
//!   `drawDefaultBackground` look (confidence MED-HIGH). Over a live
//!   world vanilla instead dims the world with a translucent
//!   gradient (`0xC0101010` -> `0xD0101010`); that is
//!   [`ScreenBackground::DimGradient`], selectable in
//!   [`ScreensUi::background`]. Default is `DirtTiles` per brief.
//! - Lang keys were extracted from
//!   `local-assets/vanilla-1.8.9/assets/minecraft/lang/en_US.lang`
//!   (75 locale files present). Notable corrections to earlier
//!   assumptions: pause title is `menu.game` = "Game menu";
//!   singleplayer quit is `menu.returnToMenu` = "Save and Quit to
//!   Title" (`menu.disconnect` = "Disconnect" is the multiplayer
//!   label); smooth lighting is `options.ao` (+ `.off/.min/.max`,
//!   three states) and clouds is `options.renderClouds` with **no**
//!   subkeys in en_US (values shown via `options.off` /
//!   `options.graphics.fast|fancy`); sound volumes are the nine
//!   `soundCategory.*` keys; there is **no** "Mouse Settings" or
//!   "Super Secret Settings" lang key (hardcoded strings in vanilla;
//!   absence verified by grep) and **no** resolution picker
//!   (window drag-resize is never
//!   persisted, startup size comes from CLI/`overrideWidth`).
//! - Keybind defaults are vanilla LWJGL codes from the
//!   measured table (WASD 17/30/31/32, jump 57/Space, sneak 42/LShift,
//!   sprint 29/LCtrl, attack/use/pick = mouse, hotbar 2-10, chat 20/T,
//!   command 53/`/`, screenshot F2, perspective F5, fullscreen F11).
//!   egui's `Key` has no modifier variants, hence the [`KeyBind`]
//!   `Shift`/`Ctrl`/`Mouse` special cases.
//!
//! # Text rendering
//!
//! All screen text draws through [`BitmapText`]: the vanilla bitmap
//! font (`ascii.png` cells at 1:1, `unicode_page_*.png` cells at
//! half scale, advances from `glyph_sizes.bin` via
//! `mc189_gui::font`), with the vanilla shadow pass at (+1,+1) GUI
//! px in `(c & 0xFCFCFC) >> 2` shading, the bold double-draw at
//! (+1,0) for `§l` glyphs, and `§` colour codes resolved through
//! the section palette. egui remains only for input/layout events
//! and for the fallback path taken when the bitmap assets cannot be
//! loaded at all (missing prepared tree), where the same strings
//! draw with egui's proportional font instead of vanishing.
//!
//! # Integrator wiring
//!
//! 1. `main.rs`: add `mod screens_ui;` next to `mod play;`. Until the
//!    call sites below land, mirror the `panorama` precedent with
//!    `#[allow(dead_code)]` on the declaration, and remove that allow
//!    once `draw` is called from `play.rs`.
//! 2. `PlayApp` fields: `settings: crate::screens_ui::GameSettings`
//!    (`GameSettings::new()`), `screens: crate::screens_ui::ScreensUi`
//!    (`ScreensUi::new()`), plus the resolved assets root already used
//!    by `load_atlas` (thread it through or recompute the same
//!    candidate list: `$CASCADE_ASSETS`, `local-assets/vanilla-1.8.9`,
//!    `../local-assets/vanilla-1.8.9`).
//! 3. In `update`, when `self.screens.is_open()`: skip gameplay input
//!    (movement, break/place, capture-click) and call
//!    `let action = self.screens.draw(ctx, &mut self.settings, &assets_root);`
//!    then match the returned [`UiAction`]:
//!    - `BackToGame`: re-grab the cursor (`grab_cursor`),
//!      `self.captured = true`.
//!    - `SaveAndQuitToTitle`: persist settings, then close the
//!      play window with the quit-to-title flag set (see
//!      `play.rs` `run`); `OpenToLan` / `OpenAchievements` /
//!      `OpenStats`: log-only stubs (no such screens in this
//!      slice), the pause screen stays open.
//!    - `SuperSecretSettings`: toggle your post-effect later; v1 no-op.
//!    - `ToggleFullscreen(on)`: send
//!      `ViewportCommand::Fullscreen(on)`.
//!    - `LanguageChanged(code)`: persist/log; the [`LangMap`] inside
//!      `ScreensUi` has already reloaded, all screens re-render in the
//!      new locale next frame.
//!    Navigation actions (`OpenOptions`, …) are informational: the
//!    unified `draw` has already switched screens internally.
//! 4. When closed and Escape is pressed (replace the current
//!    escape-releases-mouse branch): `self.screens.open(UiScreen::Pause)`
//!    and release the grab (`CursorGrab::None`, `CursorVisible(true)`,
//!    `self.captured = false`). While open, the unified `draw` handles
//!    Escape itself (cancel capture / Done / back-to-game).
//! 5. Apply settings live each frame (they are mutated during draw):
//!    `fov` -> `Camera.fov`; `render_distance` -> clamp your streaming
//!    radius to it; `graphics`/`smooth_lighting` -> reprepare chunks;
//!    `gui_scale` -> `ctx.set_zoom_factor(effective_gui_scale(..) as f32)`
//!    (this module assumes the caller sets egui zoom so 1 GUI px = 1
//!    egui point *before* zoom; all layout below is in GUI pixels);
//!    `invert_mouse_y`/`mouse_sensitivity` -> look (note play.rs
//!    currently hardcodes 0.0023 rad/count: sens=1.0 maps to that);
//!    `view_bobbing` -> hand bob enable; `keybinds` -> read movement
//!    keys from these binds instead of hardcoded W/A/S/D/Space
//!    (`KeyBind::Shift` sneak = `modifiers.shift`, `KeyBind::Ctrl`
//!    sprint = `modifiers.ctrl`); `max_framerate`/`use_vsync` ->
//!    frame pacing later (stored only in v1).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::epaint::{Vertex, WHITE_UV};
use eframe::egui::{
    pos2, vec2, Align2, Color32, ColorImage, Context, Event, FontId, Id, Key, LayerId, Mesh, Order,
    Painter, Pos2, Rect, Rounding, Shape, TextureHandle, TextureId, TextureOptions,
};
use mc189_gui::font::{
    glyph_dest_scale, glyph_left_trim, section_color, shadow_rgb, Font, GlyphPage, GLYPH_HEIGHT_PX,
    SHADOW_OFFSET_PX,
};
use mc189_render::atlas::decode_png;

// ---------------------------------------------------------------------------
// Constants (GUI pixels; the caller applies egui zoom — see module doc)
// ---------------------------------------------------------------------------

pub const BUTTON_W: f32 = 200.0;
pub const BUTTON_H: f32 = 20.0;
/// Row pitch: 20px button + 4px gap (vanilla).
pub const BUTTON_PITCH: f32 = 24.0;
/// Half-width column button (two-column options/video grid).
pub const HALF_BUTTON_W: f32 = 150.0;
/// Vanilla bitmap glyph height in GUI pixels (all screen text
/// draws at this size; see [`BitmapText`]).
pub const GUI_FONT_SIZE: f32 = GLYPH_HEIGHT_PX;

const SHEET: f32 = 256.0;
/// widgets.png button rows (texel y): disabled / normal / hover.
const ROW_DISABLED: f32 = 46.0;
const ROW_NORMAL: f32 = 66.0;
const ROW_HOVER: f32 = 86.0;
/// Slider knob slice width (texels), matching the measured w-8 travel.
const KNOB_W: f32 = 8.0;

const TEXT_NORMAL: (u8, u8, u8) = (224, 224, 224);
const TEXT_HOVER: (u8, u8, u8) = (255, 255, 160);
const TEXT_DISABLED: (u8, u8, u8) = (160, 160, 160);

// ---------------------------------------------------------------------------
// LangMap: runtime locale loading with en_US + built-in fallbacks
// ---------------------------------------------------------------------------

/// Locale string table. Resolution order in [`LangMap::get`]:
/// selected locale -> en_US file -> built-in English defaults ->
/// the key itself. Loaded once per selection from the prepared
/// assets (`assets/minecraft/lang/<locale>.lang`); `%%` sequences in
/// values are kept raw (callers composing labels do not `%`-format
/// these UI strings, matching how vanilla renders them).
#[derive(Clone, Debug)]
pub struct LangMap {
    locale: String,
    primary: HashMap<String, String>,
    english: HashMap<String, String>,
}

impl LangMap {
    /// Empty map (built-in English defaults only).
    pub fn new(locale: &str) -> LangMap {
        LangMap {
            locale: locale.to_string(),
            primary: HashMap::new(),
            english: HashMap::new(),
        }
    }

    /// Map from already-parsed tables (tests / custom asset sources).
    pub fn with_maps(
        locale: &str,
        primary: HashMap<String, String>,
        english: HashMap<String, String>,
    ) -> LangMap {
        LangMap {
            locale: locale.to_string(),
            primary,
            english,
        }
    }

    /// Load `locale` (+ en_US fallback) from `lang_dir`
    /// (`…/assets/minecraft/lang`). Missing files leave the maps
    /// empty; lookups still resolve through the built-in defaults.
    pub fn load(locale: &str, lang_dir: Option<&Path>) -> LangMap {
        let mut map = LangMap::new(locale);
        if let Some(dir) = lang_dir {
            map.english = read_lang_file(&dir.join("en_US.lang"));
            if locale != "en_US" {
                map.primary = read_lang_file(&dir.join(format!("{locale}.lang")));
            }
        }
        map
    }

    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// Look up `key`, falling back to `fallback` before the key itself.
    pub fn get_or<'a>(&'a self, key: &'a str, fallback: &'a str) -> &'a str {
        if let Some(v) = self.primary.get(key) {
            return v.as_str();
        }
        if let Some(v) = self.english.get(key) {
            return v.as_str();
        }
        if let Some(v) = default_en(key) {
            return v;
        }
        fallback
    }

    /// Look up `key`; returns the key itself when unknown everywhere.
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.get_or(key, key)
    }
}

impl Default for LangMap {
    fn default() -> LangMap {
        LangMap::new("en_US")
    }
}

fn read_lang_file(path: &Path) -> HashMap<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse_lang_text(&text),
        Err(_) => HashMap::new(),
    }
}

/// Parse `.lang` text: `key=value` lines, `#` comments and blank
/// lines skipped, both sides trimmed, later duplicates win.
pub fn parse_lang_text(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            out.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    out
}

/// Built-in English defaults: the exact en_US values for every key
/// these screens use (extracted from the user's lang file). Keeps
/// the screens readable when no asset tree is present.
pub fn default_en(key: &str) -> Option<&'static str> {
    Some(match key {
        "menu.game" => "Game menu",
        "menu.returnToGame" => "Back to Game",
        "gui.achievements" => "Achievements",
        "gui.stats" => "Statistics",
        "menu.returnToMenu" => "Save and Quit to Title",
        "menu.disconnect" => "Disconnect",
        "menu.shareToLan" => "Open to LAN",
        "menu.options" => "Options...",
        "gui.done" => "Done",
        "gui.cancel" => "Cancel",
        "gui.none" => "None",
        "options.title" => "Options",
        "options.fov" => "FOV",
        "options.difficulty" => "Difficulty",
        "options.difficulty.peaceful" => "Peaceful",
        "options.difficulty.easy" => "Easy",
        "options.difficulty.normal" => "Normal",
        "options.difficulty.hard" => "Hard",
        "options.difficulty.hardcore" => "Hardcore",
        "options.controls" => "Controls...",
        "options.video" => "Video Settings...",
        "options.videoTitle" => "Video Settings",
        "options.language" => "Language...",
        "options.languageWarning" => "Language translations may not be 100%% accurate",
        "options.sounds" => "Music & Sounds...",
        "options.sounds.title" => "Music & Sound Options",
        "options.chat.title" => "Chat Settings...",
        "options.skinCustomisation" => "Skin Customization...",
        "options.resourcepack" => "Resource Packs...",
        "options.stream" => "Broadcast Settings...",
        "options.snooper" => "Allow Snooper",
        "options.snooper.view" => "Snooper Settings...",
        "options.snooper.title" => "Machine Specs Collection",
        "options.snooper.desc" => "We want to collect information about your machine to help improve Minecraft by knowing what we can support and where the biggest problems are. All of this information is completely anonymous and viewable below. We promise we won't do anything bad with this data, but if you want to opt out then feel free to toggle it off!",
        "options.renderDistance" => "Render Distance",
        "options.graphics" => "Graphics",
        "options.graphics.fast" => "Fast",
        "options.graphics.fancy" => "Fancy",
        "options.guiScale" => "GUI Scale",
        "options.guiScale.auto" => "Auto",
        "options.guiScale.small" => "Small",
        "options.guiScale.normal" => "Normal",
        "options.guiScale.large" => "Large",
        "options.particles" => "Particles",
        "options.particles.all" => "All",
        "options.particles.decreased" => "Decreased",
        "options.particles.minimal" => "Minimal",
        "options.viewBobbing" => "View Bobbing",
        "options.invertMouse" => "Invert Mouse",
        "options.sensitivity" => "Sensitivity",
        "options.ao" => "Smooth Lighting",
        "options.ao.off" => "OFF",
        "options.ao.min" => "Minimum",
        "options.ao.max" => "Maximum",
        "options.renderClouds" => "Clouds",
        "options.advancedOpengl" => "Advanced OpenGL",
        "options.fboEnable" => "Enable FBOs",
        "options.postProcessEnable" => "Enable Post-Processing",
        "options.vbo" => "Use VBOs",
        "options.vsync" => "Use VSync",
        "options.fullscreen" => "Fullscreen",
        "options.framerateLimit" => "Max Framerate",
        "options.framerateLimit.max" => "Unlimited",
        "options.blockAlternatives" => "Alternate Blocks",
        "options.mipmapLevels" => "Mipmap Levels",
        "options.entityShadows" => "Entity Shadows",
        "options.anaglyph" => "3D Anaglyph",
        "options.touchscreen" => "Touchscreen Mode",
        "options.reducedDebugInfo" => "Reduced Debug Info",
        "options.forceUnicodeFont" => "Force Unicode Font",
        "options.gamma" => "Brightness",
        "options.saturation" => "Saturation",
        "options.on" => "ON",
        "options.off" => "OFF",
        "options.chat.visibility" => "Chat",
        "options.chat.visibility.full" => "Shown",
        "options.chat.visibility.system" => "Commands Only",
        "options.chat.visibility.hidden" => "Hidden",
        "options.chat.color" => "Colors",
        "options.chat.opacity" => "Opacity",
        "options.chat.links" => "Web Links",
        "options.chat.links.prompt" => "Prompt on Links",
        "options.chat.scale" => "Scale",
        "options.chat.width" => "Width",
        "options.chat.height.focused" => "Focused Height",
        "options.chat.height.unfocused" => "Unfocused Height",
        "soundCategory.master" => "Master Volume",
        "soundCategory.music" => "Music",
        "soundCategory.record" => "Jukebox/Noteblocks",
        "soundCategory.weather" => "Weather",
        "soundCategory.block" => "Blocks",
        "soundCategory.hostile" => "Hostile Creatures",
        "soundCategory.neutral" => "Friendly Creatures",
        "soundCategory.player" => "Players",
        "soundCategory.ambient" => "Ambient/Environment",
        "controls.title" => "Controls",
        "controls.reset" => "Reset",
        "controls.resetAll" => "Reset Keys",
        "key.mouseButton" => "Button %1$s",
        "key.attack" => "Attack/Destroy",
        "key.use" => "Use Item/Place Block",
        "key.pickItem" => "Pick Block",
        "key.forward" => "Walk Forwards",
        "key.back" => "Walk Backwards",
        "key.left" => "Strafe Left",
        "key.right" => "Strafe Right",
        "key.jump" => "Jump",
        "key.sneak" => "Sneak",
        "key.sprint" => "Sprint",
        "key.drop" => "Drop Item",
        "key.inventory" => "Inventory",
        "key.chat" => "Open Chat",
        "key.command" => "Open Command",
        "key.playerlist" => "List Players",
        "key.screenshot" => "Take Screenshot",
        "key.togglePerspective" => "Toggle Perspective",
        "key.fullscreen" => "Toggle Fullscreen",
        "key.hotbar.1" => "Hotbar Slot 1",
        "key.hotbar.2" => "Hotbar Slot 2",
        "key.hotbar.3" => "Hotbar Slot 3",
        "key.hotbar.4" => "Hotbar Slot 4",
        "key.hotbar.5" => "Hotbar Slot 5",
        "key.hotbar.6" => "Hotbar Slot 6",
        "key.hotbar.7" => "Hotbar Slot 7",
        "key.hotbar.8" => "Hotbar Slot 8",
        "key.hotbar.9" => "Hotbar Slot 9",
        _ => return None,
    })
}

/// One discoverable locale in the prepared assets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageInfo {
    /// Locale code = lang filename stem (e.g. `de_DE`). The file's
    /// own `language.code` is *not* trusted for loading (en_GB.lang
    /// claims `en_UK`); the stem is what vanilla loads by.
    pub code: String,
    pub name: String,
    pub region: String,
}

impl LanguageInfo {
    /// Vanilla-style row label: `English (US)`.
    pub fn display(&self) -> String {
        if self.region.is_empty() {
            self.code.clone()
        } else {
            format!("{} ({})", self.name, self.region)
        }
    }
}

/// Candidate lang directories under an assets root.
fn lang_dir_candidates(assets_root: &Path) -> Vec<PathBuf> {
    [
        "assets/minecraft/lang",
        "minecraft/lang",
        "lang",
        "assets/minecraft/lang",
    ]
    .iter()
    .map(|r| assets_root.join(r))
    .collect()
}

fn find_lang_dir(assets_root: &Path) -> Option<PathBuf> {
    lang_dir_candidates(assets_root)
        .into_iter()
        .find(|p| p.is_dir())
}

/// Enumerate `*.lang` files in the prepared assets (75 in the
/// bundled tree), reading only `language.name/region` per file.
/// Sorted by display name, then code.
pub fn discover_languages(assets_root: &Path) -> Vec<LanguageInfo> {
    let Some(dir) = find_lang_dir(assets_root) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("lang") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let table = read_lang_file(&path);
        let name = table
            .get("language.name")
            .cloned()
            .unwrap_or_else(|| stem.to_string());
        let region = table.get("language.region").cloned().unwrap_or_default();
        out.push(LanguageInfo {
            code: stem.to_string(),
            name,
            region,
        });
    }
    out.sort_by(|a, b| {
        a.display()
            .to_lowercase()
            .cmp(&b.display().to_lowercase())
            .then_with(|| a.code.cmp(&b.code))
    });
    out
}

// ---------------------------------------------------------------------------
// Setting enums (raw values match options.txt; cycles rebuild labels)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GraphicsMode {
    Fast,
    #[default]
    Fancy,
}

impl GraphicsMode {
    pub const ALL: [GraphicsMode; 2] = [GraphicsMode::Fast, GraphicsMode::Fancy];

    pub fn from_raw(raw: u8) -> GraphicsMode {
        match raw {
            0 => GraphicsMode::Fast,
            _ => GraphicsMode::Fancy,
        }
    }
    pub fn raw(self) -> u8 {
        match self {
            GraphicsMode::Fast => 0,
            GraphicsMode::Fancy => 1,
        }
    }
    pub fn cycle(self) -> GraphicsMode {
        match self {
            GraphicsMode::Fast => GraphicsMode::Fancy,
            GraphicsMode::Fancy => GraphicsMode::Fast,
        }
    }
    pub fn label_key(self) -> &'static str {
        match self {
            GraphicsMode::Fast => "options.graphics.fast",
            GraphicsMode::Fancy => "options.graphics.fancy",
        }
    }
}

/// Smooth lighting, `options.ao.*` (OFF / Minimum / Maximum).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SmoothLighting {
    Off,
    Minimum,
    #[default]
    Maximum,
}

impl SmoothLighting {
    pub const ALL: [SmoothLighting; 3] = [
        SmoothLighting::Off,
        SmoothLighting::Minimum,
        SmoothLighting::Maximum,
    ];

    pub fn from_raw(raw: u8) -> SmoothLighting {
        match raw {
            0 => SmoothLighting::Off,
            1 => SmoothLighting::Minimum,
            _ => SmoothLighting::Maximum,
        }
    }
    pub fn raw(self) -> u8 {
        self as u8
    }
    pub fn cycle(self) -> SmoothLighting {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(2);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
    pub fn label_key(self) -> &'static str {
        match self {
            SmoothLighting::Off => "options.ao.off",
            SmoothLighting::Minimum => "options.ao.min",
            SmoothLighting::Maximum => "options.ao.max",
        }
    }
}

/// Clouds (`options.renderClouds`; values reuse off/fast/fancy keys —
/// en_US has no `options.renderClouds.*` subkeys, verified).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CloudsMode {
    Off,
    Fast,
    #[default]
    Fancy,
}

impl CloudsMode {
    pub const ALL: [CloudsMode; 3] = [CloudsMode::Off, CloudsMode::Fast, CloudsMode::Fancy];

    pub fn from_raw(raw: u8) -> CloudsMode {
        match raw {
            0 => CloudsMode::Off,
            1 => CloudsMode::Fast,
            _ => CloudsMode::Fancy,
        }
    }
    pub fn raw(self) -> u8 {
        self as u8
    }
    pub fn cycle(self) -> CloudsMode {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(2);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
    pub fn label_key(self) -> &'static str {
        match self {
            CloudsMode::Off => "options.off",
            CloudsMode::Fast => "options.graphics.fast",
            CloudsMode::Fancy => "options.graphics.fancy",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ParticlesMode {
    #[default]
    All,
    Decreased,
    Minimal,
}

impl ParticlesMode {
    pub const ALL: [ParticlesMode; 3] = [
        ParticlesMode::All,
        ParticlesMode::Decreased,
        ParticlesMode::Minimal,
    ];

    pub fn from_raw(raw: u8) -> ParticlesMode {
        match raw {
            0 => ParticlesMode::All,
            1 => ParticlesMode::Decreased,
            _ => ParticlesMode::Minimal,
        }
    }
    pub fn raw(self) -> u8 {
        self as u8
    }
    pub fn cycle(self) -> ParticlesMode {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
    pub fn label_key(self) -> &'static str {
        match self {
            ParticlesMode::All => "options.particles.all",
            ParticlesMode::Decreased => "options.particles.decreased",
            ParticlesMode::Minimal => "options.particles.minimal",
        }
    }
}

/// GUI scale setting, raw 0..=3 (0 = Auto). Effective scale follows
/// [`auto_gui_scale`] / the literal value, as in `mc189-gui` screens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GuiScaleSetting {
    #[default]
    Auto,
    Small,
    Normal,
    Large,
}

impl GuiScaleSetting {
    pub const ALL: [GuiScaleSetting; 4] = [
        GuiScaleSetting::Auto,
        GuiScaleSetting::Small,
        GuiScaleSetting::Normal,
        GuiScaleSetting::Large,
    ];

    pub fn from_raw(raw: u8) -> GuiScaleSetting {
        match raw.min(3) {
            0 => GuiScaleSetting::Auto,
            1 => GuiScaleSetting::Small,
            2 => GuiScaleSetting::Normal,
            _ => GuiScaleSetting::Large,
        }
    }
    pub fn raw(self) -> u8 {
        self as u8
    }
    pub fn cycle(self) -> GuiScaleSetting {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
    pub fn label_key(self) -> &'static str {
        match self {
            GuiScaleSetting::Auto => "options.guiScale.auto",
            GuiScaleSetting::Small => "options.guiScale.small",
            GuiScaleSetting::Normal => "options.guiScale.normal",
            GuiScaleSetting::Large => "options.guiScale.large",
        }
    }
    /// Effective integer scale for a framebuffer size.
    pub fn effective(self, fb_w: u32, fb_h: u32) -> u32 {
        match self {
            GuiScaleSetting::Auto => auto_gui_scale(fb_w, fb_h),
            GuiScaleSetting::Small => 1,
            GuiScaleSetting::Normal => 2,
            GuiScaleSetting::Large => 3,
        }
    }
}

/// Largest scale keeping the scaled size at least 320x240 (vanilla
/// Auto rule). Delegates to the single shared implementation in
/// `mc189_gui::screens::gui_scale` (also used by `hud::gui_scale`).
pub fn auto_gui_scale(framebuffer_w: u32, framebuffer_h: u32) -> u32 {
    mc189_gui::screens::gui_scale(framebuffer_w, framebuffer_h, 0, false)
}

/// Options difficulty (Hardcore is a world-type flag, not cycled here).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Difficulty {
    Peaceful,
    Easy,
    #[default]
    Normal,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 4] = [
        Difficulty::Peaceful,
        Difficulty::Easy,
        Difficulty::Normal,
        Difficulty::Hard,
    ];

    pub fn from_raw(raw: u8) -> Difficulty {
        match raw.min(3) {
            0 => Difficulty::Peaceful,
            1 => Difficulty::Easy,
            2 => Difficulty::Normal,
            _ => Difficulty::Hard,
        }
    }
    pub fn raw(self) -> u8 {
        self as u8
    }
    pub fn cycle(self) -> Difficulty {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(2);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
    pub fn label_key(self) -> &'static str {
        match self {
            Difficulty::Peaceful => "options.difficulty.peaceful",
            Difficulty::Easy => "options.difficulty.easy",
            Difficulty::Normal => "options.difficulty.normal",
            Difficulty::Hard => "options.difficulty.hard",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatVisibility {
    #[default]
    Shown,
    CommandsOnly,
    Hidden,
}

impl ChatVisibility {
    pub const ALL: [ChatVisibility; 3] = [
        ChatVisibility::Shown,
        ChatVisibility::CommandsOnly,
        ChatVisibility::Hidden,
    ];

    pub fn cycle(self) -> ChatVisibility {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
    pub fn label_key(self) -> &'static str {
        match self {
            ChatVisibility::Shown => "options.chat.visibility.full",
            ChatVisibility::CommandsOnly => "options.chat.visibility.system",
            ChatVisibility::Hidden => "options.chat.visibility.hidden",
        }
    }
}

// ---------------------------------------------------------------------------
// Sound volumes + chat settings (stored; audio/chat consume later)
// ---------------------------------------------------------------------------

/// The nine `soundCategory.*` volumes, each 0..=1 (shown as %).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundVolumes {
    pub master: f32,
    pub music: f32,
    pub records: f32,
    pub weather: f32,
    pub blocks: f32,
    pub hostile: f32,
    pub friendly: f32,
    pub players: f32,
    pub ambient: f32,
}

/// (lang key, row order) for [`SoundVolumes`]: vanilla screen order.
pub const SOUND_CATEGORIES: [&str; 9] = [
    "soundCategory.master",
    "soundCategory.music",
    "soundCategory.block",
    "soundCategory.hostile",
    "soundCategory.neutral",
    "soundCategory.player",
    "soundCategory.ambient",
    "soundCategory.weather",
    "soundCategory.record",
];

impl Default for SoundVolumes {
    fn default() -> SoundVolumes {
        SoundVolumes {
            master: 1.0,
            music: 1.0,
            records: 1.0,
            weather: 1.0,
            blocks: 1.0,
            hostile: 1.0,
            friendly: 1.0,
            players: 1.0,
            ambient: 1.0,
        }
    }
}

impl SoundVolumes {
    pub fn get(&self, index: usize) -> f32 {
        match index {
            0 => self.master,
            1 => self.music,
            2 => self.blocks,
            3 => self.hostile,
            4 => self.friendly,
            5 => self.players,
            6 => self.ambient,
            7 => self.weather,
            _ => self.records,
        }
    }
    pub fn set(&mut self, index: usize, value: f32) {
        let v = value.clamp(0.0, 1.0);
        match index {
            0 => self.master = v,
            1 => self.music = v,
            2 => self.blocks = v,
            3 => self.hostile = v,
            4 => self.friendly = v,
            5 => self.players = v,
            6 => self.ambient = v,
            7 => self.weather = v,
            _ => self.records = v,
        }
    }
    pub fn clamp(&mut self) {
        for i in 0..9 {
            let v = self.get(i).clamp(0.0, 1.0);
            self.set(i, v);
        }
    }
}

/// Chat settings (`options.chat.*`), stored only in v1. Sliders are
/// 0..=1 (vanilla stores normalised values; display shows %).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatSettings {
    pub visibility: ChatVisibility,
    pub scale: f32,
    pub width: f32,
    pub opacity: f32,
    pub height_focused: f32,
    pub height_unfocused: f32,
    pub colors: bool,
    pub links: bool,
    pub links_prompt: bool,
}

impl Default for ChatSettings {
    fn default() -> ChatSettings {
        ChatSettings {
            visibility: ChatVisibility::Shown,
            scale: 1.0,
            width: 1.0,
            opacity: 1.0,
            height_focused: 1.0,
            height_unfocused: 1.0,
            colors: true,
            links: true,
            links_prompt: true,
        }
    }
}

impl ChatSettings {
    pub fn clamp(&mut self) {
        self.scale = self.scale.clamp(0.0, 1.0);
        self.width = self.width.clamp(0.0, 1.0);
        self.opacity = self.opacity.clamp(0.0, 1.0);
        self.height_focused = self.height_focused.clamp(0.0, 1.0);
        self.height_unfocused = self.height_unfocused.clamp(0.0, 1.0);
    }
}

// ---------------------------------------------------------------------------
// Keybinds
// ---------------------------------------------------------------------------

/// One binding. egui `Key` has no modifier variants and no mouse
/// buttons, hence the special cases: `Shift`/`Ctrl` are read by the
/// integrator from egui modifiers, `Mouse(n)` is the n-th pointer
/// button (0=primary/attack, 1=secondary/use, 2=middle/pick).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyBind {
    Unbound,
    Key(Key),
    Shift,
    Ctrl,
    Mouse(u8),
}

/// A rebindable action (controls-screen rows, in vanilla order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindTarget {
    Attack,
    Use,
    PickItem,
    Forward,
    Back,
    Left,
    Right,
    Jump,
    Sneak,
    Sprint,
    Drop,
    Inventory,
    Chat,
    Command,
    PlayerList,
    Screenshot,
    TogglePerspective,
    Fullscreen,
    Hotbar(usize),
}

impl BindTarget {
    /// Keyboard-rebindable rows in display order (mouse rows are
    /// shown fixed in v1). Hotbar slots expand to 1..=9.
    pub const KEYBOARD_ROWS: [BindTarget; 15] = [
        BindTarget::Forward,
        BindTarget::Back,
        BindTarget::Left,
        BindTarget::Right,
        BindTarget::Jump,
        BindTarget::Sneak,
        BindTarget::Sprint,
        BindTarget::Drop,
        BindTarget::Inventory,
        BindTarget::Chat,
        BindTarget::Command,
        BindTarget::PlayerList,
        BindTarget::Screenshot,
        BindTarget::TogglePerspective,
        BindTarget::Fullscreen,
    ];

    pub fn is_mouse_fixed(self) -> bool {
        matches!(
            self,
            BindTarget::Attack | BindTarget::Use | BindTarget::PickItem
        )
    }

    /// Lang key for the action name (`key.*`; hotbar from index).
    pub fn label_key(self) -> String {
        match self {
            BindTarget::Attack => "key.attack".to_string(),
            BindTarget::Use => "key.use".to_string(),
            BindTarget::PickItem => "key.pickItem".to_string(),
            BindTarget::Forward => "key.forward".to_string(),
            BindTarget::Back => "key.back".to_string(),
            BindTarget::Left => "key.left".to_string(),
            BindTarget::Right => "key.right".to_string(),
            BindTarget::Jump => "key.jump".to_string(),
            BindTarget::Sneak => "key.sneak".to_string(),
            BindTarget::Sprint => "key.sprint".to_string(),
            BindTarget::Drop => "key.drop".to_string(),
            BindTarget::Inventory => "key.inventory".to_string(),
            BindTarget::Chat => "key.chat".to_string(),
            BindTarget::Command => "key.command".to_string(),
            BindTarget::PlayerList => "key.playerlist".to_string(),
            BindTarget::Screenshot => "key.screenshot".to_string(),
            BindTarget::TogglePerspective => "key.togglePerspective".to_string(),
            BindTarget::Fullscreen => "key.fullscreen".to_string(),
            BindTarget::Hotbar(i) => format!("key.hotbar.{}", i + 1),
        }
    }
}

/// All keybinds with vanilla defaults (see module evidence).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keybinds {
    pub attack: KeyBind,
    pub use_item: KeyBind,
    pub pick_item: KeyBind,
    pub forward: KeyBind,
    pub back: KeyBind,
    pub left: KeyBind,
    pub right: KeyBind,
    pub jump: KeyBind,
    pub sneak: KeyBind,
    pub sprint: KeyBind,
    pub drop: KeyBind,
    pub inventory: KeyBind,
    pub chat: KeyBind,
    pub command: KeyBind,
    pub player_list: KeyBind,
    pub screenshot: KeyBind,
    pub toggle_perspective: KeyBind,
    pub fullscreen: KeyBind,
    pub hotbar: [KeyBind; 9],
}

impl Default for Keybinds {
    fn default() -> Keybinds {
        Keybinds {
            attack: KeyBind::Mouse(0),
            use_item: KeyBind::Mouse(1),
            pick_item: KeyBind::Mouse(2),
            forward: KeyBind::Key(Key::W),
            back: KeyBind::Key(Key::S),
            left: KeyBind::Key(Key::A),
            right: KeyBind::Key(Key::D),
            jump: KeyBind::Key(Key::Space),
            sneak: KeyBind::Shift,
            sprint: KeyBind::Ctrl,
            drop: KeyBind::Key(Key::Q),
            inventory: KeyBind::Key(Key::E),
            chat: KeyBind::Key(Key::T),
            command: KeyBind::Key(Key::Slash),
            player_list: KeyBind::Key(Key::Tab),
            screenshot: KeyBind::Key(Key::F2),
            toggle_perspective: KeyBind::Key(Key::F5),
            fullscreen: KeyBind::Key(Key::F11),
            hotbar: [
                KeyBind::Key(Key::Num1),
                KeyBind::Key(Key::Num2),
                KeyBind::Key(Key::Num3),
                KeyBind::Key(Key::Num4),
                KeyBind::Key(Key::Num5),
                KeyBind::Key(Key::Num6),
                KeyBind::Key(Key::Num7),
                KeyBind::Key(Key::Num8),
                KeyBind::Key(Key::Num9),
            ],
        }
    }
}

impl Keybinds {
    pub fn new() -> Keybinds {
        Keybinds::default()
    }

    pub fn reset(&mut self) {
        *self = Keybinds::default();
    }

    pub fn get(&self, target: BindTarget) -> KeyBind {
        match target {
            BindTarget::Attack => self.attack,
            BindTarget::Use => self.use_item,
            BindTarget::PickItem => self.pick_item,
            BindTarget::Forward => self.forward,
            BindTarget::Back => self.back,
            BindTarget::Left => self.left,
            BindTarget::Right => self.right,
            BindTarget::Jump => self.jump,
            BindTarget::Sneak => self.sneak,
            BindTarget::Sprint => self.sprint,
            BindTarget::Drop => self.drop,
            BindTarget::Inventory => self.inventory,
            BindTarget::Chat => self.chat,
            BindTarget::Command => self.command,
            BindTarget::PlayerList => self.player_list,
            BindTarget::Screenshot => self.screenshot,
            BindTarget::TogglePerspective => self.toggle_perspective,
            BindTarget::Fullscreen => self.fullscreen,
            BindTarget::Hotbar(i) => self.hotbar.get(i).copied().unwrap_or(KeyBind::Unbound),
        }
    }

    pub fn set(&mut self, target: BindTarget, bind: KeyBind) {
        match target {
            BindTarget::Attack => self.attack = bind,
            BindTarget::Use => self.use_item = bind,
            BindTarget::PickItem => self.pick_item = bind,
            BindTarget::Forward => self.forward = bind,
            BindTarget::Back => self.back = bind,
            BindTarget::Left => self.left = bind,
            BindTarget::Right => self.right = bind,
            BindTarget::Jump => self.jump = bind,
            BindTarget::Sneak => self.sneak = bind,
            BindTarget::Sprint => self.sprint = bind,
            BindTarget::Drop => self.drop = bind,
            BindTarget::Inventory => self.inventory = bind,
            BindTarget::Chat => self.chat = bind,
            BindTarget::Command => self.command = bind,
            BindTarget::PlayerList => self.player_list = bind,
            BindTarget::Screenshot => self.screenshot = bind,
            BindTarget::TogglePerspective => self.toggle_perspective = bind,
            BindTarget::Fullscreen => self.fullscreen = bind,
            BindTarget::Hotbar(i) => {
                if i < self.hotbar.len() {
                    self.hotbar[i] = bind;
                }
            }
        }
    }

    pub fn is_default(&self, target: BindTarget) -> bool {
        self.get(target) == Keybinds::default().get(target)
    }
}

/// Display name for one bind, vanilla-style (`LShift`, `LCtrl`,
/// `Button 1` via `key.mouseButton`, `None` via `gui.none`).
pub fn key_display(bind: KeyBind, lang: &LangMap) -> String {
    match bind {
        KeyBind::Unbound => lang.get("gui.none").to_string(),
        KeyBind::Shift => "LShift".to_string(),
        KeyBind::Ctrl => "LCtrl".to_string(),
        KeyBind::Mouse(n) => lang
            .get("key.mouseButton")
            .replace("%1$s", &(n as u32 + 1).to_string()),
        KeyBind::Key(key) => key_name(key),
    }
}

fn key_name(key: Key) -> String {
    match key {
        Key::Space => "Space".to_string(),
        Key::Escape => "Escape".to_string(),
        Key::Tab => "Tab".to_string(),
        Key::Backspace => "Backspace".to_string(),
        Key::Enter => "Enter".to_string(),
        Key::Delete => "Delete".to_string(),
        Key::Insert => "Insert".to_string(),
        Key::Home => "Home".to_string(),
        Key::End => "End".to_string(),
        Key::PageUp => "PageUp".to_string(),
        Key::PageDown => "PageDown".to_string(),
        Key::ArrowUp => "Up".to_string(),
        Key::ArrowDown => "Down".to_string(),
        Key::ArrowLeft => "Left".to_string(),
        Key::ArrowRight => "Right".to_string(),
        Key::Colon => ":".to_string(),
        Key::Comma => ",".to_string(),
        Key::Minus => "-".to_string(),
        Key::Period => ".".to_string(),
        Key::Slash => "/".to_string(),
        Key::Backslash => "\\".to_string(),
        Key::Semicolon => ";".to_string(),
        Key::Quote => "'".to_string(),
        Key::OpenBracket => "[".to_string(),
        Key::CloseBracket => "]".to_string(),
        Key::Backtick => "`".to_string(),
        Key::Equals => "=".to_string(),
        Key::Plus => "+".to_string(),
        Key::Pipe => "|".to_string(),
        Key::Questionmark => "?".to_string(),
        Key::Num0 => "0".to_string(),
        Key::Num1 => "1".to_string(),
        Key::Num2 => "2".to_string(),
        Key::Num3 => "3".to_string(),
        Key::Num4 => "4".to_string(),
        Key::Num5 => "5".to_string(),
        Key::Num6 => "6".to_string(),
        Key::Num7 => "7".to_string(),
        Key::Num8 => "8".to_string(),
        Key::Num9 => "9".to_string(),
        // Letters and F-keys: Debug names match ("A", "F5", ...).
        _ => format!("{key:?}"),
    }
}

/// Outcome of scanning captured key events while listening for a bind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureOutcome {
    /// Bind this key (first non-repeat key-down wins).
    Bind(KeyBind),
    /// Escape pressed: cancel, keep the old bind.
    Cancel,
    /// Nothing usable yet.
    None,
}

/// Pure event scan (integrator may also feed caller-collected events;
/// key-repeat events are ignored, Escape cancels). Note egui emits
/// no `Key` event for Shift/Ctrl alone, so modifiers cannot be
/// (re)bound by capture — the `Shift`/`Ctrl` defaults stand.
pub fn capture_from_events(events: &[Event]) -> CaptureOutcome {
    for event in events {
        if let Event::Key {
            key,
            pressed: true,
            repeat: false,
            ..
        } = event
        {
            if *key == Key::Escape {
                return CaptureOutcome::Cancel;
            }
            return CaptureOutcome::Bind(KeyBind::Key(*key));
        }
    }
    CaptureOutcome::None
}

// ---------------------------------------------------------------------------
// GameSettings
// ---------------------------------------------------------------------------

pub const FOV_MIN: f32 = 70.0;
pub const FOV_MAX: f32 = 110.0;
pub const FOV_DEFAULT: f32 = 70.0;
pub const MIN_RENDER_DISTANCE: i32 = 2;
pub const MAX_RENDER_DISTANCE: i32 = 32;
pub const MAX_MIPMAP_LEVELS: u8 = 4;
/// Max-framerate range/step; 260 displays as Unlimited.
pub const MIN_FRAMERATE: i32 = 10;
pub const MAX_FRAMERATE: i32 = 260;

/// All persisted client settings mutated live by these screens.
/// Vanilla applies options immediately (Done has no Cancel), so the
/// integrator reads this struct every frame — see module doc.
#[derive(Clone, Debug, PartialEq)]
pub struct GameSettings {
    /// Internal FOV degrees, 70..=110 (options.txt stores normalised
    /// `(fov-70)/40`; conversion helpers keep the same file math as
    /// `mc189-gui::screens`).
    pub fov: f32,
    pub render_distance: i32,
    pub graphics: GraphicsMode,
    pub smooth_lighting: SmoothLighting,
    pub clouds: CloudsMode,
    pub particles: ParticlesMode,
    pub mipmap_levels: u8,
    pub gui_scale: GuiScaleSetting,
    pub view_bobbing: bool,
    pub invert_mouse_y: bool,
    /// 0..=1 (options.txt `mouseSensitivity`).
    pub mouse_sensitivity: f32,
    pub difficulty: Difficulty,
    pub fullscreen: bool,
    pub use_vsync: bool,
    /// 10..=260 step 10; 260 = Unlimited.
    pub max_framerate: i32,
    pub use_vbo: bool,
    pub advanced_opengl: bool,
    pub enable_fbo: bool,
    pub alternate_blocks: bool,
    pub entity_shadows: bool,
    /// 0..=1 (`options.gamma`, "Brightness").
    pub brightness: f32,
    /// 0..=1 (`options.saturation`; default 1).
    pub saturation: f32,
    pub anaglyph_3d: bool,
    pub touchscreen: bool,
    pub reduced_debug_info: bool,
    pub force_unicode_font: bool,
    /// Locale code (lang filename stem), default `en_US`.
    pub language: String,
    pub snooper: bool,
    pub sounds: SoundVolumes,
    pub chat: ChatSettings,
    pub keybinds: Keybinds,
    /// Persisted renderer backend name (`"opengl"` or `"vulkan"`;
    /// see `mc189_render::backend::select_renderer`). Raw string as
    /// loaded/saved — selection (with its env override and
    /// invalid-value fallback) happens once at startup, so an
    /// unrecognized persisted value round-trips unchanged and is
    /// re-reported on every launch instead of being silently
    /// rewritten here.
    pub renderer: String,
}

impl Default for GameSettings {
    fn default() -> GameSettings {
        GameSettings {
            fov: FOV_DEFAULT,
            render_distance: 12,
            graphics: GraphicsMode::Fancy,
            smooth_lighting: SmoothLighting::Maximum,
            clouds: CloudsMode::Fancy,
            particles: ParticlesMode::All,
            mipmap_levels: MAX_MIPMAP_LEVELS,
            gui_scale: GuiScaleSetting::Auto,
            view_bobbing: true,
            invert_mouse_y: false,
            mouse_sensitivity: 0.5,
            difficulty: Difficulty::Normal,
            fullscreen: false,
            use_vsync: true,
            max_framerate: MAX_FRAMERATE,
            use_vbo: true,
            advanced_opengl: false,
            enable_fbo: true,
            alternate_blocks: true,
            entity_shadows: true,
            brightness: 0.5,
            saturation: 1.0,
            anaglyph_3d: false,
            touchscreen: false,
            reduced_debug_info: false,
            force_unicode_font: false,
            language: "en_US".to_string(),
            snooper: true,
            sounds: SoundVolumes::default(),
            chat: ChatSettings::default(),
            keybinds: Keybinds::default(),
            renderer: "opengl".to_string(),
        }
    }
}

impl GameSettings {
    pub fn new() -> GameSettings {
        GameSettings::default()
    }

    /// Enforce every range (also called at the top of each draw, so
    /// direct field writes by the integrator stay safe).
    pub fn clamp(&mut self) {
        self.fov = self.fov.clamp(FOV_MIN, FOV_MAX);
        self.render_distance = self
            .render_distance
            .clamp(MIN_RENDER_DISTANCE, MAX_RENDER_DISTANCE);
        self.clamp_mipmap();
        self.mouse_sensitivity = self.mouse_sensitivity.clamp(0.0, 1.0);
        self.brightness = self.brightness.clamp(0.0, 1.0);
        self.saturation = self.saturation.clamp(0.0, 1.0);
        self.max_framerate = framerate_clamped(self.max_framerate);
        self.sounds.clamp();
        self.chat.clamp();
    }

    fn clamp_mipmap(&mut self) {
        self.mipmap_levels = self.mipmap_levels.min(MAX_MIPMAP_LEVELS);
    }

    pub fn set_fov(&mut self, value: f32) {
        self.fov = value.clamp(FOV_MIN, FOV_MAX);
    }

    /// options.txt normalised FOV: 70 -> 0.0, 110 -> 1.0.
    pub fn fov_file(&self) -> f32 {
        (self.fov.clamp(FOV_MIN, FOV_MAX) - 70.0) / 40.0
    }

    pub fn set_fov_file(&mut self, file: f32) {
        self.fov = (file * 40.0 + 70.0).clamp(FOV_MIN, FOV_MAX);
    }

    pub fn set_render_distance(&mut self, value: i32) {
        self.render_distance = value.clamp(MIN_RENDER_DISTANCE, MAX_RENDER_DISTANCE);
    }

    pub fn set_mouse_sensitivity(&mut self, value: f32) {
        self.mouse_sensitivity = value.clamp(0.0, 1.0);
    }

    pub fn set_max_framerate(&mut self, value: i32) {
        self.max_framerate = framerate_clamped(value);
    }

    pub fn framerate_unlimited(&self) -> bool {
        self.max_framerate >= MAX_FRAMERATE
    }

    pub fn cycle_graphics(&mut self) {
        self.graphics = self.graphics.cycle();
    }
    pub fn cycle_smooth_lighting(&mut self) {
        self.smooth_lighting = self.smooth_lighting.cycle();
    }
    pub fn cycle_clouds(&mut self) {
        self.clouds = self.clouds.cycle();
    }
    pub fn cycle_particles(&mut self) {
        self.particles = self.particles.cycle();
    }
    pub fn cycle_gui_scale(&mut self) {
        self.gui_scale = self.gui_scale.cycle();
    }
    pub fn cycle_difficulty(&mut self) {
        self.difficulty = self.difficulty.cycle();
    }
    pub fn cycle_mipmap(&mut self) {
        self.mipmap_levels = if self.mipmap_levels >= MAX_MIPMAP_LEVELS {
            0
        } else {
            self.mipmap_levels + 1
        };
    }
}

/// Snap to the vanilla 10..=260 step-10 ladder.
pub fn framerate_clamped(value: i32) -> i32 {
    let snapped = MIN_FRAMERATE + ((value - MIN_FRAMERATE) / 10).max(0) * 10;
    snapped.clamp(MIN_FRAMERATE, MAX_FRAMERATE)
}

pub fn framerate_from_frac(frac: f32) -> i32 {
    let step = (frac.clamp(0.0, 1.0) * 25.0).round() as i32;
    (MIN_FRAMERATE + step * 10).clamp(MIN_FRAMERATE, MAX_FRAMERATE)
}

pub fn frac_from_framerate(value: i32) -> f32 {
    ((value - MIN_FRAMERATE) as f32 / (MAX_FRAMERATE - MIN_FRAMERATE) as f32).clamp(0.0, 1.0)
}

// ---------------------------------------------------------------------------
// Screen state + actions
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UiScreen {
    #[default]
    None,
    Pause,
    Options,
    Video,
    Controls,
    MouseSettings,
    Language,
    MusicSounds,
    Chat,
    Snooper,
    /// Player inventory (E key). Drawn by
    /// [`ScreensUi::draw_with_inventory`], which needs the live
    /// inventory the unified [`ScreensUi::draw`] cannot see.
    Inventory,
    /// Crafting-table container (3x3). Drawn by
    /// [`ScreensUi::draw_with_container`] (needs the open
    /// container state the unified [`ScreensUi::draw`] cannot see).
    CraftingTable,
    /// Chest / trapped chest / ender chest container.
    Chest,
    /// Furnace container (input/fuel/result).
    Furnace,
    /// Anvil container (repair / rename / combine). Drawn by
    /// [`ScreensUi::draw_with_container`] with an [`AnvilPanel`].
    Anvil,
    /// Generic container screen: the open container in
    /// `PlayApp::open_container` selects the panel kind (dispenser,
    /// dropper, hopper, enchanting table, brewing stand, beacon).
    Container,
}

/// Intent returned to the integrator. Navigation variants are
/// informational (unified `draw` already switched screens); the rest
/// need integrator action (see wiring note).
#[derive(Clone, Debug, PartialEq)]
pub enum UiAction {
    BackToGame,
    SaveAndQuitToTitle,
    OpenToLan,
    /// Achievements button (no achievements screen in this slice;
    /// informational stub, the pause screen stays up).
    OpenAchievements,
    /// Statistics button (no stats screen in this slice;
    /// informational stub, the pause screen stays up).
    OpenStats,
    OpenOptions,
    OpenVideoSettings,
    OpenControls,
    OpenMouseSettings,
    OpenLanguage,
    OpenMusicSounds,
    OpenChatSettings,
    OpenSnooperSettings,
    /// Super Secret Settings button (shader-cycle easter egg; v1 no-op).
    SuperSecretSettings,
    /// Resource Packs... button (no pack screen here; v1 no-op,
    /// screen stays on Options).
    OpenResourcePacks,
    /// Fullscreen toggle clicked (integrator applies the viewport cmd).
    ToggleFullscreen(bool),
    /// A language row was selected (`LangMap` already reloaded).
    LanguageChanged(String),
    /// Done / Escape-back was activated (screen already popped).
    Done,
}

/// Screen background (see module evidence).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenBackground {
    /// Tiled dirt darkened by 0x40 (vanilla no-world menus).
    #[default]
    DirtTiles,
    /// Translucent dark gradient over the live world (vanilla pause).
    DimGradient,
}

/// Screen state + lazily loaded textures/lang. Own one in the app.
pub struct ScreensUi {
    pub screen: UiScreen,
    /// Screen background mode (default `DirtTiles`).
    pub background: ScreenBackground,
    back_stack: Vec<UiScreen>,
    listening: Option<BindTarget>,
    dragging: Option<&'static str>,
    scroll_controls: f32,
    scroll_language: f32,
    /// Vanilla bitmap font cache (ascii sheet tex + lazy unicode
    /// pages); every text draw on these screens goes through it.
    pub bitmap: BitmapText,
    // Runtime-loaded textures (hud.rs load-once pattern).
    widgets: Option<TextureHandle>,
    widgets_tried: bool,
    dirt: Option<TextureHandle>,
    dirt_tried: bool,
    inventory_bg: Option<TextureHandle>,
    inventory_bg_tried: bool,
    creative_bg: Option<TextureHandle>,
    creative_bg_tried: bool,
    crafting_bg: Option<TextureHandle>,
    crafting_bg_tried: bool,
    chest_bg: Option<TextureHandle>,
    chest_bg_tried: bool,
    furnace_bg: Option<TextureHandle>,
    furnace_bg_tried: bool,
    dispenser_bg: Option<TextureHandle>,
    dispenser_bg_tried: bool,
    hopper_bg: Option<TextureHandle>,
    hopper_bg_tried: bool,
    anvil_bg: Option<TextureHandle>,
    anvil_bg_tried: bool,
    enchanting_bg: Option<TextureHandle>,
    enchanting_bg_tried: bool,
    brewing_bg: Option<TextureHandle>,
    brewing_bg_tried: bool,
    beacon_bg: Option<TextureHandle>,
    beacon_bg_tried: bool,
    /// Creative-grid page (45 entries per page, wheel-scrolled).
    inv_creative_page: usize,
    // Runtime-loaded locale.
    lang: LangMap,
    lang_loaded_locale: String,
    lang_tried: bool,
    languages: Vec<LanguageInfo>,
    languages_tried: bool,
}

impl Default for ScreensUi {
    fn default() -> ScreensUi {
        ScreensUi::new()
    }
}

impl ScreensUi {
    pub fn new() -> ScreensUi {
        ScreensUi {
            screen: UiScreen::None,
            background: ScreenBackground::DirtTiles,
            back_stack: Vec::new(),
            listening: None,
            dragging: None,
            scroll_controls: 0.0,
            scroll_language: 0.0,
            bitmap: BitmapText::new(),
            widgets: None,
            widgets_tried: false,
            dirt: None,
            dirt_tried: false,
            inventory_bg: None,
            inventory_bg_tried: false,
            creative_bg: None,
            creative_bg_tried: false,
            crafting_bg: None,
            crafting_bg_tried: false,
            chest_bg: None,
            chest_bg_tried: false,
            furnace_bg: None,
            furnace_bg_tried: false,
            dispenser_bg: None,
            dispenser_bg_tried: false,
            hopper_bg: None,
            hopper_bg_tried: false,
            anvil_bg: None,
            anvil_bg_tried: false,
            enchanting_bg: None,
            enchanting_bg_tried: false,
            brewing_bg: None,
            brewing_bg_tried: false,
            beacon_bg: None,
            beacon_bg_tried: false,
            inv_creative_page: 0,
            lang: LangMap::new("en_US"),
            lang_loaded_locale: String::new(),
            lang_tried: false,
            languages: Vec::new(),
            languages_tried: false,
        }
    }

    pub fn screen(&self) -> UiScreen {
        self.screen
    }

    pub fn is_open(&self) -> bool {
        self.screen != UiScreen::None
    }

    pub fn listening(&self) -> Option<BindTarget> {
        self.listening
    }

    pub fn lang(&self) -> &LangMap {
        &self.lang
    }

    /// Show `screen` (pushes the current screen for Done/Escape-back).
    pub fn open(&mut self, screen: UiScreen) {
        if screen == self.screen {
            return;
        }
        if self.screen != UiScreen::None {
            self.back_stack.push(self.screen);
        }
        self.screen = screen;
        self.listening = None;
        self.dragging = None;
    }

    /// Close all screens (no action returned).
    pub fn close(&mut self) {
        self.screen = UiScreen::None;
        self.back_stack.clear();
        self.listening = None;
        self.dragging = None;
    }

    /// Pop to the previous screen; closes when the stack is empty.
    /// Pure transition (tested); draw paths call this on Done/Escape.
    pub fn done_target(&mut self) -> UiScreen {
        self.listening = None;
        self.dragging = None;
        self.screen = self.back_stack.pop().unwrap_or(UiScreen::None);
        self.screen
    }

    // -- asset loading -----------------------------------------------------

    fn ensure_assets(&mut self, ctx: &Context, assets_root: &Path, locale: &str) {
        if !self.widgets_tried {
            self.widgets_tried = true;
            self.widgets =
                load_texture_from(ctx, "mc189-screens-widgets", assets_root, "gui/widgets.png");
        }
        if !self.dirt_tried {
            self.dirt_tried = true;
            self.dirt =
                load_texture_from(ctx, "mc189-screens-dirt", assets_root, "blocks/dirt.png");
        }
        if !self.inventory_bg_tried {
            self.inventory_bg_tried = true;
            self.inventory_bg = load_texture_from(
                ctx,
                "mc189-screens-inventory",
                assets_root,
                "gui/container/inventory.png",
            );
        }
        if !self.creative_bg_tried {
            self.creative_bg_tried = true;
            self.creative_bg = load_texture_from(
                ctx,
                "mc189-screens-creative",
                assets_root,
                "gui/container/creative_inventory/tab_items.png",
            );
        }
        if !self.crafting_bg_tried {
            self.crafting_bg_tried = true;
            self.crafting_bg = load_texture_from(
                ctx,
                "mc189-screens-crafting-table",
                assets_root,
                "gui/container/crafting_table.png",
            );
        }
        if !self.chest_bg_tried {
            self.chest_bg_tried = true;
            self.chest_bg = load_texture_from(
                ctx,
                "mc189-screens-chest",
                assets_root,
                "gui/container/generic_54.png",
            );
        }
        if !self.furnace_bg_tried {
            self.furnace_bg_tried = true;
            self.furnace_bg = load_texture_from(
                ctx,
                "mc189-screens-furnace",
                assets_root,
                "gui/container/furnace.png",
            );
        }
        if !self.dispenser_bg_tried {
            self.dispenser_bg_tried = true;
            self.dispenser_bg = load_texture_from(
                ctx,
                "mc189-screens-dispenser",
                assets_root,
                "gui/container/dispenser.png",
            );
        }
        if !self.hopper_bg_tried {
            self.hopper_bg_tried = true;
            self.hopper_bg = load_texture_from(
                ctx,
                "mc189-screens-hopper",
                assets_root,
                "gui/container/hopper.png",
            );
        }
        if !self.anvil_bg_tried {
            self.anvil_bg_tried = true;
            self.anvil_bg = load_texture_from(
                ctx,
                "mc189-screens-anvil",
                assets_root,
                "gui/container/anvil.png",
            );
        }
        if !self.enchanting_bg_tried {
            self.enchanting_bg_tried = true;
            self.enchanting_bg = load_texture_from(
                ctx,
                "mc189-screens-enchanting",
                assets_root,
                "gui/container/enchanting_table.png",
            );
        }
        if !self.brewing_bg_tried {
            self.brewing_bg_tried = true;
            self.brewing_bg = load_texture_from(
                ctx,
                "mc189-screens-brewing",
                assets_root,
                "gui/container/brewing_stand.png",
            );
        }
        if !self.beacon_bg_tried {
            self.beacon_bg_tried = true;
            self.beacon_bg = load_texture_from(
                ctx,
                "mc189-screens-beacon",
                assets_root,
                "gui/container/beacon.png",
            );
        }
        if !self.lang_tried || self.lang_loaded_locale != locale {
            self.lang_tried = true;
            self.lang_loaded_locale = locale.to_string();
            self.lang = LangMap::load(locale, find_lang_dir(assets_root).as_deref());
        }
        if !self.languages_tried {
            self.languages_tried = true;
            self.languages = discover_languages(assets_root);
        }
    }
}

/// Candidate roots under an assets root (mirrors `hud.rs` discovery).
fn texture_candidates(assets_root: &Path, rel: &str) -> Vec<PathBuf> {
    [
        format!("assets/minecraft/textures/{rel}"),
        format!("minecraft/textures/{rel}"),
        format!("textures/{rel}"),
        rel.to_string(),
    ]
    .iter()
    .map(|r| assets_root.join(r))
    .collect()
}

fn load_texture_from(
    ctx: &Context,
    name: &str,
    assets_root: &Path,
    rel: &str,
) -> Option<TextureHandle> {
    for path in texture_candidates(assets_root, rel) {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(png) = decode_png(&bytes) else {
            continue;
        };
        let image = ColorImage::from_rgba_unmultiplied(
            [png.width as usize, png.height as usize],
            &png.pixels,
        );
        return Some(ctx.load_texture(name, image, TextureOptions::NEAREST));
    }
    None
}

// ---------------------------------------------------------------------------
// Pure draw helpers
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Bitmap font text drawing (vanilla glyphs via egui painter images)
// ---------------------------------------------------------------------------

/// One glyph prepared for drawing (metrics resolved up front so the
/// passes can borrow the texture caches mutably).
#[derive(Clone, Copy)]
struct BmpGlyphItem {
    page: GlyphPage,
    x_offset: f32,
    left_trim: f32,
    rect: mc189_gui::font::GlyphRect,
    bold: bool,
    color: (u8, u8, u8),
}

/// How [`BitmapText::draw_aligned`] anchors a string. Coordinates
/// are egui points; `unit` is points per GUI pixel (1.0 on the
/// screens, which lay out in GUI pixels under the caller's zoom).
#[derive(Clone, Copy)]
enum TextAnchor {
    LeftTop(f32, f32),
    CenterTop(f32, f32),
    Center(f32, f32),
    RightBottom(f32, f32),
}

/// Vanilla bitmap font renderer over an egui [`Painter`]: ascii
/// glyphs 1:1 from `font/ascii.png`, unicode glyphs at half scale
/// from lazily uploaded `unicode_page_*.png` textures, advances and
/// `§` style handling from [`mc189_gui::font::Font`]. Loaded once
/// per owner (failures cached); when the assets cannot be loaded it
/// falls back to egui proportional text so strings never vanish.
pub struct BitmapText {
    font: Option<Font>,
    tried: bool,
    tex_prefix: String,
    ascii_tex: Option<TextureHandle>,
    unicode_tex: HashMap<u8, Option<TextureHandle>>,
}

impl Default for BitmapText {
    fn default() -> BitmapText {
        BitmapText::new()
    }
}

impl BitmapText {
    pub fn new() -> BitmapText {
        BitmapText {
            font: None,
            tried: false,
            tex_prefix: "mc189-bitmap".to_string(),
            ascii_tex: None,
            unicode_tex: HashMap::new(),
        }
    }

    /// True when the bitmap font + ascii sheet are loaded.
    pub fn available(&self) -> bool {
        self.font.is_some() && self.ascii_tex.is_some()
    }

    /// Load the font for `assets_root` (once; later calls no-op).
    /// `tex_prefix` namespaces the egui texture names for this owner.
    pub fn ensure(&mut self, ctx: &Context, assets_root: &Path, tex_prefix: &str) {
        if self.tried {
            return;
        }
        self.tried = true;
        self.tex_prefix = tex_prefix.to_string();
        match Font::load(assets_root) {
            Ok(font) => self.font = Some(font),
            Err(e) => eprintln!(
                "cascade bitmap font: unavailable under {}: {e}",
                assets_root.display()
            ),
        }
        self.ascii_tex = load_texture_from(
            ctx,
            &format!("{tex_prefix}-ascii"),
            assets_root,
            "font/ascii.png",
        );
        if self.ascii_tex.is_none() {
            // Drawing would fall back anyway; keep width estimates
            // consistent with the fallback text path.
            self.font = None;
        }
    }

    /// Advance width of `text` in GUI pixels under the bitmap font
    /// (section codes zero-width, bold adds its +1 per glyph).
    /// Without a loaded font, a coarse per-char estimate sizes the
    /// fallback text boxes.
    pub fn width(&self, text: &str) -> f32 {
        match &self.font {
            Some(font) => font.string_width(text),
            None => text.chars().map(|c| if c == ' ' { 4.0 } else { 4.5 }).sum(),
        }
    }

    /// Wrap `text` to `max_width` GUI pixels (bitmap wrap when the
    /// font is loaded, the coarse char wrap otherwise).
    pub fn wrap(&self, text: &str, max_width: f32) -> Vec<String> {
        match &self.font {
            Some(font) => font.wrap_text(text, max_width),
            None => wrap_text(text, ((max_width.max(4.5)) / 4.5) as usize),
        }
    }

    fn glyph_items(&self, text: &str, base: (u8, u8, u8)) -> Vec<BmpGlyphItem> {
        let Some(font) = &self.font else {
            return Vec::new();
        };
        font.layout(text)
            .into_iter()
            .filter_map(|quad| {
                let rect = font.glyph_rect(quad.codepoint)?;
                let color = match quad.style.color {
                    Some(c) => section_color(c),
                    None => base,
                };
                Some(BmpGlyphItem {
                    page: rect.page,
                    x_offset: quad.x_offset,
                    left_trim: glyph_left_trim(quad.codepoint, &rect),
                    rect,
                    bold: quad.bold,
                    color,
                })
            })
            .collect()
    }

    fn glyph_texture(
        &mut self,
        ctx: &Context,
        item: &BmpGlyphItem,
    ) -> Option<(TextureId, f32, f32)> {
        match item.page {
            GlyphPage::Ascii => self.ascii_tex.as_ref().map(|t| (t.id(), 128.0, 128.0)),
            GlyphPage::Unicode(page) => {
                let prefix = self.tex_prefix.clone();
                let entry = self.unicode_tex.entry(page).or_insert_with(|| {
                    let font = self.font.as_ref()?;
                    let img = font.unicode_page(page)?;
                    let image = ColorImage::from_rgba_unmultiplied(
                        [img.width as usize, img.height as usize],
                        &img.rgba,
                    );
                    let tex = ctx.load_texture(
                        format!("{prefix}-unicode-{page:02x}"),
                        image,
                        TextureOptions::NEAREST,
                    );
                    Some(tex)
                });
                entry
                    .as_ref()
                    .map(|t| (t.id(), t.size_vec2().x.max(1.0), t.size_vec2().y.max(1.0)))
            }
        }
    }

    fn draw_line(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        origin_x: f32,
        origin_y: f32,
        unit: f32,
        line: &str,
        rgb: (u8, u8, u8),
        shadow: bool,
    ) {
        let items = self.glyph_items(line, rgb);
        // Passes: shadow (+1,+1), bold double-draw (+1,0) for bold
        // glyphs only, then the main pass.
        let mut passes: Vec<(f32, f32, bool, bool)> = Vec::new();
        if shadow {
            passes.push((SHADOW_OFFSET_PX.0, SHADOW_OFFSET_PX.1, false, true));
        }
        passes.push((1.0, 0.0, true, false));
        passes.push((0.0, 0.0, false, false));
        for &(ox, oy, bold_only, is_shadow) in &passes {
            for item in &items {
                if bold_only && !item.bold {
                    continue;
                }
                let Some((tex_id, tex_w, tex_h)) = self.glyph_texture(ctx, item) else {
                    continue;
                };
                let scale = glyph_dest_scale(item.page);
                let color = if is_shadow {
                    shadow_rgb(item.color)
                } else {
                    item.color
                };
                let uv = Rect::from_min_max(
                    pos2(item.rect.x as f32 / tex_w, item.rect.y as f32 / tex_h),
                    pos2(
                        (item.rect.x + item.rect.width) as f32 / tex_w,
                        (item.rect.y + item.rect.height) as f32 / tex_h,
                    ),
                );
                let dest = Rect::from_min_size(
                    pos2(
                        origin_x + (ox + item.x_offset + item.left_trim * scale) * unit,
                        origin_y + oy * unit,
                    ),
                    vec2(
                        item.rect.width as f32 * scale * unit,
                        item.rect.height as f32 * scale * unit,
                    ),
                );
                painter.image(
                    tex_id,
                    dest,
                    uv,
                    Color32::from_rgb(color.0, color.1, color.2),
                );
            }
        }
    }

    fn draw_aligned(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        anchor: TextAnchor,
        unit: f32,
        text: &str,
        rgb: (u8, u8, u8),
        shadow: bool,
    ) {
        if !unit.is_finite() || unit <= 0.0 {
            return;
        }
        for (i, line) in text.split('\n').enumerate() {
            let dy = i as f32 * 10.0 * unit;
            let w = self.width(line) * unit;
            // Centring uses vanilla integer halving: the string
            // width (an integer number of GUI px) is halved with
            // truncation before scaling, as in
            // `Gui.drawCenteredString`.
            let half_w = (self.width(line) / 2.0).trunc() * unit;
            let (x, y) = match anchor {
                TextAnchor::LeftTop(x, y) => (x, y + dy),
                TextAnchor::CenterTop(cx, y) => (cx - half_w, y + dy),
                TextAnchor::Center(cx, cy) => (cx - half_w, cy - GLYPH_HEIGHT_PX / 2.0 * unit + dy),
                TextAnchor::RightBottom(rx, by) => (rx - w, by - GLYPH_HEIGHT_PX * unit + dy),
            };
            if self.available() {
                self.draw_line(ctx, painter, x, y, unit, line, rgb, shadow);
            } else {
                // Missing-assets fallback: egui proportional text at
                // the same anchor/size, shadow pass included.
                let font = FontId::proportional(GLYPH_HEIGHT_PX * unit);
                if shadow {
                    painter.text(
                        pos2(x + unit, y + unit),
                        Align2::LEFT_TOP,
                        line,
                        font.clone(),
                        shadow_color(rgb),
                    );
                }
                painter.text(
                    pos2(x, y),
                    Align2::LEFT_TOP,
                    line,
                    font,
                    Color32::from_rgb(rgb.0, rgb.1, rgb.2),
                );
            }
        }
    }

    /// Draw `text` with its top-left at (`x`, `y`) points.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_left_top(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        x: f32,
        y: f32,
        unit: f32,
        text: &str,
        rgb: (u8, u8, u8),
        shadow: bool,
    ) {
        self.draw_aligned(
            ctx,
            painter,
            TextAnchor::LeftTop(x, y),
            unit,
            text,
            rgb,
            shadow,
        );
    }

    /// Draw `text` centred horizontally on `cx`, top edge at `y`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_centered_top(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        cx: f32,
        y: f32,
        unit: f32,
        text: &str,
        rgb: (u8, u8, u8),
        shadow: bool,
    ) {
        self.draw_aligned(
            ctx,
            painter,
            TextAnchor::CenterTop(cx, y),
            unit,
            text,
            rgb,
            shadow,
        );
    }

    /// Draw `text` centred on `center` (both axes).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_centered_at(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        center: Pos2,
        unit: f32,
        text: &str,
        rgb: (u8, u8, u8),
        shadow: bool,
    ) {
        self.draw_aligned(
            ctx,
            painter,
            TextAnchor::Center(center.x, center.y),
            unit,
            text,
            rgb,
            shadow,
        );
    }

    /// Draw `text` with its bottom-right corner at `pos`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_right_bottom(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        pos: Pos2,
        unit: f32,
        text: &str,
        rgb: (u8, u8, u8),
        shadow: bool,
    ) {
        self.draw_aligned(
            ctx,
            painter,
            TextAnchor::RightBottom(pos.x, pos.y),
            unit,
            text,
            rgb,
            shadow,
        );
    }
}

/// Measured slider mapping: `clamp((mx - (x+4)) / (w-8), 0, 1)`.
pub fn slider_frac_from_x(rect: Rect, mouse_x: f32) -> f32 {
    let travel = (rect.width() - KNOB_W).max(1.0);
    ((mouse_x - (rect.min.x + KNOB_W / 2.0)) / travel).clamp(0.0, 1.0)
}

/// In-world dim gradient colour at fraction `t` (0 = top, 1 =
/// bottom): `0xC0101010` -> `0xD0101010` with every channel lerped
/// (RGB is constant 16; alpha runs 192 -> 208).
pub fn dim_gradient_rgba(t: f32) -> (u8, u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    (lerp(16, 16), lerp(16, 16), lerp(16, 16), lerp(192, 208))
}

/// The in-world dim as a single gouraud-shaded quad: epaint's
/// equivalent of vanilla `Gui.drawGradientRect` with `0xC0101010`
/// on the top edge and `0xD0101010` on the bottom. Drawing it as
/// one mesh (per-vertex colour, linear interpolation) is required:
/// a stack of per-row bands overlaps by a pixel, so every shared
/// row blends twice and the backdrop comes out roughly one full dim
/// too dark.
pub fn dim_gradient_mesh(screen: Rect) -> Mesh {
    let (r, g, b, a_top) = dim_gradient_rgba(0.0);
    let (_, _, _, a_bottom) = dim_gradient_rgba(1.0);
    let top = Color32::from_rgba_unmultiplied(r, g, b, a_top);
    let bottom = Color32::from_rgba_unmultiplied(r, g, b, a_bottom);
    let vertex = |pos: Pos2, color: Color32| Vertex {
        pos,
        uv: WHITE_UV,
        color,
    };
    Mesh {
        indices: vec![0, 1, 2, 0, 2, 3],
        vertices: vec![
            vertex(screen.left_top(), top),
            vertex(screen.right_top(), top),
            vertex(screen.right_bottom(), bottom),
            vertex(screen.left_bottom(), bottom),
        ],
        texture_id: TextureId::default(),
    }
}

/// Vanilla text shadow colour: `(c & 0xFCFCFC) >> 2` per channel.
pub fn shadow_color(rgb: (u8, u8, u8)) -> Color32 {
    Color32::from_rgb(
        (rgb.0 & 0xFC) >> 2,
        (rgb.1 & 0xFC) >> 2,
        (rgb.2 & 0xFC) >> 2,
    )
}

/// Pause title glyph-top y in GUI pixels (vanilla
/// `drawCenteredString(..., width / 2, 40, 0xFFFFFF)`).
pub const PAUSE_TITLE_Y: f32 = 40.0;

/// Half-width pause column button width (vanilla 98px pair buttons,
/// left at `width/2 - 100`, right at `width/2 + 2`).
pub const PAUSE_HALF_BUTTON_W: f32 = 98.0;

/// Pure vanilla `GuiIngameMenu` geometry for a scaled screen of
/// `scaled_w` x `scaled_h` GUI pixels (integer halves/quarters, as
/// in vanilla): Back to Game `h/4+8` full width; Achievements /
/// Statistics `h/4+32` as a 98px pair; an empty row at `h/4+56`;
/// Options... / Open to LAN `h/4+80` as a 98px pair; Save and Quit
/// to Title `h/4+104` full width. Rects are relative to the screen
/// origin (add `screen.min` when drawing).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PauseLayout {
    pub title_y: f32,
    pub back_to_game: Rect,
    pub achievements: Rect,
    pub stats: Rect,
    pub options: Rect,
    pub share_to_lan: Rect,
    pub save_and_quit: Rect,
}

/// [`pause_layout`] for float GUI-pixel dimensions (truncated to
/// the integer scaled size first, matching vanilla int geometry).
pub fn pause_layout(scaled_w: f32, scaled_h: f32) -> PauseLayout {
    let w = scaled_w.max(0.0) as i32;
    let h = scaled_h.max(0.0) as i32;
    let half = w / 2;
    let quarter = h / 4;
    let rect =
        |x: i32, y: i32, bw: f32| Rect::from_min_size(pos2(x as f32, y as f32), vec2(bw, BUTTON_H));
    PauseLayout {
        title_y: PAUSE_TITLE_Y,
        back_to_game: rect(half - 100, quarter + 8, BUTTON_W),
        achievements: rect(half - 100, quarter + 32, PAUSE_HALF_BUTTON_W),
        stats: rect(half + 2, quarter + 32, PAUSE_HALF_BUTTON_W),
        options: rect(half - 100, quarter + 80, PAUSE_HALF_BUTTON_W),
        share_to_lan: rect(half + 2, quarter + 80, PAUSE_HALF_BUTTON_W),
        save_and_quit: rect(half - 100, quarter + 104, BUTTON_W),
    }
}

fn uv(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_max(
        pos2(x / SHEET, y / SHEET),
        pos2((x + w) / SHEET, (y + h) / SHEET),
    )
}

/// Centred shadowed bitmap text (button/slider labels, list rows).
/// `center` is the anchor point in screen points (1 unit = 1 GUI px
/// on these screens); the shadow pass offsets (+1,+1) GUI px.
fn shadowed_text(
    bitmap: &mut BitmapText,
    ctx: &Context,
    painter: &Painter,
    center: Pos2,
    text: &str,
    rgb: (u8, u8, u8),
) {
    bitmap.draw_centered_at(ctx, painter, center, 1.0, text, rgb, true);
}

/// Naive word wrap for the snooper description (painter text does
/// not wrap; width is estimated at ~0.55 * font size per char).
fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.chars().count() + 1 + word.chars().count() <= max_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

#[derive(Clone, Copy)]
struct FrameInput {
    pointer: Option<Pos2>,
    primary_pressed: bool,
    primary_down: bool,
    secondary_pressed: bool,
    middle_pressed: bool,
    shift: bool,
    scroll_y: f32,
}

fn frame_input(ctx: &Context) -> FrameInput {
    ctx.input(|i| FrameInput {
        pointer: i.pointer.latest_pos(),
        primary_pressed: i.pointer.primary_pressed(),
        primary_down: i.pointer.primary_down(),
        secondary_pressed: i.pointer.secondary_pressed(),
        middle_pressed: i
            .pointer
            .button_pressed(eframe::egui::PointerButton::Middle),
        shift: i.modifiers.shift,
        scroll_y: i.raw_scroll_delta.y,
    })
}

fn hovered(input: &FrameInput, rect: Rect) -> bool {
    input.pointer.map_or(false, |p| rect.contains(p))
}

/// Mouse-down click (vanilla GuiButton fires on press, not release).
fn clicked(input: &FrameInput, rect: Rect, enabled: bool) -> bool {
    enabled && input.primary_pressed && hovered(input, rect)
}

/// Draw one textured button face in two halves (edge-correct at any
/// width); flat fallback rects when no texture is loaded.
fn draw_button_face(
    painter: &Painter,
    tex: Option<&TextureHandle>,
    rect: Rect,
    row_y: f32,
    fallback: Color32,
) {
    match tex {
        Some(tex) => {
            let half = rect.width() / 2.0;
            let left = Rect::from_min_size(rect.min, vec2(half, rect.height()));
            let right = Rect::from_min_size(
                pos2(rect.min.x + half, rect.min.y),
                vec2(rect.width() - half, rect.height()),
            );
            painter.image(
                tex.id(),
                left,
                uv(0.0, row_y, half, BUTTON_H),
                Color32::WHITE,
            );
            painter.image(
                tex.id(),
                right,
                uv(
                    BUTTON_W - rect.width() + half,
                    row_y,
                    rect.width() - half,
                    BUTTON_H,
                ),
                Color32::WHITE,
            );
        }
        None => {
            painter.rect_filled(rect, Rounding::ZERO, fallback);
        }
    }
}

/// Button with centred shadowed label. Returns true on mouse-down
/// click while enabled. `id` is diagnostic (layout parity with the
/// `mc189-gui` widget ids); hit-testing uses `rect` directly.
fn widget_button(
    bitmap: &mut BitmapText,
    ctx: &Context,
    painter: &Painter,
    tex: Option<&TextureHandle>,
    input: &FrameInput,
    _id: &str,
    rect: Rect,
    label: &str,
    enabled: bool,
) -> bool {
    let is_hover = enabled && hovered(input, rect);
    let (row, rgb, fallback) = if !enabled {
        (ROW_DISABLED, TEXT_DISABLED, Color32::from_rgb(43, 43, 43))
    } else if is_hover {
        (ROW_HOVER, TEXT_HOVER, Color32::from_rgb(110, 110, 110))
    } else {
        (ROW_NORMAL, TEXT_NORMAL, Color32::from_rgb(80, 80, 80))
    };
    draw_button_face(painter, tex, rect, row, fallback);
    shadowed_text(bitmap, ctx, painter, rect.center(), label, rgb);
    clicked(input, rect, enabled)
}

/// Draw track+knob+label slider; returns the new fraction.
/// Dragging state lives in `ui.dragging` (vanilla sliders grab on
/// press anywhere in the rect and follow until release).
#[allow(clippy::too_many_arguments)]
fn widget_slider(
    bitmap: &mut BitmapText,
    ctx: &Context,
    painter: &Painter,
    tex: Option<&TextureHandle>,
    input: &FrameInput,
    dragging: &mut Option<&'static str>,
    id: &'static str,
    rect: Rect,
    frac: f32,
    label: &str,
) -> f32 {
    let mut value = frac.clamp(0.0, 1.0);
    if dragging.is_none() && input.primary_pressed && hovered(input, rect) {
        *dragging = Some(id);
    }
    if *dragging == Some(id) {
        if let Some(p) = input.pointer {
            value = slider_frac_from_x(rect, p.x);
        }
        if !input.primary_down {
            *dragging = None;
        }
    }
    let active = *dragging == Some(id) || hovered(input, rect);
    // Track: dark y=46 row in two halves. Knob: 8px y=66/y=86 slice.
    draw_button_face(
        painter,
        tex,
        rect,
        ROW_DISABLED,
        Color32::from_rgb(43, 43, 43),
    );
    let knob_x = rect.min.x + value * (rect.width() - KNOB_W);
    let knob = Rect::from_min_size(pos2(knob_x, rect.min.y), vec2(KNOB_W, rect.height()));
    match tex {
        Some(tex) => {
            let row = if active { ROW_HOVER } else { ROW_NORMAL };
            painter.image(
                tex.id(),
                knob,
                uv(0.0, row, KNOB_W, BUTTON_H),
                Color32::WHITE,
            );
        }
        None => {
            painter.rect_filled(
                knob,
                Rounding::ZERO,
                if active {
                    Color32::from_rgb(170, 170, 170)
                } else {
                    Color32::from_rgb(120, 120, 120)
                },
            );
        }
    }
    shadowed_text(bitmap, ctx, painter, rect.center(), label, TEXT_NORMAL);
    value
}

fn draw_background(
    painter: &Painter,
    dirt: Option<&TextureHandle>,
    mode: ScreenBackground,
    screen: Rect,
) {
    match mode {
        ScreenBackground::DirtTiles => match dirt {
            Some(tex) => {
                // 32px tiles tinted 0x40 (64/255), nearest-sampled.
                let tint = Color32::from_rgb(64, 64, 64);
                let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                let mut y = screen.min.y;
                while y < screen.max.y {
                    let mut x = screen.min.x;
                    while x < screen.max.x {
                        let tile = Rect::from_min_size(pos2(x, y), vec2(32.0, 32.0));
                        painter.image(tex.id(), tile, full, tint);
                        x += 32.0;
                    }
                    y += 32.0;
                }
            }
            None => {
                painter.rect_filled(screen, Rounding::ZERO, Color32::from_rgb(48, 48, 48));
            }
        },
        ScreenBackground::DimGradient => {
            // Vanilla in-world backdrop: one quad from 0xC0101010
            // (top) to 0xD0101010 (bottom) with per-vertex colour,
            // interpolated by the rasterizer.
            painter.add(Shape::mesh(dim_gradient_mesh(screen)));
        }
    }
}

/// Centred white shadowed screen title; `y` is the glyph top
/// (vanilla `drawCenteredString` semantics).
fn title(
    bitmap: &mut BitmapText,
    ctx: &Context,
    painter: &Painter,
    screen: Rect,
    y: f32,
    text: &str,
) {
    bitmap.draw_centered_top(
        ctx,
        painter,
        screen.center().x,
        y,
        1.0,
        text,
        (255, 255, 255),
        true,
    );
}

fn cell(x: f32, y: f32, w: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, BUTTON_H))
}

/// Two-column grid anchors: 150px columns at `cx-155` / `cx+5`.
fn half_cols(screen: Rect) -> (f32, f32) {
    let cx = screen.center().x;
    (cx - 155.0, cx + 5.0)
}

fn done_button(
    bitmap: &mut BitmapText,
    ctx: &Context,
    painter: &Painter,
    tex: Option<&TextureHandle>,
    input: &FrameInput,
    screen: Rect,
    label: &str,
) -> bool {
    let rect = cell(screen.center().x - 100.0, screen.max.y - 29.0, BUTTON_W);
    widget_button(bitmap, ctx, painter, tex, input, "done", rect, label, true)
}

fn cycle_label(lang: &LangMap, base_key: &str, value_key: &str) -> String {
    format!("{}: {}", lang.get(base_key), lang.get(value_key))
}

fn toggle_label(lang: &LangMap, base_key: &str, on: bool) -> String {
    let v = lang.get(if on { "options.on" } else { "options.off" });
    format!("{}: {}", lang.get(base_key), v)
}

// ---------------------------------------------------------------------------
// Screens (each draw_* also performs its internal navigation)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Player inventory screen (E key; survival + creative grids)
// ---------------------------------------------------------------------------
//
// Geometry measured from the local-assets background textures
// (`gui/container/inventory.png` 176x166 survival panel and
// `gui/container/creative_inventory/tab_items.png` 195x136 creative
// panel): slot cells are 18x18 on an 18px pitch, icons draw at
// cell+(1,1) at 16x16. Survival cells: armor column x=8,
// y=8/26/44/62 (window slots 5..8 top-to-bottom); 2x2 crafting
// x=88/106, y=18/36 (window slots 1..4); crafting result x=144,
// y=36 (window slot 0); main grid x=8.., y=84/102/120 (window
// slots 9..35); hotbar y=142 (window slots 36..44). Creative
// cells: grid x=9.., y=18/36/54/72/90 (9x5), hotbar y=112.

/// Survival inventory panel size (GUI px).
pub const INV_BG_W: f32 = 176.0;
/// Survival inventory panel height (GUI px).
pub const INV_BG_H: f32 = 166.0;
/// Creative inventory panel size (GUI px).
pub const CREATIVE_BG_W: f32 = 195.0;
/// Creative inventory panel height (GUI px).
pub const CREATIVE_BG_H: f32 = 136.0;
/// Slot cell pitch (GUI px) in both inventory panels.
pub const INV_PITCH: f32 = 18.0;

/// One inventory slot cell: player-window slot index plus its rect
/// in screen points (origin-relative to the panel helper below).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InventorySlotCell {
    /// Player-window slot (0 = crafting result, 1..=4 crafting,
    /// 5..=8 armor, 9..=35 main, 36..=44 hotbar).
    pub window_slot: i32,
    pub rect: Rect,
}

fn inv_cell(base: Pos2, x: f32, y: f32, window_slot: i32) -> InventorySlotCell {
    InventorySlotCell {
        window_slot,
        rect: Rect::from_min_size(pos2(base.x + x, base.y + y), vec2(INV_PITCH, INV_PITCH)),
    }
}

/// Survival inventory layout for a panel whose top-left is `bg_min`
/// (pure geometry; tested). Cell origins are the texture slot
/// pattern bounds (interior at +1), measured above.
pub fn inventory_survival_cells(bg_min: Pos2) -> Vec<InventorySlotCell> {
    let mut cells = Vec::with_capacity(41);
    cells.push(inv_cell(bg_min, 143.0, 35.0, 0));
    for i in 0..4 {
        let (cx, cy) = (
            87.0 + (i % 2) as f32 * INV_PITCH,
            25.0 + (i / 2) as f32 * INV_PITCH,
        );
        cells.push(inv_cell(bg_min, cx, cy, 1 + i));
    }
    for i in 0..4 {
        cells.push(inv_cell(bg_min, 7.0, 7.0 + i as f32 * INV_PITCH, 5 + i));
    }
    for i in 0..27 {
        let (cx, cy) = (
            7.0 + (i % 9) as f32 * INV_PITCH,
            83.0 + (i / 9) as f32 * INV_PITCH,
        );
        cells.push(inv_cell(bg_min, cx, cy, 9 + i));
    }
    for i in 0..9 {
        cells.push(inv_cell(bg_min, 7.0 + i as f32 * INV_PITCH, 141.0, 36 + i));
    }
    cells
}

/// Creative inventory cells: the 9x5 entry grid (indices 0..45,
/// window_slot -45-index as a private-space marker the caller
/// maps back to an entry index) plus the hotbar row (window
/// slots 36..44).
pub fn inventory_creative_cells(bg_min: Pos2) -> Vec<InventorySlotCell> {
    let mut cells = Vec::with_capacity(54);
    for i in 0..45 {
        let (cx, cy) = (
            8.0 + (i % 9) as f32 * INV_PITCH,
            17.0 + (i / 9) as f32 * INV_PITCH,
        );
        cells.push(inv_cell(bg_min, cx, cy, -1000 - i));
    }
    for i in 0..9 {
        cells.push(inv_cell(bg_min, 8.0 + i as f32 * INV_PITCH, 111.0, 36 + i));
    }
    cells
}

/// Window slot of the survival cell containing `pos`, if any.
pub fn inventory_window_slot_at(cells: &[InventorySlotCell], pos: Pos2) -> Option<i32> {
    cells
        .iter()
        .find(|c| c.window_slot >= 0 && c.rect.contains(pos))
        .map(|c| c.window_slot)
}

/// Entry index of the creative-grid cell containing `pos`, if any.
pub fn creative_entry_at(cells: &[InventorySlotCell], pos: Pos2) -> Option<usize> {
    cells
        .iter()
        .find(|c| c.window_slot < -100 && c.rect.contains(pos))
        .map(|c| (-1000 - c.window_slot) as usize)
}

/// Top-left of a `w`x`h` panel centred in `screen` (integer halves,
/// vanilla-style centring).
pub fn centered_panel_min(screen: Rect, w: f32, h: f32) -> Pos2 {
    pos2(
        screen.min.x + ((screen.width() as i32 - w as i32) / 2) as f32,
        screen.min.y + ((screen.height() as i32 - h as i32) / 2) as f32,
    )
}

/// Click intent returned by [`ScreensUi::draw_with_inventory`] for
/// the integrator to apply to the live inventory (this module
/// only hit-tests and draws).
#[derive(Clone, Debug, PartialEq)]
pub enum InventoryUiEvent {
    /// Apply one sim click (pickup/quick-move/swap/clone/throw)
    /// in player-window coordinates; window slot -999 = outside.
    Click {
        mode: mc189_sim::inventory::ClickMode,
        button: u8,
        window_slot: i32,
        hotbar_key: u8,
    },
    /// Creative grid entry clicked: give this stack (to cursor).
    CreativeGive(mc189_sim::inventory::ItemStack),
    /// Crafting result slot clicked: take the result onto the
    /// cursor if one exists (the sim crafting grid; no recipe
    /// table is wired in this slice, so this is display-only).
    TakeResult,
}

/// Pixel rect for one tab in the creative tab strips (26x24,
/// pitch 28, six per strip; cosmetic in this slice).
pub fn creative_tab_rect(bg_min: Pos2, top_strip: bool, index: usize) -> Rect {
    let y = if top_strip {
        bg_min.y - 24.0
    } else {
        bg_min.y + CREATIVE_BG_H
    };
    Rect::from_min_size(
        pos2(bg_min.x + 8.0 + index as f32 * 28.0, y),
        vec2(26.0, 24.0),
    )
}

/// Pure per-frame pointer facts used by [`inventory_click_intent`]
/// (kept independent of egui so click rules are directly testable).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InventoryPointerFrame {
    pub pointer: Option<Pos2>,
    pub primary_pressed: bool,
    pub secondary_pressed: bool,
    pub middle_pressed: bool,
    pub shift: bool,
}

/// Resolve one inventory-screen click into a [`InventoryUiEvent`]
/// without touching egui state. Precedence: creative entry give ->
/// number-key hotbar swap -> result/panel/outside click -> middle
/// clone. Clicks on the panel background (not a cell, not outside)
/// produce nothing.
pub fn inventory_click_intent(
    creative: bool,
    cells: &[InventorySlotCell],
    bg_rect: Rect,
    page: usize,
    creative_entries: &[mc189_sim::inventory::ItemStack],
    hotbar_key: Option<u8>,
    frame: &InventoryPointerFrame,
) -> Option<InventoryUiEvent> {
    use mc189_sim::inventory::ClickMode;
    let p = frame.pointer?;
    let entry_idx = if creative {
        creative_entry_at(cells, p)
    } else {
        None
    };
    let window_slot = inventory_window_slot_at(cells, p);
    if creative && frame.primary_pressed {
        if let Some(idx) = entry_idx {
            if let Some(stack) = creative_entries.get(page * 45 + idx) {
                return Some(InventoryUiEvent::CreativeGive(stack.clone()));
            }
        }
    }
    if let Some(key) = hotbar_key {
        if let Some(slot) = window_slot {
            return Some(InventoryUiEvent::Click {
                mode: ClickMode::SwapHotbar,
                button: 0,
                window_slot: slot,
                hotbar_key: key,
            });
        }
    }
    let (pressed, button) = if frame.primary_pressed {
        (true, 0u8)
    } else if frame.secondary_pressed {
        (true, 1u8)
    } else {
        (false, 0u8)
    };
    if pressed {
        if window_slot == Some(0) && !creative {
            Some(InventoryUiEvent::TakeResult)
        } else if let Some(slot) = window_slot {
            let mode = if frame.shift {
                ClickMode::QuickMove
            } else {
                ClickMode::Pickup
            };
            Some(InventoryUiEvent::Click {
                mode,
                button,
                window_slot: slot,
                hotbar_key: 0,
            })
        } else if !bg_rect.contains(p) {
            // Click outside the panel: drop the cursor stack.
            Some(InventoryUiEvent::Click {
                mode: ClickMode::Pickup,
                button,
                window_slot: -999,
                hotbar_key: 0,
            })
        } else {
            None
        }
    } else if frame.middle_pressed {
        window_slot.map(|slot| InventoryUiEvent::Click {
            mode: ClickMode::Clone,
            button: 0,
            window_slot: slot,
            hotbar_key: 0,
        })
    } else {
        None
    }
}

impl ScreensUi {
    /// Draw the E inventory screen over the live world (no
    /// full-screen dim, matching vanilla) and return at most one
    /// click intent for the integrator to apply. `creative`
    /// selects the creative panel + entry grid; `creative_entries`
    /// is the full registry entry list (paged 45 per page by
    /// wheel over the grid); `hotbar_key` is the resolved 0..=8
    /// hotbar-key press this frame (number-key swap).
    /// Escape closes via the returned `Done` action (the
    /// integrator stashes any cursor stack on close).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_with_inventory(
        &mut self,
        ctx: &Context,
        settings: &mut GameSettings,
        assets_root: &Path,
        inv: &mc189_sim::inventory::Inventory,
        crafting_result: Option<&mc189_sim::inventory::ItemStack>,
        creative: bool,
        creative_entries: &[mc189_sim::inventory::ItemStack],
        icons: &mut crate::hud::HudIcons,
        hotbar_key: Option<u8>,
    ) -> (Option<InventoryUiEvent>, Option<UiAction>) {
        self.ensure_assets(ctx, assets_root, &settings.language.clone());
        self.bitmap.ensure(ctx, assets_root, "mc189-screens-font");
        let input = frame_input(ctx);
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.done_target();
            return (None, Some(UiAction::Done));
        }
        let screen_rect = ctx.screen_rect();
        let painter = ctx.layer_painter(LayerId::new(
            Order::Foreground,
            Id::new("mc189-inventory-ui"),
        ));
        let (bg_w, bg_h) = if creative {
            (CREATIVE_BG_W, CREATIVE_BG_H)
        } else {
            (INV_BG_W, INV_BG_H)
        };
        let bg_min = centered_panel_min(screen_rect, bg_w, bg_h);
        let bg_rect = Rect::from_min_size(bg_min, vec2(bg_w, bg_h));
        // Wheel paging over the creative grid.
        if creative {
            let pages = creative_entries.len().div_ceil(45).max(1);
            if input.scroll_y != 0.0 {
                if let Some(p) = input.pointer {
                    if bg_rect.contains(p) {
                        let delta = if input.scroll_y > 0.0 { -1i32 } else { 1i32 };
                        let next = self.inv_creative_page as i32 + delta;
                        self.inv_creative_page = next.clamp(0, pages as i32 - 1) as usize;
                    }
                }
            }
            if self.inv_creative_page >= pages {
                self.inv_creative_page = pages - 1;
            }
        }
        let cells_layout = if creative {
            inventory_creative_cells(bg_min)
        } else {
            inventory_survival_cells(bg_min)
        };
        // --- click intent (hit-test before drawing so hover/drag
        // state is consistent within the frame) -------------------
        let pointer_frame = InventoryPointerFrame {
            pointer: input.pointer,
            primary_pressed: input.primary_pressed,
            secondary_pressed: input.secondary_pressed,
            middle_pressed: input.middle_pressed,
            shift: input.shift,
        };
        let event = inventory_click_intent(
            creative,
            &cells_layout,
            bg_rect,
            self.inv_creative_page,
            creative_entries,
            hotbar_key,
            &pointer_frame,
        );
        // --- panel background --------------------------------------
        let bg_tex = if creative {
            self.creative_bg.clone()
        } else {
            self.inventory_bg.clone()
        };
        match bg_tex {
            Some(tex) => {
                let uv = Rect::from_min_max(
                    pos2(0.0, 0.0),
                    pos2(
                        bg_w / tex.size_vec2().x.max(1.0),
                        bg_h / tex.size_vec2().y.max(1.0),
                    ),
                );
                painter.image(tex.id(), bg_rect, uv, Color32::WHITE);
            }
            None => {
                painter.rect_filled(bg_rect, Rounding::ZERO, Color32::from_rgb(198, 198, 198));
                painter.rect_stroke(
                    bg_rect,
                    Rounding::ZERO,
                    eframe::egui::Stroke::new(1.0_f32, Color32::BLACK),
                );
                for cell in &cells_layout {
                    painter.rect_stroke(
                        cell.rect,
                        Rounding::ZERO,
                        eframe::egui::Stroke::new(1.0_f32, Color32::from_rgb(85, 85, 85)),
                    );
                }
            }
        }
        if creative {
            // Tab strips (cosmetic in this slice: the first top
            // tab is shown selected, matching the capture).
            for i in 0..6 {
                let top = creative_tab_rect(bg_min, true, i);
                let bottom = creative_tab_rect(bg_min, false, i);
                for (rect, selected) in [(top, i == 0), (bottom, false)] {
                    painter.rect_filled(
                        rect,
                        Rounding::ZERO,
                        if selected {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(198, 198, 198)
                        },
                    );
                    painter.rect_stroke(
                        rect,
                        Rounding::ZERO,
                        eframe::egui::Stroke::new(1.0_f32, Color32::BLACK),
                    );
                }
            }
            self.bitmap.draw_left_top(
                ctx,
                &painter,
                bg_min.x + 8.0,
                bg_min.y + 6.0,
                1.0,
                "Building Blocks",
                (63, 63, 63),
                false,
            );
        } else {
            self.bitmap.draw_left_top(
                ctx,
                &painter,
                bg_min.x + 98.0,
                bg_min.y + 6.0,
                1.0,
                self.lang.get("container.crafting"),
                (63, 63, 63),
                false,
            );
        }
        // --- stacks --------------------------------------------------
        let stack_at = |window_slot: i32| -> Option<mc189_sim::inventory::ItemStack> {
            use mc189_sim::inventory::window_slot_to_inventory;
            match window_slot {
                0 => crafting_result.cloned(),
                _ => match window_slot_to_inventory(window_slot) {
                    Ok(mc189_sim::inventory::InvRef::Crafting(i)) => inv.crafting[i].clone(),
                    Ok(mc189_sim::inventory::InvRef::Armor(i)) => inv.armor[i].clone(),
                    Ok(mc189_sim::inventory::InvRef::Slot(i)) => {
                        inv.slots.get(i).cloned().flatten()
                    }
                    Err(_) => None,
                },
            }
        };
        let mut hovered_stack: Option<mc189_sim::inventory::ItemStack> = None;
        for cell in &cells_layout {
            let stack = if cell.window_slot < -100 {
                if creative {
                    let entry_no =
                        self.inv_creative_page * 45 + (-1000 - cell.window_slot) as usize;
                    creative_entries.get(entry_no).cloned()
                } else {
                    None
                }
            } else {
                stack_at(cell.window_slot)
            };
            let Some(stack) = stack.filter(|s| !s.is_empty()) else {
                continue;
            };
            if input.pointer.is_some_and(|p| cell.rect.contains(p)) {
                hovered_stack = Some(stack.clone());
            }
            draw_inv_stack(
                ctx,
                &painter,
                rect_icon(cell.rect),
                &stack,
                assets_root,
                icons,
                &mut self.bitmap,
            );
        }
        // Hover highlight (vanilla lightens the hovered slot).
        if let Some(p) = input.pointer {
            if let Some(cell) = cells_layout.iter().find(|c| c.rect.contains(p)) {
                painter.rect_filled(cell.rect, Rounding::ZERO, Color32::from_white_alpha(70));
            }
        }
        // Cursor stack follows the pointer.
        if let (Some(cursor), Some(p)) = (&inv.cursor, input.pointer) {
            if !cursor.is_empty() {
                let rect = Rect::from_min_size(pos2(p.x - 8.0, p.y - 8.0), vec2(16.0, 16.0));
                draw_inv_stack(
                    ctx,
                    &painter,
                    rect,
                    cursor,
                    assets_root,
                    icons,
                    &mut self.bitmap,
                );
            }
        }
        // Hover tooltip: stack display name.
        if let (Some(stack), Some(p)) = (hovered_stack, input.pointer) {
            let name = self.stack_display_name(&stack);
            let w = self.bitmap.width(&name) + 8.0;
            let tip = Rect::from_min_size(pos2(p.x + 12.0, p.y + 12.0), vec2(w, 18.0));
            painter.rect_filled(
                tip,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(16, 0, 16, 220),
            );
            self.bitmap.draw_left_top(
                ctx,
                &painter,
                tip.min.x + 4.0,
                tip.min.y + 5.0,
                1.0,
                &name,
                (255, 255, 255),
                false,
            );
        }
        (event, None)
    }

    /// Display name for a stack (lang key when the locale carries
    /// it, else the registry name title-cased).
    fn stack_display_name(&self, stack: &mc189_sim::inventory::ItemStack) -> String {
        let title = |raw: &str| {
            raw.split('_')
                .map(|word| {
                    let mut chars = word.chars();
                    match chars.next() {
                        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                        None => String::new(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        if stack.id == 0 {
            return String::new();
        }
        if stack.id <= 255 {
            if let Ok(b) = u8::try_from(stack.id) {
                if let Some(def) =
                    mc189_registry::VanillaRegistry::block(mc189_core::BlockId::new(b))
                {
                    let localized = self.lang.get(def.lang_key);
                    return if localized == def.lang_key {
                        title(def.name)
                    } else {
                        localized.to_string()
                    };
                }
            }
            return format!("Block {}", stack.id);
        }
        match mc189_registry::VanillaRegistry::item(mc189_core::ItemId::new(stack.id)) {
            Some(def) => {
                let localized = self.lang.get(def.lang_key);
                if localized == def.lang_key {
                    title(def.name)
                } else {
                    localized.to_string()
                }
            }
            None => format!("Item {}", stack.id),
        }
    }
}

// ---------------------------------------------------------------------------
// Container screens (crafting table, chest family, furnace, dispenser,
// hopper, enchanting table, brewing stand, beacon, anvil)
// ---------------------------------------------------------------------------
//
// Geometry measured from the local-assets background textures
// (`crafting_table.png`, `furnace.png`, `generic_54.png`,
// `dispenser.png`, `hopper.png`; 256x256 sheets, slot interiors are
// the 139-grey runs) and cross-checked against the reference
// captures (03 crafting table, 04 chest, 05 furnace). Slot cells
// here are the 18x18 pattern bounds (interior at +1), except the
// crafting/furnace result slots whose texture graphics are 26x26
// (interior 24x24, icon centred at +5). A single chest draws the
// bottom 168px of `generic_54.png` (176x222 panel for 54 slots),
// so its player-inventory rows sit 54px above their double-chest
// texture positions.

/// Which container panel a [`ScreensUi::draw_with_container`] draw
/// uses. The panel's slot geometry and background sheet come from
/// this kind; live contents and per-screen extras are separate
/// arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    CraftingTable,
    Chest,
    EnderChest,
    Furnace,
    /// Dispenser (23) / dropper (158): 9-slot 3x3, shared geometry.
    DispenserLike,
    /// Hopper (154): 5-slot row, shorter panel.
    HopperLike,
    /// Enchanting table (116): item + lapis slots and three offer
    /// buttons. Draws extras from an [`EnchantingPanel`].
    Enchanting,
    /// Brewing stand (117): three bottle slots, ingredient and fuel.
    BrewingStand,
    /// Beacon (138): 230x219 panel, payment slot, effect buttons.
    Beacon,
    /// Anvil (repair / rename / combine). Draws the anvil panel
    /// extras (name field, cost text, arrow overlay) from
    /// [`ContainerExtras::anvil`].
    Anvil,
}

/// Panel size (GUI px) per container kind.
pub fn container_panel_size(kind: ContainerKind) -> (f32, f32) {
    match kind {
        ContainerKind::CraftingTable
        | ContainerKind::Furnace
        | ContainerKind::DispenserLike
        | ContainerKind::Enchanting
        | ContainerKind::BrewingStand
        | ContainerKind::Anvil => (176.0, 166.0),
        ContainerKind::Chest | ContainerKind::EnderChest => (176.0, 168.0),
        ContainerKind::HopperLike => (176.0, 133.0),
        ContainerKind::Beacon => (230.0, 219.0),
    }
}

/// Texture source rect in texels (x0, y0, x1, y1) for a container
/// kind's background sheet.
pub fn container_texture_uv(kind: ContainerKind) -> (f32, f32, f32, f32) {
    match kind {
        ContainerKind::Chest | ContainerKind::EnderChest => (0.0, 54.0, 176.0, 222.0),
        ContainerKind::HopperLike => (0.0, 0.0, 176.0, 133.0),
        ContainerKind::Beacon => (0.0, 0.0, 230.0, 219.0),
        _ => (0.0, 0.0, 176.0, 166.0),
    }
}

/// One clickable/drawable container-screen slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerSlot {
    /// Index into the container's own slot list.
    Container(usize),
    /// Crafting/furnace result slot (26x26 graphic).
    Result,
    /// Player main-inventory storage index (9..=35).
    PlayerMain(usize),
    /// Player hotbar storage index (0..=8).
    PlayerHotbar(usize),
    /// Outside the panel (drop the cursor stack).
    Outside,
}

/// A container slot cell: slot identity plus its rect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContainerCell {
    pub slot: ContainerSlot,
    pub rect: Rect,
}

fn container_cell(base: Pos2, x: f32, y: f32, size: f32, slot: ContainerSlot) -> ContainerCell {
    ContainerCell {
        slot,
        rect: Rect::from_min_size(pos2(base.x + x, base.y + y), vec2(size, size)),
    }
}

fn player_container_cells(
    base: Pos2,
    x0: f32,
    main_y: f32,
    hotbar_y: f32,
    cells: &mut Vec<ContainerCell>,
) {
    for i in 0..27 {
        let (cx, cy) = (
            x0 + (i % 9) as f32 * INV_PITCH,
            main_y + (i / 9) as f32 * INV_PITCH,
        );
        cells.push(container_cell(
            base,
            cx,
            cy,
            INV_PITCH,
            ContainerSlot::PlayerMain(9 + i),
        ));
    }
    for i in 0..9 {
        cells.push(container_cell(
            base,
            x0 + i as f32 * INV_PITCH,
            hotbar_y,
            INV_PITCH,
            ContainerSlot::PlayerHotbar(i),
        ));
    }
}

/// Slot layout for a container panel whose top-left is `bg_min`
/// (pure geometry; tested). Player rows: crafting/furnace/
/// dispenser/enchanting/brewing main y=83, hotbar y=141; chest
/// (bottom-aligned in `generic_54.png`) main y=85, hotbar y=143;
/// hopper main y=50, hotbar y=108; beacon main y=136, hotbar y=194
/// with the 36px column offset of `ContainerBeacon`.
pub fn container_cells(kind: ContainerKind, bg_min: Pos2) -> Vec<ContainerCell> {
    let mut cells = Vec::new();
    let (player_x, main_y, hotbar_y) = match kind {
        ContainerKind::Chest | ContainerKind::EnderChest => (7.0, 85.0, 143.0),
        ContainerKind::HopperLike => (7.0, 50.0, 108.0),
        ContainerKind::Beacon => (35.0, 136.0, 194.0),
        _ => (7.0, 83.0, 141.0),
    };
    match kind {
        ContainerKind::CraftingTable => {
            for i in 0..9 {
                let (cx, cy) = (
                    29.0 + (i % 3) as f32 * INV_PITCH,
                    16.0 + (i / 3) as f32 * INV_PITCH,
                );
                cells.push(container_cell(
                    bg_min,
                    cx,
                    cy,
                    INV_PITCH,
                    ContainerSlot::Container(i),
                ));
            }
            cells.push(container_cell(
                bg_min,
                119.0,
                30.0,
                26.0,
                ContainerSlot::Result,
            ));
        }
        ContainerKind::Furnace => {
            cells.push(container_cell(
                bg_min,
                55.0,
                16.0,
                INV_PITCH,
                ContainerSlot::Container(0),
            ));
            cells.push(container_cell(
                bg_min,
                55.0,
                52.0,
                INV_PITCH,
                ContainerSlot::Container(1),
            ));
            cells.push(container_cell(
                bg_min,
                111.0,
                30.0,
                26.0,
                ContainerSlot::Result,
            ));
        }
        ContainerKind::Anvil => {
            // ContainerRepair slots (27,47) (76,47) (134,47);
            // cells are the 18x18 pattern bounds (slot - 1).
            cells.push(container_cell(
                bg_min,
                26.0,
                46.0,
                INV_PITCH,
                ContainerSlot::Container(0),
            ));
            cells.push(container_cell(
                bg_min,
                75.0,
                46.0,
                INV_PITCH,
                ContainerSlot::Container(1),
            ));
            cells.push(container_cell(
                bg_min,
                133.0,
                46.0,
                INV_PITCH,
                ContainerSlot::Result,
            ));
        }
        ContainerKind::Enchanting => {
            // ContainerEnchantment slots (15,47) and (35,47).
            cells.push(container_cell(
                bg_min,
                14.0,
                46.0,
                INV_PITCH,
                ContainerSlot::Container(0),
            ));
            cells.push(container_cell(
                bg_min,
                34.0,
                46.0,
                INV_PITCH,
                ContainerSlot::Container(1),
            ));
        }
        ContainerKind::BrewingStand => {
            // ContainerBrewingStand: bottles (56,46) (79,53) (102,46),
            // ingredient (79,17), fuel slot kept from the typed state.
            for (i, (x, y)) in [
                (56.0, 46.0),
                (79.0, 53.0),
                (102.0, 46.0),
                (79.0, 17.0),
                (17.0, 17.0),
            ]
            .into_iter()
            .enumerate()
            {
                cells.push(container_cell(
                    bg_min,
                    x - 1.0,
                    y - 1.0,
                    INV_PITCH,
                    ContainerSlot::Container(i),
                ));
            }
        }
        ContainerKind::Beacon => {
            // ContainerBeacon slot (136,110); pattern bounds at -1.
            cells.push(container_cell(
                bg_min,
                135.0,
                109.0,
                INV_PITCH,
                ContainerSlot::Container(0),
            ));
        }
        ContainerKind::Chest | ContainerKind::EnderChest => {
            for i in 0..27 {
                let (cx, cy) = (
                    7.0 + (i % 9) as f32 * INV_PITCH,
                    17.0 + (i / 9) as f32 * INV_PITCH,
                );
                cells.push(container_cell(
                    bg_min,
                    cx,
                    cy,
                    INV_PITCH,
                    ContainerSlot::Container(i),
                ));
            }
        }
        ContainerKind::DispenserLike => {
            for i in 0..9 {
                let (cx, cy) = (
                    61.0 + (i % 3) as f32 * INV_PITCH,
                    16.0 + (i / 3) as f32 * INV_PITCH,
                );
                cells.push(container_cell(
                    bg_min,
                    cx,
                    cy,
                    INV_PITCH,
                    ContainerSlot::Container(i),
                ));
            }
        }
        ContainerKind::HopperLike => {
            for i in 0..5 {
                cells.push(container_cell(
                    bg_min,
                    43.0 + i as f32 * INV_PITCH,
                    19.0,
                    INV_PITCH,
                    ContainerSlot::Container(i),
                ));
            }
        }
    }
    player_container_cells(bg_min, player_x, main_y, hotbar_y, &mut cells);
    cells
}

/// Window slot of the container cell containing `pos`, if any.
pub fn container_slot_at(cells: &[ContainerCell], pos: Pos2) -> Option<ContainerSlot> {
    cells.iter().find(|c| c.rect.contains(pos)).map(|c| c.slot)
}

/// Enchanting offer button `row` (108x19 at (60, 14 + 19*row), the
/// `GuiButtonEnchantment` placement over `enchanting_table.png`).
pub fn enchanting_button_rect(bg_min: Pos2, row: usize) -> Rect {
    Rect::from_min_size(
        pos2(bg_min.x + 60.0, bg_min.y + 14.0 + 19.0 * row as f32),
        vec2(108.0, 19.0),
    )
}

/// Beacon power-button rect: rows 0..=2 are the primary tiers at
/// y=22/47/72, row 3 is the secondary row at y=47. `index` is the
/// position within the row; the secondary row holds regeneration at
/// index 0 and repeats the primary effect at index 1 when one is
/// selected. `primary` is the currently selected primary effect.
pub fn beacon_power_rect(bg_min: Pos2, row: usize, index: usize, primary: i32) -> Option<Rect> {
    let effects = *mc189_sim::tile_entities::BEACON_EFFECT_ROWS.get(row)?;
    let (x, y) = if row < 3 {
        let count = effects.len();
        let width = count as f32 * 22.0 + (count as f32 - 1.0) * 2.0;
        (
            76.0 + index as f32 * 24.0 - width / 2.0,
            22.0 + row as f32 * 25.0,
        )
    } else {
        match index {
            0 => (144.0, 47.0),
            1 if primary > 0 => (168.0, 47.0),
            _ => return None,
        }
    };
    Some(Rect::from_min_size(
        pos2(bg_min.x + x, bg_min.y + y),
        vec2(22.0, 22.0),
    ))
}

/// Beacon confirm (check) button at (164,107), 22x22.
pub fn beacon_confirm_rect(bg_min: Pos2) -> Rect {
    Rect::from_min_size(pos2(bg_min.x + 164.0, bg_min.y + 107.0), vec2(22.0, 22.0))
}

/// Beacon cancel (X) button at (190,107), 22x22.
pub fn beacon_cancel_rect(bg_min: Pos2) -> Rect {
    Rect::from_min_size(pos2(bg_min.x + 190.0, bg_min.y + 107.0), vec2(22.0, 22.0))
}

/// Inventory-sheet icon cell (column, row) for a beacon effect's
/// 18x18 potion icon (`Potion.getStatusIconIndex`, drawn at
/// `(col*18, 198 + row*18)` of `inventory.png`).
pub fn beacon_effect_icon(effect: i32) -> Option<(usize, usize)> {
    use mc189_sim::tile_entities as te;
    Some(match effect {
        te::EFFECT_SPEED => (0, 0),
        te::EFFECT_HASTE => (2, 0),
        te::EFFECT_STRENGTH => (4, 0),
        te::EFFECT_REGENERATION => (7, 0),
        te::EFFECT_JUMP_BOOST => (2, 1),
        te::EFFECT_RESISTANCE => (6, 1),
        _ => return None,
    })
}

/// Display name of an enchantment id (`enchantment.*` lang keys).
pub fn enchantment_lang_key(id: i16) -> Option<&'static str> {
    Some(match id {
        0 => "enchantment.protect.all",
        1 => "enchantment.protect.fire",
        2 => "enchantment.protect.fall",
        3 => "enchantment.protect.explosion",
        4 => "enchantment.protect.projectile",
        5 => "enchantment.oxygen",
        6 => "enchantment.waterWorker",
        7 => "enchantment.thorns",
        8 => "enchantment.waterWalker",
        16 => "enchantment.damage.all",
        17 => "enchantment.damage.undead",
        18 => "enchantment.damage.arthropods",
        19 => "enchantment.knockback",
        20 => "enchantment.fire",
        21 => "enchantment.lootBonus",
        32 => "enchantment.digging",
        33 => "enchantment.untouching",
        34 => "enchantment.durability",
        35 => "enchantment.lootBonusDigger",
        48 => "enchantment.arrowDamage",
        49 => "enchantment.arrowKnockback",
        50 => "enchantment.arrowFire",
        51 => "enchantment.arrowInfinite",
        61 => "enchantment.lootBonusFishing",
        62 => "enchantment.fishingSpeed",
        _ => return None,
    })
}

/// Preview line for a packed `effectId | level << 8` enchantment id
/// (the enchanting table's per-row tooltip), e.g. "Efficiency III".
pub fn enchantment_preview_line(lang: &LangMap, packed: i32) -> Option<String> {
    if packed < 0 {
        return None;
    }
    let id = (packed & 255) as i16;
    let level = (packed >> 8) & 255;
    let name = lang.get_or(enchantment_lang_key(id)?, "Enchantment");
    let level_key = format!("enchantment.level.{level}");
    let level_default = level.to_string();
    let level_text = lang.get_or(&level_key, &level_default);
    Some(format!("{name} {level_text}"))
}

/// Live anvil panel data for [`ScreensUi::draw_with_container`]: the
/// name field contents plus the recomputed cost the screen displays.
#[derive(Clone, Copy, Debug)]
pub struct AnvilPanel<'a> {
    /// Name-field text.
    pub name: &'a str,
    /// Cursor as a character index into `name`.
    pub cursor: usize,
    /// Whether the field owns keyboard input (click to focus).
    pub focused: bool,
    /// Level cost (`0` hides the cost line).
    pub cost: i32,
    /// Whether the result slot holds a stack.
    pub has_output: bool,
    /// Whether the result can be taken now (affordability/cap rules).
    pub can_take: bool,
    /// Creative ignores the 40-level cap (cost line stays green).
    pub creative: bool,
}

/// Live enchanting-table data for [`ScreensUi::draw_with_container`].
#[derive(Clone, Copy, Debug)]
pub struct EnchantingPanel<'a> {
    /// Offer level per row (`0` = no offer).
    pub offers: &'a [i32; 3],
    /// Preview enchantment per row (`effectId | level << 8`, -1 none).
    pub enchant_ids: &'a [i32; 3],
    /// Lapis in the lapis slot.
    pub lapis: u8,
    /// Player XP levels. `None` means this slice has no player XP
    /// state: costs are displayed and logged but not deducted.
    pub xp_levels: Option<i32>,
    /// Creative ignores the level requirements.
    pub creative: bool,
}

impl EnchantingPanel<'_> {
    /// Whether `row` can be clicked: an offer exists, the lapis cost
    /// (row + 1) is covered, and the level requirements hold (row + 1
    /// and the offer level; the XP-cost check is the documented seam
    /// when `xp_levels` is `None`).
    pub fn row_enabled(&self, row: usize) -> bool {
        let Some(&level) = self.offers.get(row) else {
            return false;
        };
        if level <= 0 {
            return false;
        }
        if i32::from(self.lapis) < row as i32 + 1 {
            return false;
        }
        if self.creative {
            return true;
        }
        match self.xp_levels {
            Some(xp) => xp > row as i32 && xp >= level,
            None => true,
        }
    }
}

/// Live beacon data for [`ScreensUi::draw_with_container`].
#[derive(Clone, Copy, Debug, Default)]
pub struct BeaconPanel {
    /// Completed pyramid layers (0..=4).
    pub levels: u8,
    /// Selected primary effect id (0 = none).
    pub primary: i32,
    /// Selected secondary effect id (0 = none).
    pub secondary: i32,
    /// Whether the payment slot holds an accepted item.
    pub has_payment: bool,
}

impl BeaconPanel {
    /// Whether a power button is enabled (row gated by level).
    pub fn row_unlocked(&self, row: usize) -> bool {
        mc189_sim::tile_entities::beacon_row_unlocked(self.levels, row)
    }

    /// Confirm is enabled when there is payment and a primary effect.
    pub fn confirm_enabled(&self) -> bool {
        self.has_payment && self.primary > 0
    }
}

/// Optional per-screen extras for [`ScreensUi::draw_with_container`]
/// (each kind reads only its own field).
#[derive(Clone, Copy, Debug, Default)]
pub struct ContainerExtras<'a> {
    pub anvil: Option<AnvilPanel<'a>>,
    pub enchanting: Option<EnchantingPanel<'a>>,
    pub beacon: Option<BeaconPanel>,
    /// Brewing stand timer (`0` = idle), drives the bubble animation.
    pub brew_time: u16,
}

/// Click intent returned by [`ScreensUi::draw_with_container`].
#[derive(Clone, Debug, PartialEq)]
pub enum ContainerUiEvent {
    /// Apply one sim click in container-slot coordinates.
    Click {
        mode: mc189_sim::inventory::ClickMode,
        button: u8,
        slot: ContainerSlot,
        hotbar_key: u8,
    },
    /// Result slot clicked: take the result onto the cursor.
    TakeResult,
    /// Anvil name-field edits, in event order.
    NameEdits(Vec<mc189_sim::anvil::NameEdit>),
    /// Anvil name-field focus changed (click inside/outside the field).
    NameFocus(bool),
    /// Enchanting offer row clicked (0..=2).
    Enchant(u8),
    /// Beacon power clicked: `row` 0..=3 and the potion effect id.
    BeaconSelect { row: u8, effect: i32 },
    /// Beacon confirm clicked (payment consumed, powers stored).
    BeaconConfirm,
    /// Beacon cancel clicked (close without applying).
    BeaconCancel,
}

/// Resolve one container-screen click (same precedence as
/// [`inventory_click_intent`]: number-key swap, result/panel/
/// outside click, middle clone).
pub fn container_click_intent(
    cells: &[ContainerCell],
    bg_rect: Rect,
    hotbar_key: Option<u8>,
    frame: &InventoryPointerFrame,
) -> Option<ContainerUiEvent> {
    use mc189_sim::inventory::ClickMode;
    let p = frame.pointer?;
    let slot = container_slot_at(cells, p);
    if let Some(key) = hotbar_key {
        if let Some(slot) = slot {
            return Some(ContainerUiEvent::Click {
                mode: ClickMode::SwapHotbar,
                button: 0,
                slot,
                hotbar_key: key,
            });
        }
    }
    let (pressed, button) = if frame.primary_pressed {
        (true, 0u8)
    } else if frame.secondary_pressed {
        (true, 1u8)
    } else {
        (false, 0u8)
    };
    if pressed {
        if slot == Some(ContainerSlot::Result) {
            Some(ContainerUiEvent::TakeResult)
        } else if let Some(slot) = slot {
            let mode = if frame.shift {
                ClickMode::QuickMove
            } else {
                ClickMode::Pickup
            };
            Some(ContainerUiEvent::Click {
                mode,
                button,
                slot,
                hotbar_key: 0,
            })
        } else if !bg_rect.contains(p) {
            Some(ContainerUiEvent::Click {
                mode: ClickMode::Pickup,
                button,
                slot: ContainerSlot::Outside,
                hotbar_key: 0,
            })
        } else {
            None
        }
    } else if frame.middle_pressed {
        slot.map(|slot| ContainerUiEvent::Click {
            mode: ClickMode::Clone,
            button: 0,
            slot,
            hotbar_key: 0,
        })
    } else {
        None
    }
}

/// Anvil name-field rect in screen points (`GuiRepair`: 62,24 103x12
/// relative to the panel origin). The texture's field background is the
/// 110x16 graphic at (59,20).
pub fn anvil_name_field_rect(bg_min: Pos2) -> Rect {
    Rect::from_min_size(pos2(bg_min.x + 62.0, bg_min.y + 24.0), vec2(103.0, 12.0))
}

/// Text-field edits decoded from this frame's egui events
/// (`GuiTextField.textboxKeyTyped` subset: text, backspace, delete and
/// cursor movement). Empty when the field is not focused.
fn anvil_name_edits(ctx: &Context, focused: bool) -> Vec<mc189_sim::anvil::NameEdit> {
    use mc189_sim::anvil::NameEdit;
    if !focused {
        return Vec::new();
    }
    ctx.input(|input| {
        let mut edits = Vec::new();
        for event in &input.events {
            match event {
                Event::Text(text) => edits.push(NameEdit::Insert(text.clone())),
                Event::Key {
                    key, pressed: true, ..
                } => match key {
                    Key::Backspace => edits.push(NameEdit::Backspace),
                    Key::Delete => edits.push(NameEdit::Delete),
                    Key::ArrowLeft => edits.push(NameEdit::Left),
                    Key::ArrowRight => edits.push(NameEdit::Right),
                    Key::Home => edits.push(NameEdit::Home),
                    Key::End => edits.push(NameEdit::End),
                    _ => {}
                },
                _ => {}
            }
        }
        edits
    })
}

/// Visible name slice that keeps the cursor in view inside `max_width`,
/// plus the cursor's x offset (the `GuiTextField.lineScrollOffset` rule
/// without selection).
fn anvil_visible_text(
    bitmap: &BitmapText,
    text: &str,
    cursor: usize,
    max_width: f32,
) -> (String, f32) {
    let chars: Vec<char> = text.chars().collect();
    let cursor = cursor.min(chars.len());
    let mut start = 0;
    while start < cursor {
        let before: String = chars[start..cursor].iter().collect();
        if bitmap.width(&before) <= max_width {
            break;
        }
        start += 1;
    }
    let mut visible = String::new();
    for c in &chars[start..] {
        let mut candidate = visible.clone();
        candidate.push(*c);
        if bitmap.width(&candidate) > max_width {
            break;
        }
        visible = candidate;
    }
    let before: String = chars[start..cursor].iter().collect();
    (visible, bitmap.width(&before).min(max_width))
}

/// Vanilla `GuiTextField` cursor blink (6 ticks on, 6 off at 20 tps).
fn anvil_cursor_blink(ctx: &Context) -> bool {
    let time = ctx.input(|input| input.time);
    ((time * 10.0 / 3.0) as i64) % 2 == 0
}

/// Cost line drawn by the anvil screen: `None` when hidden, else the
/// text and colour. Mirrors `GuiRepair.drawGuiContainerForegroundLayer`:
/// 40+ levels in survival always show "Too Expensive!" in red; otherwise
/// the cost shows only when the result slot holds a stack, green when it
/// can be taken and red when it cannot.
pub fn anvil_cost_line(
    lang: &LangMap,
    cost: i32,
    has_output: bool,
    can_take: bool,
    creative: bool,
) -> Option<(String, (u8, u8, u8))> {
    if cost <= 0 {
        return None;
    }
    if cost >= mc189_sim::anvil::ANVIL_COST_LIMIT && !creative {
        return Some((
            lang.get_or("container.repair.expensive", "Too Expensive!")
                .to_string(),
            (255, 96, 96),
        ));
    }
    if !has_output {
        return None;
    }
    Some((
        lang.get_or("container.repair.cost", "Enchantment Cost: %1$d")
            .replace("%1$d", &cost.to_string()),
        if can_take {
            (128, 255, 32)
        } else {
            (255, 96, 96)
        },
    ))
}

impl ScreensUi {
    /// Draw a container screen (crafting/chest/furnace/dispenser/
    /// hopper/enchanting/brewing/beacon/anvil) over the live world and
    /// return at most one click intent.
    /// `container_slots` holds the container's own slots (for a
    /// furnace: input, fuel, result — the result cell draws from
    /// `result`); `burn_progress`/`cook_progress` are the furnace
    /// flame/arrow fractions (brewing draws its bubbles from
    /// [`ContainerExtras::brew_time`] instead). Escape closes via the
    /// returned `Done` action.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_with_container(
        &mut self,
        ctx: &Context,
        settings: &mut GameSettings,
        assets_root: &Path,
        kind: ContainerKind,
        title: &str,
        container_slots: &[Option<mc189_sim::inventory::ItemStack>],
        result: Option<&mc189_sim::inventory::ItemStack>,
        inv: &mc189_sim::inventory::Inventory,
        icons: &mut crate::hud::HudIcons,
        hotbar_key: Option<u8>,
        burn_progress: f32,
        cook_progress: f32,
        extras: ContainerExtras<'_>,
    ) -> (Option<ContainerUiEvent>, Option<UiAction>) {
        self.ensure_assets(ctx, assets_root, &settings.language.clone());
        self.bitmap.ensure(ctx, assets_root, "mc189-screens-font");
        let input = frame_input(ctx);
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.done_target();
            return (None, Some(UiAction::Done));
        }
        let screen_rect = ctx.screen_rect();
        let painter = ctx.layer_painter(LayerId::new(
            Order::Foreground,
            Id::new("mc189-container-ui"),
        ));
        let (bg_w, bg_h) = container_panel_size(kind);
        let bg_min = centered_panel_min(screen_rect, bg_w, bg_h);
        let bg_rect = Rect::from_min_size(bg_min, vec2(bg_w, bg_h));
        let cells_layout = container_cells(kind, bg_min);
        let pointer_frame = InventoryPointerFrame {
            pointer: input.pointer,
            primary_pressed: input.primary_pressed,
            secondary_pressed: input.secondary_pressed,
            middle_pressed: input.middle_pressed,
            shift: input.shift,
        };
        let mut event = container_click_intent(&cells_layout, bg_rect, hotbar_key, &pointer_frame);
        // Anvil name field: typed text wins over a same-frame click; a
        // click in the field focuses it, any other panel click unfocuses
        // (GuiTextField.canLoseFocus) through the slot event handler.
        if kind == ContainerKind::Anvil {
            if let Some(panel) = extras.anvil {
                let can_type =
                    panel.focused && container_slots.first().is_some_and(|s| s.is_some());
                let edits = anvil_name_edits(ctx, can_type);
                if !edits.is_empty() {
                    event = Some(ContainerUiEvent::NameEdits(edits));
                } else if input.primary_pressed {
                    match input.pointer {
                        Some(p) if anvil_name_field_rect(bg_min).contains(p) => {
                            event = Some(ContainerUiEvent::NameFocus(true));
                        }
                        Some(_) if event.is_none() => {
                            event = Some(ContainerUiEvent::NameFocus(false));
                        }
                        _ => {}
                    }
                }
            }
        }
        // Enchanting offer bars: a click on a bar is a button event (the
        // bars are not slots).
        if kind == ContainerKind::Enchanting && input.primary_pressed {
            if let (Some(p), Some(panel)) = (input.pointer, extras.enchanting) {
                for row in 0..3 {
                    if enchanting_button_rect(bg_min, row).contains(p) {
                        if panel.row_enabled(row) {
                            event = Some(ContainerUiEvent::Enchant(row as u8));
                        }
                        break;
                    }
                }
            }
        }
        // Beacon power/confirm/cancel buttons (before slot handling;
        // all are inside the panel and none overlaps a slot).
        if kind == ContainerKind::Beacon && input.primary_pressed {
            if let (Some(p), Some(panel)) = (input.pointer, extras.beacon) {
                if beacon_confirm_rect(bg_min).contains(p) {
                    if panel.confirm_enabled() {
                        event = Some(ContainerUiEvent::BeaconConfirm);
                    }
                } else if beacon_cancel_rect(bg_min).contains(p) {
                    event = Some(ContainerUiEvent::BeaconCancel);
                } else {
                    'rows: for row in 0..4 {
                        if !panel.row_unlocked(row) {
                            continue;
                        }
                        let effects = mc189_sim::tile_entities::BEACON_EFFECT_ROWS[row];
                        for (index, &effect) in effects.iter().enumerate() {
                            if beacon_power_rect(bg_min, row, index, panel.primary)
                                .is_some_and(|rect| rect.contains(p))
                            {
                                event = Some(ContainerUiEvent::BeaconSelect {
                                    row: row as u8,
                                    effect,
                                });
                                break 'rows;
                            }
                        }
                        if row == 3
                            && panel.primary > 0
                            && beacon_power_rect(bg_min, 3, 1, panel.primary)
                                .is_some_and(|rect| rect.contains(p))
                        {
                            event = Some(ContainerUiEvent::BeaconSelect {
                                row: 3,
                                effect: panel.primary,
                            });
                            break 'rows;
                        }
                    }
                }
            }
        }
        // --- panel background --------------------------------------
        let bg_tex = match kind {
            ContainerKind::CraftingTable => self.crafting_bg.clone(),
            ContainerKind::Chest | ContainerKind::EnderChest => self.chest_bg.clone(),
            ContainerKind::Furnace => self.furnace_bg.clone(),
            ContainerKind::DispenserLike => self.dispenser_bg.clone(),
            ContainerKind::HopperLike => self.hopper_bg.clone(),
            ContainerKind::Anvil => self.anvil_bg.clone(),
            ContainerKind::Enchanting => self.enchanting_bg.clone(),
            ContainerKind::BrewingStand => self.brewing_bg.clone(),
            ContainerKind::Beacon => self.beacon_bg.clone(),
        };
        match bg_tex {
            Some(tex) => {
                let (x0, y0, x1, y1) = container_texture_uv(kind);
                let uv = Rect::from_min_max(
                    pos2(
                        x0 / tex.size_vec2().x.max(1.0),
                        y0 / tex.size_vec2().y.max(1.0),
                    ),
                    pos2(
                        x1 / tex.size_vec2().x.max(1.0),
                        y1 / tex.size_vec2().y.max(1.0),
                    ),
                );
                painter.image(tex.id(), bg_rect, uv, Color32::WHITE);
            }
            None => {
                painter.rect_filled(bg_rect, Rounding::ZERO, Color32::from_rgb(198, 198, 198));
                painter.rect_stroke(
                    bg_rect,
                    Rounding::ZERO,
                    eframe::egui::Stroke::new(1.0_f32, Color32::BLACK),
                );
                for cell in &cells_layout {
                    painter.rect_stroke(
                        cell.rect,
                        Rounding::ZERO,
                        eframe::egui::Stroke::new(1.0_f32, Color32::from_rgb(85, 85, 85)),
                    );
                }
            }
        }
        // Furnace flame/arrow overlays from the sprite strip at
        // x=176 of furnace.png (flame 176,0 14x14; arrow 176,14
        // 24x17), drawn proportionally to burn/cook progress.
        if kind == ContainerKind::Furnace {
            if let Some(tex) = self.furnace_bg.clone() {
                let tex_w = tex.size_vec2().x.max(1.0);
                let tex_h = tex.size_vec2().y.max(1.0);
                let lit = (burn_progress.clamp(0.0, 1.0) * 14.0).round() as i32;
                if lit > 0 {
                    let dest = Rect::from_min_size(
                        pos2(bg_min.x + 56.0, bg_min.y + 36.0 + (14 - lit) as f32),
                        vec2(14.0, lit as f32),
                    );
                    let uv = Rect::from_min_max(
                        pos2(176.0 / tex_w, (14 - lit) as f32 / tex_h),
                        pos2(190.0 / tex_w, 14.0 / tex_h),
                    );
                    painter.image(tex.id(), dest, uv, Color32::WHITE);
                }
                let cooked = (cook_progress.clamp(0.0, 1.0) * 24.0).round() as i32;
                if cooked > 0 {
                    let dest = Rect::from_min_size(
                        pos2(bg_min.x + 79.0, bg_min.y + 34.0),
                        vec2(cooked as f32, 17.0),
                    );
                    let uv = Rect::from_min_max(
                        pos2(176.0 / tex_w, 14.0 / tex_h),
                        pos2((176 + cooked) as f32 / tex_w, 31.0 / tex_h),
                    );
                    painter.image(tex.id(), dest, uv, Color32::WHITE);
                }
            }
        }
        // Brewing stand bubbles (GuiBrewingStand): the 9x28 bubble
        // column at (97,16) filled by brew progress and the animated
        // 12px bubble strip at (65, ...) keyed on the timer.
        if kind == ContainerKind::BrewingStand {
            // The 1.8.9 texture has no fuel slot graphic; the typed
            // state models one (slot 4), so draw its frame.
            if let Some(cell) = cells_layout
                .iter()
                .find(|c| c.slot == ContainerSlot::Container(4))
            {
                painter.rect_filled(cell.rect, Rounding::ZERO, Color32::from_rgb(139, 139, 139));
                painter.rect_stroke(
                    cell.rect,
                    Rounding::ZERO,
                    eframe::egui::Stroke::new(1.0_f32, Color32::from_rgb(55, 55, 55)),
                );
            }
            if let Some(tex) = self.brewing_bg.clone() {
                let tex_w = tex.size_vec2().x.max(1.0);
                let tex_h = tex.size_vec2().y.max(1.0);
                let brew_time = extras.brew_time;
                if brew_time > 0 {
                    let filled = (28.0 * (1.0 - f32::from(brew_time) / 400.0)) as i32;
                    if filled > 0 {
                        let h = filled as f32;
                        painter.image(
                            tex.id(),
                            Rect::from_min_size(
                                pos2(bg_min.x + 97.0, bg_min.y + 16.0),
                                vec2(9.0, h),
                            ),
                            Rect::from_min_max(
                                pos2(176.0 / tex_w, 0.0),
                                pos2(185.0 / tex_w, h / tex_h),
                            ),
                            Color32::WHITE,
                        );
                    }
                    let anim = match (brew_time / 2) % 7 {
                        0 => 29,
                        1 => 24,
                        2 => 20,
                        3 => 16,
                        4 => 11,
                        5 => 6,
                        _ => 0,
                    };
                    if anim > 0 {
                        let h = anim as f32;
                        painter.image(
                            tex.id(),
                            Rect::from_min_size(
                                pos2(bg_min.x + 65.0, bg_min.y + 14.0 + 29.0 - h),
                                vec2(12.0, h),
                            ),
                            Rect::from_min_max(
                                pos2(185.0 / tex_w, (29.0 - h) / tex_h),
                                pos2(197.0 / tex_w, 29.0 / tex_h),
                            ),
                            Color32::WHITE,
                        );
                    }
                }
            }
        }
        // Enchanting offer bars: the strip rows at y=166+19i overlay
        // the baked-in bars for rows with an offer; the level number
        // sits at the right edge (green when selectable).
        let mut hovered_text: Option<String> = None;
        if kind == ContainerKind::Enchanting {
            if let Some(panel) = extras.enchanting {
                if let Some(tex) = self.enchanting_bg.clone() {
                    let tex_w = tex.size_vec2().x.max(1.0);
                    let tex_h = tex.size_vec2().y.max(1.0);
                    for row in 0..3 {
                        let level = panel.offers[row];
                        if level <= 0 {
                            continue;
                        }
                        let rect = enchanting_button_rect(bg_min, row);
                        let enabled = panel.row_enabled(row);
                        let hovered = input.pointer.is_some_and(|p| rect.contains(p));
                        let v = 166.0 + 19.0 * row as f32;
                        let tint = if hovered && enabled {
                            Color32::WHITE
                        } else if enabled {
                            Color32::from_white_alpha(220)
                        } else {
                            Color32::from_white_alpha(120)
                        };
                        painter.image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(
                                pos2(0.0, v / tex_h),
                                pos2(108.0 / tex_w, (v + 19.0) / tex_h),
                            ),
                            tint,
                        );
                        let color = if enabled {
                            (128, 255, 32)
                        } else {
                            (255, 96, 96)
                        };
                        self.bitmap.draw_right_bottom(
                            ctx,
                            &painter,
                            pos2(rect.max.x - 2.0, rect.max.y - 4.0),
                            1.0,
                            &level.to_string(),
                            color,
                            true,
                        );
                        if hovered {
                            hovered_text =
                                enchantment_preview_line(&self.lang, panel.enchant_ids[row]);
                        }
                    }
                }
            }
        }
        // Beacon extras (GuiBeacon): the two power titles, the accepted
        // payment icons, the four power rows and the confirm/cancel
        // buttons. All sprites come from beacon.png; effect icons are
        // the 18x18 cells of inventory.png.
        if kind == ContainerKind::Beacon {
            if let Some(panel) = extras.beacon {
                self.bitmap.draw_centered_top(
                    ctx,
                    &painter,
                    bg_min.x + 62.0,
                    bg_min.y + 10.0,
                    1.0,
                    self.lang.get_or("tile.beacon.primary", "Primary Power"),
                    (224, 224, 224),
                    false,
                );
                self.bitmap.draw_centered_top(
                    ctx,
                    &painter,
                    bg_min.x + 169.0,
                    bg_min.y + 10.0,
                    1.0,
                    self.lang.get_or("tile.beacon.secondary", "Secondary Power"),
                    (224, 224, 224),
                    false,
                );
                for (i, id) in [388u16, 264, 266, 265].into_iter().enumerate() {
                    draw_inv_stack(
                        ctx,
                        &painter,
                        Rect::from_min_size(
                            pos2(bg_min.x + 42.0 + 22.0 * i as f32, bg_min.y + 109.0),
                            vec2(16.0, 16.0),
                        ),
                        &mc189_sim::inventory::ItemStack::new(id, 1, 0),
                        assets_root,
                        icons,
                        &mut self.bitmap,
                    );
                }
                let beacon_tex = self.beacon_bg.clone();
                let inv_tex = self.inventory_bg.clone();
                for row in 0..4 {
                    let effects = mc189_sim::tile_entities::BEACON_EFFECT_ROWS[row];
                    let row_effects: Vec<i32> = if row < 3 {
                        effects.to_vec()
                    } else {
                        let mut list = vec![mc189_sim::tile_entities::EFFECT_REGENERATION];
                        if panel.primary > 0 {
                            list.push(panel.primary);
                        }
                        list
                    };
                    for (index, effect) in row_effects.into_iter().enumerate() {
                        let Some(rect) = beacon_power_rect(bg_min, row, index, panel.primary)
                        else {
                            continue;
                        };
                        let unlocked = panel.row_unlocked(row);
                        let selected = if row < 3 {
                            panel.primary == effect
                        } else {
                            panel.secondary == effect
                        };
                        let hovered = input.pointer.is_some_and(|p| rect.contains(p));
                        if let Some(tex) = &beacon_tex {
                            let u = if !unlocked {
                                44.0
                            } else if selected {
                                22.0
                            } else if hovered {
                                66.0
                            } else {
                                0.0
                            };
                            let tex_size = tex.size_vec2();
                            painter.image(
                                tex.id(),
                                rect,
                                Rect::from_min_max(
                                    pos2(u / tex_size.x, 219.0 / tex_size.y),
                                    pos2((u + 22.0) / tex_size.x, 241.0 / tex_size.y),
                                ),
                                Color32::WHITE,
                            );
                        }
                        if let (Some(tex), Some((col, icon_row))) =
                            (&inv_tex, beacon_effect_icon(effect))
                        {
                            let tex_size = tex.size_vec2();
                            painter.image(
                                tex.id(),
                                Rect::from_min_size(
                                    pos2(rect.min.x + 2.0, rect.min.y + 2.0),
                                    vec2(18.0, 18.0),
                                ),
                                Rect::from_min_max(
                                    pos2(
                                        col as f32 * 18.0 / tex_size.x,
                                        (198.0 + icon_row as f32 * 18.0) / tex_size.y,
                                    ),
                                    pos2(
                                        (col as f32 * 18.0 + 18.0) / tex_size.x,
                                        (198.0 + icon_row as f32 * 18.0 + 18.0) / tex_size.y,
                                    ),
                                ),
                                if unlocked {
                                    Color32::WHITE
                                } else {
                                    Color32::from_white_alpha(90)
                                },
                            );
                        }
                    }
                }
                // Confirm / cancel.
                let confirm = beacon_confirm_rect(bg_min);
                let cancel = beacon_cancel_rect(bg_min);
                let buttons = [
                    (confirm, panel.confirm_enabled(), (90.0, 220.0)),
                    (cancel, true, (112.0, 220.0)),
                ];
                for (rect, enabled, (icon_u, icon_v)) in buttons {
                    let hovered = input.pointer.is_some_and(|p| rect.contains(p));
                    if let Some(tex) = &beacon_tex {
                        let tex_size = tex.size_vec2();
                        let u = if !enabled {
                            44.0
                        } else if hovered {
                            66.0
                        } else {
                            0.0
                        };
                        painter.image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(
                                pos2(u / tex_size.x, 219.0 / tex_size.y),
                                pos2((u + 22.0) / tex_size.x, 241.0 / tex_size.y),
                            ),
                            Color32::WHITE,
                        );
                        painter.image(
                            tex.id(),
                            Rect::from_min_size(
                                pos2(rect.min.x + 2.0, rect.min.y + 2.0),
                                vec2(18.0, 18.0),
                            ),
                            Rect::from_min_max(
                                pos2(icon_u / tex_size.x, icon_v / tex_size.y),
                                pos2((icon_u + 18.0) / tex_size.x, (icon_v + 18.0) / tex_size.y),
                            ),
                            if enabled {
                                Color32::WHITE
                            } else {
                                Color32::from_white_alpha(120)
                            },
                        );
                    }
                }
            }
        }
        // Anvil extras (GuiRepair): name-field background at (59,20)
        // (enabled graphic y=166, disabled y=182) and the arrow overlay
        // at (99,45) while an input exists and the result is empty.
        if kind == ContainerKind::Anvil {
            if let Some(tex) = self.anvil_bg.clone() {
                let tex_w = tex.size_vec2().x.max(1.0);
                let tex_h = tex.size_vec2().y.max(1.0);
                let has_left = container_slots.first().is_some_and(|s| s.is_some());
                let field_v = if has_left { 166.0 } else { 182.0 };
                let field_uv = Rect::from_min_max(
                    pos2(0.0, field_v / tex_h),
                    pos2(110.0 / tex_w, (field_v + 16.0) / tex_h),
                );
                painter.image(
                    tex.id(),
                    Rect::from_min_size(pos2(bg_min.x + 59.0, bg_min.y + 20.0), vec2(110.0, 16.0)),
                    field_uv,
                    Color32::WHITE,
                );
                let has_right = container_slots.get(1).is_some_and(|s| s.is_some());
                if (has_left || has_right) && result.is_none() {
                    let arrow_uv = Rect::from_min_max(
                        pos2(176.0 / tex_w, 0.0),
                        pos2(204.0 / tex_w, 21.0 / tex_h),
                    );
                    painter.image(
                        tex.id(),
                        Rect::from_min_size(
                            pos2(bg_min.x + 99.0, bg_min.y + 45.0),
                            vec2(28.0, 21.0),
                        ),
                        arrow_uv,
                        Color32::WHITE,
                    );
                }
            }
        }
        // --- titles --------------------------------------------------
        let title_rgb = (63, 63, 63);
        if kind == ContainerKind::Anvil {
            // GuiRepair draws the title at (60,6), colour 4210752.
            self.bitmap.draw_left_top(
                ctx,
                &painter,
                bg_min.x + 60.0,
                bg_min.y + 6.0,
                1.0,
                title,
                (64, 64, 64),
                false,
            );
        } else if matches!(
            kind,
            ContainerKind::Furnace | ContainerKind::BrewingStand | ContainerKind::DispenserLike
        ) {
            // Centred container titles (GuiFurnace / GuiBrewingStand /
            // GuiDispenser draw at xSize/2, y=6).
            shadowed_text(
                &mut self.bitmap,
                ctx,
                &painter,
                pos2(
                    bg_min.x + bg_w / 2.0,
                    bg_min.y
                        + if kind == ContainerKind::Furnace {
                            10.0
                        } else {
                            6.0
                        },
                ),
                title,
                title_rgb,
            );
        } else if kind == ContainerKind::Enchanting {
            // GuiEnchantment: title at (12,5).
            self.bitmap.draw_left_top(
                ctx,
                &painter,
                bg_min.x + 12.0,
                bg_min.y + 5.0,
                1.0,
                title,
                title_rgb,
                false,
            );
        } else {
            self.bitmap.draw_left_top(
                ctx,
                &painter,
                bg_min.x + 8.0,
                bg_min.y + 6.0,
                1.0,
                title,
                title_rgb,
                false,
            );
        }
        // Player-inventory label (`GuiContainer` draws it at
        // ySize - 96 + 2 for every container that has player rows; the
        // anvil and beacon screens do not draw it).
        if !matches!(kind, ContainerKind::Anvil | ContainerKind::Beacon) {
            let main_y = match kind {
                ContainerKind::Chest | ContainerKind::EnderChest => 85.0,
                ContainerKind::HopperLike => 50.0,
                _ => 83.0,
            };
            self.bitmap.draw_left_top(
                ctx,
                &painter,
                bg_min.x + 8.0,
                bg_min.y + main_y - 10.0,
                1.0,
                self.lang.get("container.inventory"),
                title_rgb,
                false,
            );
        }
        // Anvil name text and level cost (GuiRepair foreground layer:
        // field text at (62,24), cost right-aligned at y=67 with a
        // three-pass shadow).
        if kind == ContainerKind::Anvil {
            if let Some(panel) = extras.anvil {
                let field_pos = pos2(bg_min.x + 62.0, bg_min.y + 24.0);
                let (visible, cursor_x) =
                    anvil_visible_text(&self.bitmap, panel.name, panel.cursor, 103.0);
                self.bitmap.draw_left_top(
                    ctx,
                    &painter,
                    field_pos.x,
                    field_pos.y,
                    1.0,
                    &visible,
                    (255, 255, 255),
                    true,
                );
                if panel.focused && anvil_cursor_blink(ctx) {
                    painter.rect_filled(
                        Rect::from_min_size(
                            pos2(field_pos.x + cursor_x, field_pos.y),
                            vec2(1.0, 9.0),
                        ),
                        Rounding::ZERO,
                        Color32::from_rgb(212, 212, 212),
                    );
                }
                if let Some((cost_text, color)) = anvil_cost_line(
                    &self.lang,
                    panel.cost,
                    panel.has_output,
                    panel.can_take,
                    panel.creative,
                ) {
                    let x = bg_min.x + bg_w - 8.0 - self.bitmap.width(&cost_text);
                    let y = bg_min.y + 67.0;
                    let shadow = (
                        (color.0 & 0xFC) >> 2,
                        (color.1 & 0xFC) >> 2,
                        (color.2 & 0xFC) >> 2,
                    );
                    for (dx, dy) in [(0.0, 1.0), (1.0, 0.0), (1.0, 1.0)] {
                        self.bitmap.draw_left_top(
                            ctx,
                            &painter,
                            x + dx,
                            y + dy,
                            1.0,
                            &cost_text,
                            shadow,
                            false,
                        );
                    }
                    self.bitmap
                        .draw_left_top(ctx, &painter, x, y, 1.0, &cost_text, color, false);
                }
            }
        }
        // --- stacks --------------------------------------------------
        let stack_at = |slot: ContainerSlot| -> Option<mc189_sim::inventory::ItemStack> {
            match slot {
                ContainerSlot::Container(i) => container_slots.get(i).cloned().flatten(),
                ContainerSlot::Result => result.cloned(),
                ContainerSlot::PlayerMain(i) | ContainerSlot::PlayerHotbar(i) => {
                    inv.slots.get(i).cloned().flatten()
                }
                ContainerSlot::Outside => None,
            }
        };
        let mut hovered_stack: Option<mc189_sim::inventory::ItemStack> = None;
        for cell in &cells_layout {
            let Some(stack) = stack_at(cell.slot).filter(|s| !s.is_empty()) else {
                continue;
            };
            if input.pointer.is_some_and(|p| cell.rect.contains(p)) {
                hovered_stack = Some(stack.clone());
            }
            let icon_rect = if cell.slot == ContainerSlot::Result && kind != ContainerKind::Anvil {
                Rect::from_min_size(
                    pos2(cell.rect.min.x + 5.0, cell.rect.min.y + 5.0),
                    vec2(16.0, 16.0),
                )
            } else {
                rect_icon(cell.rect)
            };
            draw_inv_stack(
                ctx,
                &painter,
                icon_rect,
                &stack,
                assets_root,
                icons,
                &mut self.bitmap,
            );
        }
        if let Some(p) = input.pointer {
            if let Some(cell) = cells_layout.iter().find(|c| c.rect.contains(p)) {
                painter.rect_filled(cell.rect, Rounding::ZERO, Color32::from_white_alpha(70));
            }
        }
        if let (Some(cursor), Some(p)) = (&inv.cursor, input.pointer) {
            if !cursor.is_empty() {
                let rect = Rect::from_min_size(pos2(p.x - 8.0, p.y - 8.0), vec2(16.0, 16.0));
                draw_inv_stack(
                    ctx,
                    &painter,
                    rect,
                    cursor,
                    assets_root,
                    icons,
                    &mut self.bitmap,
                );
            }
        }
        if let Some(name) = hovered_stack
            .map(|stack| self.stack_display_name(&stack))
            .or(hovered_text)
        {
            if let Some(p) = input.pointer {
                let w = self.bitmap.width(&name) + 8.0;
                let tip = Rect::from_min_size(pos2(p.x + 12.0, p.y + 12.0), vec2(w, 18.0));
                painter.rect_filled(
                    tip,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(16, 0, 16, 220),
                );
                self.bitmap.draw_left_top(
                    ctx,
                    &painter,
                    tip.min.x + 4.0,
                    tip.min.y + 5.0,
                    1.0,
                    &name,
                    (255, 255, 255),
                    false,
                );
            }
        }
        (event, None)
    }
}

#[cfg(test)]
mod container_geometry_tests {
    use super::*;

    fn rect_of(cells: &[ContainerCell], slot: ContainerSlot) -> Rect {
        cells
            .iter()
            .find(|c| c.slot == slot)
            .map(|c| c.rect)
            .expect("cell present")
    }

    #[test]
    fn crafting_layout_matches_texture() {
        let cells = container_cells(ContainerKind::CraftingTable, Pos2::ZERO);
        assert_eq!(
            rect_of(&cells, ContainerSlot::Container(0)).min,
            pos2(29.0, 16.0)
        );
        assert_eq!(
            rect_of(&cells, ContainerSlot::Container(8)).min,
            pos2(65.0, 52.0)
        );
        let result = rect_of(&cells, ContainerSlot::Result);
        assert_eq!(result.min, pos2(119.0, 30.0));
        assert_eq!(result.size(), vec2(26.0, 26.0));
        assert_eq!(
            rect_of(&cells, ContainerSlot::PlayerMain(9)).min,
            pos2(7.0, 83.0)
        );
        assert_eq!(
            rect_of(&cells, ContainerSlot::PlayerHotbar(8)).min,
            pos2(151.0, 141.0)
        );
        assert_eq!(
            container_panel_size(ContainerKind::CraftingTable),
            (176.0, 166.0)
        );
    }

    #[test]
    fn furnace_and_chest_layouts_match_texture() {
        let origin = Pos2::new(10.0, 20.0);
        let furnace = container_cells(ContainerKind::Furnace, origin);
        assert_eq!(
            rect_of(&furnace, ContainerSlot::Container(0)).min,
            pos2(65.0, 36.0)
        );
        assert_eq!(
            rect_of(&furnace, ContainerSlot::Container(1)).min,
            pos2(65.0, 72.0)
        );
        assert_eq!(
            rect_of(&furnace, ContainerSlot::Result).min,
            pos2(121.0, 50.0)
        );
        let chest = container_cells(ContainerKind::Chest, origin);
        assert_eq!(
            rect_of(&chest, ContainerSlot::Container(0)).min,
            pos2(17.0, 37.0)
        );
        assert_eq!(
            rect_of(&chest, ContainerSlot::Container(26)).min,
            pos2(161.0, 73.0)
        );
        assert_eq!(
            rect_of(&chest, ContainerSlot::PlayerMain(9)).min,
            pos2(17.0, 105.0)
        );
        assert_eq!(
            rect_of(&chest, ContainerSlot::PlayerHotbar(0)).min,
            pos2(17.0, 163.0)
        );
        // Single chest panel samples the bottom of generic_54.
        assert_eq!(
            container_texture_uv(ContainerKind::Chest),
            (0.0, 54.0, 176.0, 222.0)
        );
        assert_eq!(
            container_panel_size(ContainerKind::EnderChest),
            (176.0, 168.0)
        );
        // Hopper row is centred with five slots.
        let hopper = container_cells(ContainerKind::HopperLike, Pos2::ZERO);
        assert_eq!(
            rect_of(&hopper, ContainerSlot::Container(0)).min,
            pos2(43.0, 19.0)
        );
        assert_eq!(
            rect_of(&hopper, ContainerSlot::Container(4)).min,
            pos2(115.0, 19.0)
        );
        assert_eq!(
            rect_of(&hopper, ContainerSlot::PlayerMain(9)).min,
            pos2(7.0, 50.0)
        );
    }

    #[test]
    fn anvil_layout_matches_texture() {
        let cells = container_cells(ContainerKind::Anvil, Pos2::ZERO);
        // ContainerRepair slots (27,47) (76,47) (134,47), pattern
        // bounds at -1; the anvil result slot is a normal 18x18.
        assert_eq!(
            rect_of(&cells, ContainerSlot::Container(0)).min,
            pos2(26.0, 46.0)
        );
        assert_eq!(
            rect_of(&cells, ContainerSlot::Container(1)).min,
            pos2(75.0, 46.0)
        );
        let result = rect_of(&cells, ContainerSlot::Result);
        assert_eq!(result.min, pos2(133.0, 46.0));
        assert_eq!(result.size(), vec2(18.0, 18.0));
        assert_eq!(
            rect_of(&cells, ContainerSlot::PlayerMain(9)).min,
            pos2(7.0, 83.0)
        );
        assert_eq!(
            rect_of(&cells, ContainerSlot::PlayerHotbar(8)).min,
            pos2(151.0, 141.0)
        );
        assert_eq!(container_panel_size(ContainerKind::Anvil), (176.0, 166.0));
        assert_eq!(
            container_texture_uv(ContainerKind::Anvil),
            (0.0, 0.0, 176.0, 166.0)
        );
        assert_eq!(
            anvil_name_field_rect(Pos2::ZERO),
            Rect::from_min_size(pos2(62.0, 24.0), vec2(103.0, 12.0))
        );
    }

    #[test]
    fn enchanting_and_brewing_layouts_match_texture() {
        let cells = container_cells(ContainerKind::Enchanting, Pos2::ZERO);
        // ContainerEnchantment slots (15,47) and (35,47), pattern -1.
        assert_eq!(
            rect_of(&cells, ContainerSlot::Container(0)).min,
            pos2(14.0, 46.0)
        );
        assert_eq!(
            rect_of(&cells, ContainerSlot::Container(1)).min,
            pos2(34.0, 46.0)
        );
        assert_eq!(
            rect_of(&cells, ContainerSlot::PlayerMain(9)).min,
            pos2(7.0, 83.0)
        );
        assert_eq!(
            rect_of(&cells, ContainerSlot::PlayerHotbar(8)).min,
            pos2(151.0, 141.0)
        );
        assert_eq!(
            enchanting_button_rect(Pos2::ZERO, 0),
            Rect::from_min_size(pos2(60.0, 14.0), vec2(108.0, 19.0))
        );
        assert_eq!(enchanting_button_rect(Pos2::ZERO, 2).min, pos2(60.0, 52.0));

        let cells = container_cells(ContainerKind::BrewingStand, Pos2::ZERO);
        // ContainerBrewingStand: bottles (56,46) (79,53) (102,46),
        // ingredient (79,17), fuel kept from the typed state.
        for (slot, min) in [
            (0, pos2(55.0, 45.0)),
            (1, pos2(78.0, 52.0)),
            (2, pos2(101.0, 45.0)),
            (3, pos2(78.0, 16.0)),
            (4, pos2(16.0, 16.0)),
        ] {
            assert_eq!(rect_of(&cells, ContainerSlot::Container(slot)).min, min);
        }
        assert_eq!(
            rect_of(&cells, ContainerSlot::PlayerMain(9)).min,
            pos2(7.0, 83.0)
        );
        assert_eq!(
            container_panel_size(ContainerKind::BrewingStand),
            (176.0, 166.0)
        );
    }

    #[test]
    fn beacon_layout_matches_texture() {
        let cells = container_cells(ContainerKind::Beacon, Pos2::ZERO);
        // ContainerBeacon slot (136,110); player rows at x=36,
        // y=137/195, pattern bounds at -1.
        assert_eq!(
            rect_of(&cells, ContainerSlot::Container(0)).min,
            pos2(135.0, 109.0)
        );
        assert_eq!(
            rect_of(&cells, ContainerSlot::PlayerMain(9)).min,
            pos2(35.0, 136.0)
        );
        assert_eq!(
            rect_of(&cells, ContainerSlot::PlayerHotbar(8)).min,
            pos2(179.0, 194.0)
        );
        assert_eq!(container_panel_size(ContainerKind::Beacon), (230.0, 219.0));
        assert_eq!(
            container_texture_uv(ContainerKind::Beacon),
            (0.0, 0.0, 230.0, 219.0)
        );
        // Primary rows centre their buttons at x=76: two buttons at
        // 53/77, the lone strength button at 65; the secondary row has
        // regeneration at 144 and repeats the primary at 168.
        use mc189_sim::tile_entities::{EFFECT_REGENERATION, EFFECT_RESISTANCE, EFFECT_SPEED};
        assert_eq!(
            beacon_power_rect(Pos2::ZERO, 0, 0, 0).unwrap().min,
            pos2(53.0, 22.0)
        );
        assert_eq!(
            beacon_power_rect(Pos2::ZERO, 0, 1, 0).unwrap().min,
            pos2(77.0, 22.0)
        );
        assert_eq!(
            beacon_power_rect(Pos2::ZERO, 1, 0, 0).unwrap().min,
            pos2(53.0, 47.0)
        );
        assert_eq!(
            beacon_power_rect(Pos2::ZERO, 2, 0, 0).unwrap().min,
            pos2(65.0, 72.0)
        );
        assert_eq!(
            beacon_power_rect(Pos2::ZERO, 3, 0, 0).unwrap().min,
            pos2(144.0, 47.0)
        );
        assert_eq!(beacon_power_rect(Pos2::ZERO, 3, 1, 0), None);
        assert_eq!(
            beacon_power_rect(Pos2::ZERO, 3, 1, EFFECT_SPEED)
                .unwrap()
                .min,
            pos2(168.0, 47.0)
        );
        assert_eq!(
            beacon_confirm_rect(Pos2::ZERO),
            Rect::from_min_size(pos2(164.0, 107.0), vec2(22.0, 22.0))
        );
        assert_eq!(beacon_cancel_rect(Pos2::ZERO).min, pos2(190.0, 107.0));
        assert_eq!(beacon_effect_icon(EFFECT_SPEED), Some((0, 0)));
        assert_eq!(beacon_effect_icon(EFFECT_REGENERATION), Some((7, 0)));
        assert_eq!(beacon_effect_icon(EFFECT_RESISTANCE), Some((6, 1)));
        assert_eq!(beacon_effect_icon(2), None);
    }

    #[test]
    fn enchanting_row_enable_rules() {
        let offers = [7, 14, 30];
        let ids = [32, 34, -1];
        let mut panel = EnchantingPanel {
            offers: &offers,
            enchant_ids: &ids,
            lapis: 3,
            xp_levels: Some(30),
            creative: false,
        };
        assert!(panel.row_enabled(0) && panel.row_enabled(1) && panel.row_enabled(2));
        // Lapis cost is row + 1.
        panel.lapis = 1;
        assert!(panel.row_enabled(0));
        assert!(!panel.row_enabled(1));
        panel.lapis = 3;
        // Needs both row + 1 and the offer level.
        panel.xp_levels = Some(10);
        assert!(panel.row_enabled(0));
        assert!(!panel.row_enabled(1), "offer level 14 not affordable");
        // No XP state: the cost is shown but not deducted (seam).
        panel.xp_levels = None;
        assert!(panel.row_enabled(2));
        // Creative ignores requirements; a zero offer is never enabled
        // and rows past the offer array are not buttons.
        panel.xp_levels = Some(0);
        panel.creative = true;
        assert!(panel.row_enabled(2));
        assert!(!panel.row_enabled(3));
        // Preview line from the packed id: the id resolves to a lang
        // key, and with the real en_US.lang it renders the full name.
        assert_eq!(enchantment_lang_key(32), Some("enchantment.digging"));
        assert_eq!(enchantment_preview_line(&LangMap::new("en_US"), -1), None);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/vanilla-1.8.9");
        if root.join("assets/minecraft/lang/en_US.lang").is_file() {
            let lang = LangMap::load("en_US", find_lang_dir(&root).as_deref());
            assert_eq!(
                enchantment_preview_line(&lang, 32 | 3 << 8).as_deref(),
                Some("Efficiency III")
            );
        }
    }

    #[test]
    fn anvil_cost_line_rules() {
        let lang = LangMap::new("en_US");
        // No cost / no output hides the line.
        assert_eq!(anvil_cost_line(&lang, 0, false, false, false), None);
        assert_eq!(anvil_cost_line(&lang, 3, false, false, false), None);
        // Affordable result: green.
        let (text, color) = anvil_cost_line(&lang, 3, true, true, false).expect("cost line");
        assert_eq!(text, "Enchantment Cost: 3");
        assert_eq!(color, (128, 255, 32));
        // Result that cannot be taken: red.
        assert_eq!(
            anvil_cost_line(&lang, 3, true, false, false).map(|line| line.1),
            Some((255, 96, 96))
        );
        // 40+ in survival: "Too Expensive!" even without an output.
        let (text, color) = anvil_cost_line(&lang, 40, false, false, false).expect("expensive");
        assert_eq!(text, "Too Expensive!");
        assert_eq!(color, (255, 96, 96));
        // Creative ignores the cap.
        assert_eq!(anvil_cost_line(&lang, 40, false, true, true), None);
        assert_eq!(
            anvil_cost_line(&lang, 40, true, true, true).map(|line| line.1),
            Some((128, 255, 32))
        );
    }

    #[test]
    fn container_click_intent_rules() {
        use mc189_sim::inventory::ClickMode;
        let cells = container_cells(ContainerKind::CraftingTable, Pos2::ZERO);
        let bg = Rect::from_min_size(Pos2::ZERO, vec2(176.0, 166.0));
        let frame = |p: Pos2, primary: bool, shift: bool| InventoryPointerFrame {
            pointer: Some(p),
            primary_pressed: primary,
            secondary_pressed: false,
            middle_pressed: false,
            shift,
        };
        // Result cell (crafting result centre ~131,43) -> TakeResult.
        assert_eq!(
            container_click_intent(&cells, bg, None, &frame(pos2(131.0, 43.0), true, false)),
            Some(ContainerUiEvent::TakeResult)
        );
        // Shift-click a grid cell -> QuickMove.
        assert_eq!(
            container_click_intent(&cells, bg, None, &frame(pos2(38.0, 25.0), true, true)),
            Some(ContainerUiEvent::Click {
                mode: ClickMode::QuickMove,
                button: 0,
                slot: ContainerSlot::Container(0),
                hotbar_key: 0,
            })
        );
        // Number-key swap wins over pickup on a player slot.
        assert_eq!(
            container_click_intent(&cells, bg, Some(3), &frame(pos2(16.0, 150.0), true, false)),
            Some(ContainerUiEvent::Click {
                mode: ClickMode::SwapHotbar,
                button: 0,
                slot: ContainerSlot::PlayerHotbar(0),
                hotbar_key: 3,
            })
        );
        // Outside the panel -> Outside pickup (drop cursor).
        assert_eq!(
            container_click_intent(&cells, bg, None, &frame(pos2(300.0, 300.0), true, false)),
            Some(ContainerUiEvent::Click {
                mode: ClickMode::Pickup,
                button: 0,
                slot: ContainerSlot::Outside,
                hotbar_key: 0,
            })
        );
        // Panel background (arrow area, no cell) -> no event.
        assert_eq!(
            container_click_intent(&cells, bg, None, &frame(pos2(100.0, 43.0), true, false)),
            None
        );
    }
}

/// Icon rect inside a slot cell (16x16 at +1,+1).
fn rect_icon(cell: Rect) -> Rect {
    Rect::from_min_size(pos2(cell.min.x + 1.0, cell.min.y + 1.0), vec2(16.0, 16.0))
}

/// Draw one stack icon + shadowed count (when > 1) into `rect`.
#[allow(clippy::too_many_arguments)]
fn draw_inv_stack(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    stack: &mc189_sim::inventory::ItemStack,
    assets_root: &Path,
    icons: &mut crate::hud::HudIcons,
    bitmap: &mut BitmapText,
) {
    if let Some(tex) = icons.stack_texture(ctx, assets_root, stack.id, stack.damage) {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(tex.id(), rect, uv, Color32::WHITE);
    }
    if stack.count > 1 {
        bitmap.draw_right_bottom(
            ctx,
            painter,
            pos2(rect.max.x - 1.0, rect.max.y - 1.0),
            1.0,
            &stack.count.to_string(),
            (255, 255, 255),
            true,
        );
    }
}

impl ScreensUi {
    /// Unified entry point: dispatch on [`ScreensUi::screen`], handle
    /// Escape (cancel capture / back / close-from-pause), and return
    /// at most one action. No-op (returns `None`) when closed.
    pub fn draw(
        &mut self,
        ctx: &Context,
        settings: &mut GameSettings,
        assets_root: &Path,
    ) -> Option<UiAction> {
        if !self.is_open() {
            return None;
        }
        self.ensure_assets(ctx, assets_root, &settings.language.clone());
        self.bitmap.ensure(ctx, assets_root, "mc189-screens-font");
        settings.clamp();

        let input = frame_input(ctx);
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.listening.is_some() {
                self.listening = None;
                return None;
            }
            if self.screen == UiScreen::Pause {
                self.close();
                return Some(UiAction::BackToGame);
            }
            self.done_target();
            return Some(UiAction::Done);
        }

        let screen_rect = ctx.screen_rect();
        let painter =
            ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("mc189-screens-ui")));
        // The pause screen always dims the live world behind it
        // (vanilla `drawDefaultBackground` with a world loaded);
        // sub-screens opened from pause inherit the caller's
        // `background` choice, no-world menus keep the dirt tiles.
        let background = if self.screen == UiScreen::Pause {
            ScreenBackground::DimGradient
        } else {
            self.background
        };
        draw_background(&painter, self.dirt.as_ref(), background, screen_rect);
        let tex = self.widgets.clone();

        match self.screen {
            UiScreen::None => None,
            UiScreen::Pause => {
                self.draw_pause(&painter, tex.as_ref(), &input, ctx, settings, screen_rect)
            }
            UiScreen::Options => {
                self.draw_options(&painter, tex.as_ref(), &input, ctx, settings, screen_rect)
            }
            UiScreen::Video => {
                self.draw_video(&painter, tex.as_ref(), &input, ctx, settings, screen_rect)
            }
            UiScreen::Controls => {
                self.draw_controls(&painter, tex.as_ref(), &input, ctx, settings, screen_rect)
            }
            UiScreen::MouseSettings => {
                self.draw_mouse_settings(&painter, tex.as_ref(), &input, ctx, settings, screen_rect)
            }
            UiScreen::Language => {
                self.draw_language(&painter, tex.as_ref(), &input, ctx, settings, screen_rect)
            }
            UiScreen::MusicSounds => {
                self.draw_music_sounds(&painter, tex.as_ref(), &input, ctx, settings, screen_rect)
            }
            UiScreen::Chat => {
                self.draw_chat(&painter, tex.as_ref(), &input, ctx, settings, screen_rect)
            }
            UiScreen::Snooper => {
                self.draw_snooper(&painter, tex.as_ref(), &input, ctx, settings, screen_rect)
            }
            // Routed through draw_with_inventory by the integrator
            // (it needs the live inventory); Escape/Done above still
            // applies if draw() is called directly.
            UiScreen::Inventory => None,
            UiScreen::CraftingTable
            | UiScreen::Chest
            | UiScreen::Furnace
            | UiScreen::Container
            | UiScreen::Anvil => None,
        }
    }

    /// Pause (`GuiIngameMenu`, singleplayer), vanilla geometry
    /// ([`pause_layout`]): centred white `menu.game` title at y=40
    /// over the dimmed world; Back to Game full width; an
    /// Achievements / Statistics 98px pair; an empty row; an
    /// Options... / Open to LAN 98px pair (LAN enabled: this client
    /// runs an integrated singleplayer world that is not public);
    /// Save and Quit to Title full width. Achievements/Statistics
    /// and Open to LAN have no screens in this slice: they return
    /// their actions and stay on the pause screen.
    pub fn draw_pause(
        &mut self,
        painter: &Painter,
        tex: Option<&TextureHandle>,
        input: &FrameInput,
        ctx: &Context,
        settings: &mut GameSettings,
        screen: Rect,
    ) -> Option<UiAction> {
        settings.clamp();
        let lang = self.lang.clone();
        let layout = pause_layout(screen.width(), screen.height());
        let at = |r: Rect| r.translate(screen.min.to_vec2());
        self.bitmap.draw_centered_top(
            ctx,
            painter,
            // Vanilla centres on the integer `width / 2`.
            screen.min.x + (screen.width() as i32 / 2) as f32,
            screen.min.y + layout.title_y,
            1.0,
            lang.get("menu.game"),
            (255, 255, 255),
            true,
        );
        let mut action: Option<UiAction> = None;
        let mut click = |act: UiAction| action = Some(act);
        let rows: [(Rect, &str, UiAction); 6] = [
            (
                at(layout.back_to_game),
                "menu.returnToGame",
                UiAction::BackToGame,
            ),
            (
                at(layout.achievements),
                "gui.achievements",
                UiAction::OpenAchievements,
            ),
            (at(layout.stats), "gui.stats", UiAction::OpenStats),
            (at(layout.options), "menu.options", UiAction::OpenOptions),
            (
                at(layout.share_to_lan),
                "menu.shareToLan",
                UiAction::OpenToLan,
            ),
            (
                at(layout.save_and_quit),
                "menu.returnToMenu",
                UiAction::SaveAndQuitToTitle,
            ),
        ];
        for (rect, key, act) in rows {
            let label = lang.get(key).to_string();
            if widget_button(
                &mut self.bitmap,
                ctx,
                painter,
                tex,
                input,
                key,
                rect,
                &label,
                true,
            ) {
                click(act);
            }
        }
        if matches!(action, Some(UiAction::BackToGame)) {
            self.close();
        } else if matches!(action, Some(UiAction::OpenOptions)) {
            self.open(UiScreen::Options);
        }
        action
    }

    /// Options (GuiOptions): two-column grid + Done at the bottom.
    /// Row order/exact anchors are MED confidence (see module doc);
    /// every control is lang-evidenced. At minimum GUI height the
    /// last rows sit under the Done button (drawn last) — same
    /// squeeze as vanilla's 240px minimum.
    pub fn draw_options(
        &mut self,
        painter: &Painter,
        tex: Option<&TextureHandle>,
        input: &FrameInput,
        ctx: &Context,
        settings: &mut GameSettings,
        screen: Rect,
    ) -> Option<UiAction> {
        settings.clamp();
        let lang = self.lang.clone();
        title(
            &mut self.bitmap,
            ctx,
            painter,
            screen,
            12.0,
            lang.get("options.title"),
        );
        let (lx, rx) = half_cols(screen);
        let y0 = 30.0;
        let row = |i: usize| y0 + BUTTON_PITCH * i as f32;
        let mut action: Option<UiAction> = None;

        // FOV slider | Difficulty cycle
        let fov_frac = (settings.fov - FOV_MIN) / (FOV_MAX - FOV_MIN);
        let fov_label = format!(
            "{}: {}",
            lang.get("options.fov"),
            settings.fov.round() as i32
        );
        let new_frac = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "fov",
            cell(lx, row(0), HALF_BUTTON_W),
            fov_frac,
            &fov_label,
        );
        settings.set_fov(FOV_MIN + new_frac * (FOV_MAX - FOV_MIN));
        let label = cycle_label(&lang, "options.difficulty", settings.difficulty.label_key());
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "difficulty",
            cell(rx, row(0), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.cycle_difficulty();
        }

        // Graphics cycle | Render Distance slider
        let label = cycle_label(&lang, "options.graphics", settings.graphics.label_key());
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "graphics",
            cell(lx, row(1), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.cycle_graphics();
        }
        let rd_frac = (settings.render_distance - MIN_RENDER_DISTANCE) as f32
            / (MAX_RENDER_DISTANCE - MIN_RENDER_DISTANCE) as f32;
        let rd_label = format!(
            "{}: {} chunks",
            lang.get("options.renderDistance"),
            settings.render_distance
        );
        let new_frac = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "render_distance",
            cell(rx, row(1), HALF_BUTTON_W),
            rd_frac,
            &rd_label,
        );
        settings.set_render_distance(
            MIN_RENDER_DISTANCE
                + (new_frac * (MAX_RENDER_DISTANCE - MIN_RENDER_DISTANCE) as f32).round() as i32,
        );

        // Particles cycle | GUI Scale cycle
        let label = cycle_label(&lang, "options.particles", settings.particles.label_key());
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "particles",
            cell(lx, row(2), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.cycle_particles();
        }
        let label = cycle_label(&lang, "options.guiScale", settings.gui_scale.label_key());
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "gui_scale",
            cell(rx, row(2), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.cycle_gui_scale();
        }

        // View Bobbing | Mouse Settings...
        let label = toggle_label(&lang, "options.viewBobbing", settings.view_bobbing);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "view_bobbing",
            cell(lx, row(3), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.view_bobbing = !settings.view_bobbing;
        }
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "mouse_settings",
            cell(rx, row(3), HALF_BUTTON_W),
            "Mouse Settings...",
            true,
        ) {
            self.open(UiScreen::MouseSettings);
            action = Some(UiAction::OpenMouseSettings);
        }

        // Music & Sounds... | Video Settings...
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "sounds",
            cell(lx, row(4), HALF_BUTTON_W),
            lang.get("options.sounds"),
            true,
        ) {
            self.open(UiScreen::MusicSounds);
            action = Some(UiAction::OpenMusicSounds);
        }
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "video",
            cell(rx, row(4), HALF_BUTTON_W),
            lang.get("options.video"),
            true,
        ) {
            self.open(UiScreen::Video);
            action = Some(UiAction::OpenVideoSettings);
        }

        // Controls... | Language...
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "controls",
            cell(lx, row(5), HALF_BUTTON_W),
            lang.get("options.controls"),
            true,
        ) {
            self.open(UiScreen::Controls);
            action = Some(UiAction::OpenControls);
        }
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "language",
            cell(rx, row(5), HALF_BUTTON_W),
            lang.get("options.language"),
            true,
        ) {
            self.open(UiScreen::Language);
            action = Some(UiAction::OpenLanguage);
        }

        // Chat Settings... | Snooper Settings...
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "chat",
            cell(lx, row(6), HALF_BUTTON_W),
            lang.get("options.chat.title"),
            true,
        ) {
            self.open(UiScreen::Chat);
            action = Some(UiAction::OpenChatSettings);
        }
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "snooper",
            cell(rx, row(6), HALF_BUTTON_W),
            lang.get("options.snooper.view"),
            true,
        ) {
            self.open(UiScreen::Snooper);
            action = Some(UiAction::OpenSnooperSettings);
        }

        // Skin Customization... (stub, disabled) | Resource Packs... (stub action)
        widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "skin",
            cell(lx, row(7), HALF_BUTTON_W),
            lang.get("options.skinCustomisation"),
            false,
        );
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "resource_packs",
            cell(rx, row(7), HALF_BUTTON_W),
            lang.get("options.resourcepack"),
            true,
        ) {
            // No resource-pack screen here (screen unchanged).
            action = Some(UiAction::OpenResourcePacks);
        }

        // Broadcast Settings... (stub, disabled) | Super Secret Settings
        widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "broadcast",
            cell(lx, row(8), HALF_BUTTON_W),
            lang.get("options.stream"),
            false,
        );
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "super_secret",
            cell(rx, row(8), HALF_BUTTON_W),
            "Super Secret Settings",
            true,
        ) {
            action = Some(UiAction::SuperSecretSettings);
        }

        if done_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            screen,
            lang.get("gui.done"),
        ) {
            self.done_target();
            return Some(UiAction::Done);
        }
        action
    }

    /// Video Settings (GuiVideoSettings). No resolution picker
    /// (vanilla 1.8.9 has none — see module evidence); Fullscreen is
    /// a cycle button returning [`UiAction::ToggleFullscreen`].
    /// Smooth Lighting is the 3-state `options.ao` cycle.
    pub fn draw_video(
        &mut self,
        painter: &Painter,
        tex: Option<&TextureHandle>,
        input: &FrameInput,
        ctx: &Context,
        settings: &mut GameSettings,
        screen: Rect,
    ) -> Option<UiAction> {
        settings.clamp();
        let lang = self.lang.clone();
        title(
            &mut self.bitmap,
            ctx,
            painter,
            screen,
            12.0,
            lang.get("options.videoTitle"),
        );
        let (lx, rx) = half_cols(screen);
        let y0 = 30.0;
        let row = |i: usize| y0 + BUTTON_PITCH * i as f32;
        let mut action: Option<UiAction> = None;

        // FOV | Render Distance
        let fov_frac = (settings.fov - FOV_MIN) / (FOV_MAX - FOV_MIN);
        let label = format!(
            "{}: {}",
            lang.get("options.fov"),
            settings.fov.round() as i32
        );
        let v = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "v_fov",
            cell(lx, row(0), HALF_BUTTON_W),
            fov_frac,
            &label,
        );
        settings.set_fov(FOV_MIN + v * (FOV_MAX - FOV_MIN));
        let rd_frac = (settings.render_distance - MIN_RENDER_DISTANCE) as f32
            / (MAX_RENDER_DISTANCE - MIN_RENDER_DISTANCE) as f32;
        let label = format!(
            "{}: {} chunks",
            lang.get("options.renderDistance"),
            settings.render_distance
        );
        let v = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "v_rd",
            cell(rx, row(0), HALF_BUTTON_W),
            rd_frac,
            &label,
        );
        settings.set_render_distance(
            MIN_RENDER_DISTANCE
                + (v * (MAX_RENDER_DISTANCE - MIN_RENDER_DISTANCE) as f32).round() as i32,
        );

        // Graphics | Smooth Lighting
        let label = cycle_label(&lang, "options.graphics", settings.graphics.label_key());
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_graphics",
            cell(lx, row(1), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.cycle_graphics();
        }
        let label = cycle_label(&lang, "options.ao", settings.smooth_lighting.label_key());
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_smooth",
            cell(rx, row(1), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.cycle_smooth_lighting();
        }

        // Clouds | Particles
        let label = cycle_label(&lang, "options.renderClouds", settings.clouds.label_key());
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_clouds",
            cell(lx, row(2), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.cycle_clouds();
        }
        let label = cycle_label(&lang, "options.particles", settings.particles.label_key());
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_particles",
            cell(rx, row(2), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.cycle_particles();
        }

        // GUI Scale | Mipmap Levels
        let label = cycle_label(&lang, "options.guiScale", settings.gui_scale.label_key());
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_gui_scale",
            cell(lx, row(3), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.cycle_gui_scale();
        }
        let label = format!(
            "{}: {}",
            lang.get("options.mipmapLevels"),
            settings.mipmap_levels
        );
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_mipmap",
            cell(rx, row(3), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.cycle_mipmap();
        }

        // Max Framerate slider | Brightness slider
        let fr_frac = frac_from_framerate(settings.max_framerate);
        let fr_label = if settings.framerate_unlimited() {
            cycle_label(
                &lang,
                "options.framerateLimit",
                "options.framerateLimit.max",
            )
        } else {
            format!(
                "{}: {}",
                lang.get("options.framerateLimit"),
                settings.max_framerate
            )
        };
        let v = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "v_framerate",
            cell(lx, row(4), HALF_BUTTON_W),
            fr_frac,
            &fr_label,
        );
        settings.set_max_framerate(framerate_from_frac(v));
        let label = format!(
            "{}: {}%",
            lang.get("options.gamma"),
            (settings.brightness * 100.0).round() as i32
        );
        let v = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "v_gamma",
            cell(rx, row(4), HALF_BUTTON_W),
            settings.brightness,
            &label,
        );
        settings.brightness = v.clamp(0.0, 1.0);

        // Fullscreen | Use VSync
        let label = toggle_label(&lang, "options.fullscreen", settings.fullscreen);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_fullscreen",
            cell(lx, row(5), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.fullscreen = !settings.fullscreen;
            action = Some(UiAction::ToggleFullscreen(settings.fullscreen));
        }
        let label = toggle_label(&lang, "options.vsync", settings.use_vsync);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_vsync",
            cell(rx, row(5), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.use_vsync = !settings.use_vsync;
        }

        // Use VBOs | Advanced OpenGL
        let label = toggle_label(&lang, "options.vbo", settings.use_vbo);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_vbo",
            cell(lx, row(6), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.use_vbo = !settings.use_vbo;
        }
        let label = toggle_label(&lang, "options.advancedOpengl", settings.advanced_opengl);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_advgl",
            cell(rx, row(6), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.advanced_opengl = !settings.advanced_opengl;
        }

        // Alternate Blocks | Entity Shadows
        let label = toggle_label(
            &lang,
            "options.blockAlternatives",
            settings.alternate_blocks,
        );
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_altblocks",
            cell(lx, row(7), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.alternate_blocks = !settings.alternate_blocks;
        }
        let label = toggle_label(&lang, "options.entityShadows", settings.entity_shadows);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_shadows",
            cell(rx, row(7), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.entity_shadows = !settings.entity_shadows;
        }

        // View Bobbing | Saturation slider
        let label = toggle_label(&lang, "options.viewBobbing", settings.view_bobbing);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_bobbing",
            cell(lx, row(8), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.view_bobbing = !settings.view_bobbing;
        }
        let label = format!(
            "{}: {}%",
            lang.get("options.saturation"),
            (settings.saturation * 100.0).round() as i32
        );
        let v = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "v_sat",
            cell(rx, row(8), HALF_BUTTON_W),
            settings.saturation,
            &label,
        );
        settings.saturation = v.clamp(0.0, 1.0);

        // Enable FBOs | 3D Anaglyph
        let label = toggle_label(&lang, "options.fboEnable", settings.enable_fbo);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_fbo",
            cell(lx, row(9), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.enable_fbo = !settings.enable_fbo;
        }
        let label = toggle_label(&lang, "options.anaglyph", settings.anaglyph_3d);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_anaglyph",
            cell(rx, row(9), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.anaglyph_3d = !settings.anaglyph_3d;
        }

        // Bottom row: Super Secret Settings | Done (150px pair).
        let bottom_y = screen.max.y - 29.0;
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_super_secret",
            cell(lx, bottom_y, HALF_BUTTON_W),
            "Super Secret Settings",
            true,
        ) {
            action = Some(UiAction::SuperSecretSettings);
        }
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "v_done",
            cell(rx, bottom_y, HALF_BUTTON_W),
            lang.get("gui.done"),
            true,
        ) {
            self.done_target();
            return Some(UiAction::Done);
        }
        action
    }

    /// Controls (GuiControls): scrollable bind table. Clicking a
    /// keyboard row enters listening state ("Press a key..."); the
    /// next key-down (via [`capture_from_events`] over this frame's
    /// egui events) binds it, Escape cancels. Mouse rows are fixed
    /// labels in v1 (disabled). A per-row Reset button appears when
    /// the bind differs from its default.
    pub fn draw_controls(
        &mut self,
        painter: &Painter,
        tex: Option<&TextureHandle>,
        input: &FrameInput,
        ctx: &Context,
        settings: &mut GameSettings,
        screen: Rect,
    ) -> Option<UiAction> {
        settings.clamp();
        let lang = self.lang.clone();
        title(
            &mut self.bitmap,
            ctx,
            painter,
            screen,
            12.0,
            lang.get("controls.title"),
        );

        // Capture scan first (events of this frame).
        if let Some(target) = self.listening {
            let events = ctx.input(|i| i.events.clone());
            match capture_from_events(&events) {
                CaptureOutcome::Bind(bind) => {
                    settings.keybinds.set(target, bind);
                    self.listening = None;
                }
                CaptureOutcome::Cancel => {
                    self.listening = None;
                }
                CaptureOutcome::None => {}
            }
        }

        let list_top = 36.0;
        let footer_two = screen.max.y - 29.0 - BUTTON_PITCH; // Mouse Settings / Reset Keys row
        let list_bottom = footer_two - 8.0;
        let list_h = (list_bottom - list_top).max(0.0);

        // Build row list: mouse-fixed first, then keyboard, then hotbar.
        let mut rows: Vec<BindTarget> =
            vec![BindTarget::Attack, BindTarget::Use, BindTarget::PickItem];
        rows.extend(BindTarget::KEYBOARD_ROWS.iter().copied());
        for i in 0..9 {
            rows.push(BindTarget::Hotbar(i));
        }
        let total_h = BUTTON_PITCH * rows.len() as f32;
        let max_scroll = (total_h - list_h).max(0.0);
        let wheel = ctx.input(|i| i.raw_scroll_delta.y);
        if hovered(
            input,
            Rect::from_min_size(pos2(screen.min.x, list_top), vec2(screen.width(), list_h)),
        ) {
            self.scroll_controls = (self.scroll_controls - wheel).clamp(0.0, max_scroll);
        } else {
            self.scroll_controls = self.scroll_controls.clamp(0.0, max_scroll);
        }

        let label_x = screen.center().x - 155.0;
        let bind_x = screen.center().x + 5.0;
        for (idx, target) in rows.iter().enumerate() {
            let y = list_top + BUTTON_PITCH * idx as f32 - self.scroll_controls;
            if y + BUTTON_H < list_top || y > list_bottom {
                continue;
            }
            let name = lang.get(&target.label_key()).to_string();
            let bind = settings.keybinds.get(*target);
            let is_listening = self.listening == Some(*target);
            // Action name, left-aligned in the left column.
            self.bitmap.draw_left_top(
                ctx,
                painter,
                label_x + 4.0,
                y + BUTTON_H / 2.0 - GLYPH_HEIGHT_PX / 2.0,
                1.0,
                &name,
                TEXT_NORMAL,
                true,
            );
            let fixed = target.is_mouse_fixed();
            let bind_label = if is_listening {
                "Press a key...".to_string()
            } else {
                key_display(bind, &lang)
            };
            let rect = cell(bind_x, y, HALF_BUTTON_W);
            if widget_button(
                &mut self.bitmap,
                ctx,
                painter,
                tex,
                input,
                "bind",
                rect,
                &bind_label,
                !fixed,
            ) {
                self.listening = Some(*target);
            }
            // Per-row reset when modified.
            if !fixed && !settings.keybinds.is_default(*target) {
                let reset_rect = cell(bind_x - 52.0, y, 48.0);
                if widget_button(
                    &mut self.bitmap,
                    ctx,
                    painter,
                    tex,
                    input,
                    "bind_reset",
                    reset_rect,
                    lang.get("controls.reset"),
                    true,
                ) {
                    let dflt = Keybinds::default().get(*target);
                    settings.keybinds.set(*target, dflt);
                }
            }
        }

        // Footer: Mouse Settings... | Reset Keys, then Done.
        let mut action = None;
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "mouse_settings",
            cell(label_x, footer_two, HALF_BUTTON_W),
            "Mouse Settings...",
            true,
        ) {
            self.open(UiScreen::MouseSettings);
            action = Some(UiAction::OpenMouseSettings);
        }
        let reset_label = lang.get("controls.resetAll").to_string();
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "reset_all",
            cell(bind_x, footer_two, HALF_BUTTON_W),
            &reset_label,
            true,
        ) {
            settings.keybinds.reset();
            self.listening = None;
        }
        if done_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            screen,
            lang.get("gui.done"),
        ) {
            self.done_target();
            return Some(UiAction::Done);
        }
        action
    }

    /// Mouse Settings (GuiMouseSettings): sensitivity + invert +
    /// touchscreen. Title is a hardcoded vanilla string (no lang key).
    pub fn draw_mouse_settings(
        &mut self,
        painter: &Painter,
        tex: Option<&TextureHandle>,
        input: &FrameInput,
        ctx: &Context,
        settings: &mut GameSettings,
        screen: Rect,
    ) -> Option<UiAction> {
        settings.clamp();
        let lang = self.lang.clone();
        title(
            &mut self.bitmap,
            ctx,
            painter,
            screen,
            12.0,
            "Mouse Settings",
        );
        let (lx, rx) = half_cols(screen);
        let y0 = 44.0;
        let row = |i: usize| y0 + BUTTON_PITCH * i as f32;

        let label = format!(
            "{}: {}%",
            lang.get("options.sensitivity"),
            (settings.mouse_sensitivity * 100.0).round() as i32
        );
        let v = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "sens",
            cell(lx, row(0), HALF_BUTTON_W),
            settings.mouse_sensitivity,
            &label,
        );
        settings.set_mouse_sensitivity(v);

        let label = toggle_label(&lang, "options.invertMouse", settings.invert_mouse_y);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "invert",
            cell(lx, row(1), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.invert_mouse_y = !settings.invert_mouse_y;
        }
        let label = toggle_label(&lang, "options.touchscreen", settings.touchscreen);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "touchscreen",
            cell(rx, row(1), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.touchscreen = !settings.touchscreen;
        }

        if done_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            screen,
            lang.get("gui.done"),
        ) {
            self.done_target();
            return Some(UiAction::Done);
        }
        None
    }

    /// Language (GuiLanguage): scrollable locale list from the
    /// prepared assets; click selects + reloads [`LangMap`].
    pub fn draw_language(
        &mut self,
        painter: &Painter,
        tex: Option<&TextureHandle>,
        input: &FrameInput,
        ctx: &Context,
        settings: &mut GameSettings,
        screen: Rect,
    ) -> Option<UiAction> {
        settings.clamp();
        let lang = self.lang.clone();
        title(
            &mut self.bitmap,
            ctx,
            painter,
            screen,
            12.0,
            lang.get("options.language"),
        );
        let list_top = 36.0;
        let list_bottom = screen.max.y - 29.0 - BUTTON_PITCH - 16.0;
        let list_h = (list_bottom - list_top).max(0.0);
        let row_h = 20.0;
        let list_w = 310.0;
        let list_x = screen.center().x - list_w / 2.0;
        let list_rect = Rect::from_min_size(pos2(list_x, list_top), vec2(list_w, list_h));

        let total_h = row_h * self.languages.len() as f32;
        let max_scroll = (total_h - list_h).max(0.0);
        let wheel = ctx.input(|i| i.raw_scroll_delta.y);
        if hovered(input, list_rect) {
            self.scroll_language = (self.scroll_language - wheel).clamp(0.0, max_scroll);
        } else {
            self.scroll_language = self.scroll_language.clamp(0.0, max_scroll);
        }
        let mut action = None;

        // Selected row highlight + rows.
        for (idx, info) in self.languages.iter().enumerate() {
            let y = list_top + row_h * idx as f32 - self.scroll_language;
            if y + row_h < list_top || y > list_bottom {
                continue;
            }
            let rect = Rect::from_min_size(pos2(list_x, y), vec2(list_w, row_h));
            let selected = info.code == settings.language;
            if selected {
                painter.rect_filled(rect, Rounding::ZERO, Color32::from_rgb(90, 90, 90));
            } else if hovered(input, rect) {
                painter.rect_filled(rect, Rounding::ZERO, Color32::from_rgb(60, 60, 60));
            }
            let rgb = if selected { TEXT_HOVER } else { TEXT_NORMAL };
            shadowed_text(
                &mut self.bitmap,
                ctx,
                painter,
                rect.center(),
                &info.display(),
                rgb,
            );
            if clicked(input, rect, true) && info.code != settings.language {
                settings.language = info.code.clone();
                action = Some(UiAction::LanguageChanged(info.code.clone()));
            }
        }
        // Warning line above Done (options.languageWarning).
        let warn_y = screen.max.y - 29.0 - 14.0;
        shadowed_text(
            &mut self.bitmap,
            ctx,
            painter,
            pos2(screen.center().x, warn_y),
            lang.get("options.languageWarning"),
            TEXT_NORMAL,
        );
        if done_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            screen,
            lang.get("gui.done"),
        ) {
            self.done_target();
            return Some(UiAction::Done);
        }
        action
    }

    /// Music & Sound Options (GuiOptionsSounds): nine category
    /// sliders (`soundCategory.*`), stored only.
    pub fn draw_music_sounds(
        &mut self,
        painter: &Painter,
        tex: Option<&TextureHandle>,
        input: &FrameInput,
        ctx: &Context,
        settings: &mut GameSettings,
        screen: Rect,
    ) -> Option<UiAction> {
        settings.clamp();
        let lang = self.lang.clone();
        title(
            &mut self.bitmap,
            ctx,
            painter,
            screen,
            12.0,
            lang.get("options.sounds.title"),
        );
        let (lx, rx) = half_cols(screen);
        let y0 = 36.0;
        let row = |i: usize| y0 + BUTTON_PITCH * i as f32;
        let ids: [&'static str; 9] = [
            "snd_master",
            "snd_music",
            "snd_block",
            "snd_hostile",
            "snd_neutral",
            "snd_player",
            "snd_ambient",
            "snd_weather",
            "snd_record",
        ];
        for (i, key) in SOUND_CATEGORIES.iter().enumerate() {
            let col = if i % 2 == 0 { lx } else { rx };
            let r = i / 2;
            let value = settings.sounds.get(i);
            let label = format!("{}: {}%", lang.get(key), (value * 100.0).round() as i32);
            let v = widget_slider(
                &mut self.bitmap,
                ctx,
                painter,
                tex,
                input,
                &mut self.dragging,
                ids[i],
                cell(col, row(r), HALF_BUTTON_W),
                value,
                &label,
            );
            settings.sounds.set(i, v);
        }
        if done_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            screen,
            lang.get("gui.done"),
        ) {
            self.done_target();
            return Some(UiAction::Done);
        }
        None
    }

    /// Chat Settings (GuiChatOptions): visibility cycle, five
    /// sliders, three toggles. Stored only.
    pub fn draw_chat(
        &mut self,
        painter: &Painter,
        tex: Option<&TextureHandle>,
        input: &FrameInput,
        ctx: &Context,
        settings: &mut GameSettings,
        screen: Rect,
    ) -> Option<UiAction> {
        settings.clamp();
        let lang = self.lang.clone();
        title(
            &mut self.bitmap,
            ctx,
            painter,
            screen,
            12.0,
            lang.get("options.chat.title"),
        );
        let (lx, rx) = half_cols(screen);
        let y0 = 36.0;
        let row = |i: usize| y0 + BUTTON_PITCH * i as f32;

        // Chat visibility | Colors
        let label = cycle_label(
            &lang,
            "options.chat.visibility",
            settings.chat.visibility.label_key(),
        );
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "chat_vis",
            cell(lx, row(0), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.chat.visibility = settings.chat.visibility.cycle();
        }
        let label = toggle_label(&lang, "options.chat.color", settings.chat.colors);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "chat_color",
            cell(rx, row(0), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.chat.colors = !settings.chat.colors;
        }
        // Scale | Width
        let label = format!(
            "{}: {}%",
            lang.get("options.chat.scale"),
            (settings.chat.scale * 100.0).round() as i32
        );
        let v = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "chat_scale",
            cell(lx, row(1), HALF_BUTTON_W),
            settings.chat.scale,
            &label,
        );
        settings.chat.scale = v.clamp(0.0, 1.0);
        let label = format!(
            "{}: {}%",
            lang.get("options.chat.width"),
            (settings.chat.width * 100.0).round() as i32
        );
        let v = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "chat_width",
            cell(rx, row(1), HALF_BUTTON_W),
            settings.chat.width,
            &label,
        );
        settings.chat.width = v.clamp(0.0, 1.0);
        // Opacity | Focused Height
        let label = format!(
            "{}: {}%",
            lang.get("options.chat.opacity"),
            (settings.chat.opacity * 100.0).round() as i32
        );
        let v = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "chat_opacity",
            cell(lx, row(2), HALF_BUTTON_W),
            settings.chat.opacity,
            &label,
        );
        settings.chat.opacity = v.clamp(0.0, 1.0);
        let label = format!(
            "{}: {}%",
            lang.get("options.chat.height.focused"),
            (settings.chat.height_focused * 100.0).round() as i32
        );
        let v = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "chat_hf",
            cell(rx, row(2), HALF_BUTTON_W),
            settings.chat.height_focused,
            &label,
        );
        settings.chat.height_focused = v.clamp(0.0, 1.0);
        // Unfocused Height | Web Links
        let label = format!(
            "{}: {}%",
            lang.get("options.chat.height.unfocused"),
            (settings.chat.height_unfocused * 100.0).round() as i32
        );
        let v = widget_slider(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            &mut self.dragging,
            "chat_hu",
            cell(lx, row(3), HALF_BUTTON_W),
            settings.chat.height_unfocused,
            &label,
        );
        settings.chat.height_unfocused = v.clamp(0.0, 1.0);
        let label = toggle_label(&lang, "options.chat.links", settings.chat.links);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "chat_links",
            cell(rx, row(3), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.chat.links = !settings.chat.links;
        }
        // Prompt on Links
        let label = toggle_label(
            &lang,
            "options.chat.links.prompt",
            settings.chat.links_prompt,
        );
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "chat_prompt",
            cell(lx, row(4), HALF_BUTTON_W),
            &label,
            true,
        ) {
            settings.chat.links_prompt = !settings.chat.links_prompt;
        }

        if done_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            screen,
            lang.get("gui.done"),
        ) {
            self.done_target();
            return Some(UiAction::Done);
        }
        None
    }

    /// Snooper Settings (GuiSnooper): allow-toggle + description.
    /// The machine-spec list itself is not implemented (documented
    /// stub); toggling `settings.snooper` is live.
    pub fn draw_snooper(
        &mut self,
        painter: &Painter,
        tex: Option<&TextureHandle>,
        input: &FrameInput,
        ctx: &Context,
        settings: &mut GameSettings,
        screen: Rect,
    ) -> Option<UiAction> {
        settings.clamp();
        let lang = self.lang.clone();
        title(
            &mut self.bitmap,
            ctx,
            painter,
            screen,
            12.0,
            lang.get("options.snooper.title"),
        );
        let x = screen.center().x - 100.0;
        let label = toggle_label(&lang, "options.snooper", settings.snooper);
        if widget_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            "snooper_toggle",
            cell(x, 44.0, BUTTON_W),
            &label,
            true,
        ) {
            settings.snooper = !settings.snooper;
        }
        let desc = lang.get("options.snooper.desc").to_string();
        // Wrap by real glyph advances when the bitmap font is
        // loaded (coarse char wrap in the fallback path).
        let lines = self.bitmap.wrap(&desc, (screen.width() - 40.0).max(20.0));
        for (i, line) in lines.iter().enumerate() {
            shadowed_text(
                &mut self.bitmap,
                ctx,
                painter,
                pos2(screen.center().x, 84.0 + BUTTON_PITCH * i as f32),
                line,
                TEXT_NORMAL,
            );
        }
        if done_button(
            &mut self.bitmap,
            ctx,
            painter,
            tex,
            input,
            screen,
            lang.get("gui.done"),
        ) {
            self.done_target();
            return Some(UiAction::Done);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "expected {a} ~= {b}");
    }

    #[test]
    fn settings_clamping() {
        let mut s = GameSettings::new();
        s.set_fov(30.0);
        approx(s.fov, 70.0);
        s.set_fov(500.0);
        approx(s.fov, 110.0);
        s.set_render_distance(1);
        assert_eq!(s.render_distance, 2);
        s.set_render_distance(99);
        assert_eq!(s.render_distance, 32);
        s.set_mouse_sensitivity(2.0);
        approx(s.mouse_sensitivity, 1.0);
        s.set_mouse_sensitivity(-1.0);
        approx(s.mouse_sensitivity, 0.0);
        s.max_framerate = 7;
        s.clamp_mipmap();
        s.mipmap_levels = 99;
        s.clamp();
        assert_eq!(s.max_framerate, 10);
        assert_eq!(s.mipmap_levels, 4);
        // Direct field writes are clamped on draw/clamp too.
        s.fov = 1000.0;
        s.clamp();
        approx(s.fov, 110.0);
    }

    #[test]
    fn fov_file_round_trip() {
        let mut s = GameSettings::new();
        approx(s.fov_file(), 0.0);
        s.set_fov_file(0.575);
        approx(s.fov, 93.0);
        approx(s.fov_file(), 0.575);
        s.set_fov_file(5.0);
        approx(s.fov, 110.0);
    }

    #[test]
    fn framerate_ladder() {
        assert_eq!(framerate_clamped(7), 10);
        assert_eq!(framerate_clamped(10), 10);
        assert_eq!(framerate_clamped(123), 120);
        assert_eq!(framerate_clamped(999), 260);
        assert_eq!(framerate_from_frac(0.0), 10);
        assert_eq!(framerate_from_frac(1.0), 260);
        assert_eq!(framerate_from_frac(0.5), 140);
        approx(frac_from_framerate(260), 1.0);
        approx(frac_from_framerate(10), 0.0);
        for v in [10, 60, 120, 260] {
            assert_eq!(framerate_from_frac(frac_from_framerate(v)), v);
        }
    }

    #[test]
    fn slider_mapping_matches_measured_formula() {
        let rect = Rect::from_min_size(pos2(100.0, 0.0), vec2(200.0, 20.0));
        // (mx-(x+4))/(w-8): x+4 -> 0, x+w-4 -> 1, beyond clamps.
        approx(slider_frac_from_x(rect, 104.0), 0.0);
        approx(slider_frac_from_x(rect, 296.0), 1.0);
        approx(slider_frac_from_x(rect, 200.0), 0.5);
        approx(slider_frac_from_x(rect, 0.0), 0.0);
        approx(slider_frac_from_x(rect, 10000.0), 1.0);
    }

    #[test]
    fn auto_gui_scale_examples() {
        assert_eq!(auto_gui_scale(1920, 1080), 4);
        assert_eq!(auto_gui_scale(1280, 720), 3);
        assert_eq!(auto_gui_scale(427, 240), 1);
        assert_eq!(auto_gui_scale(0, 0), 1);
        assert_eq!(GuiScaleSetting::Auto.effective(1920, 1080), 4);
        assert_eq!(GuiScaleSetting::Small.effective(1920, 1080), 1);
        assert_eq!(GuiScaleSetting::Large.effective(1920, 1080), 3);
    }

    #[test]
    fn keybind_defaults_are_vanilla() {
        let k = Keybinds::default();
        assert_eq!(k.forward, KeyBind::Key(Key::W));
        assert_eq!(k.back, KeyBind::Key(Key::S));
        assert_eq!(k.left, KeyBind::Key(Key::A));
        assert_eq!(k.right, KeyBind::Key(Key::D));
        assert_eq!(k.jump, KeyBind::Key(Key::Space));
        assert_eq!(k.sneak, KeyBind::Shift);
        assert_eq!(k.sprint, KeyBind::Ctrl);
        assert_eq!(k.attack, KeyBind::Mouse(0));
        assert_eq!(k.use_item, KeyBind::Mouse(1));
        assert_eq!(k.pick_item, KeyBind::Mouse(2));
        assert_eq!(k.inventory, KeyBind::Key(Key::E));
        assert_eq!(k.drop, KeyBind::Key(Key::Q));
        assert_eq!(k.chat, KeyBind::Key(Key::T));
        assert_eq!(k.command, KeyBind::Key(Key::Slash));
        assert_eq!(k.player_list, KeyBind::Key(Key::Tab));
        assert_eq!(k.screenshot, KeyBind::Key(Key::F2));
        assert_eq!(k.toggle_perspective, KeyBind::Key(Key::F5));
        assert_eq!(k.fullscreen, KeyBind::Key(Key::F11));
        assert_eq!(k.hotbar[0], KeyBind::Key(Key::Num1));
        assert_eq!(k.hotbar[8], KeyBind::Key(Key::Num9));
    }

    #[test]
    fn keybind_get_set_reset() {
        let mut k = Keybinds::default();
        k.set(BindTarget::Jump, KeyBind::Key(Key::J));
        assert_eq!(k.get(BindTarget::Jump), KeyBind::Key(Key::J));
        assert!(!k.is_default(BindTarget::Jump));
        assert!(k.is_default(BindTarget::Forward));
        k.set(BindTarget::Hotbar(4), KeyBind::Unbound);
        assert_eq!(k.get(BindTarget::Hotbar(4)), KeyBind::Unbound);
        k.reset();
        assert!(k.is_default(BindTarget::Jump));
        assert!(k.is_default(BindTarget::Hotbar(4)));
    }

    #[test]
    fn lang_parse_and_fallback_chain() {
        let text = "# comment\n a = b=c \n\nmenu.game=Game menu\ndup=one\ndup=two\nnoequals\n";
        let parsed = parse_lang_text(text);
        assert_eq!(parsed.get("a").map(String::as_str), Some("b=c"));
        assert_eq!(parsed.get("dup").map(String::as_str), Some("two"));
        assert!(!parsed.contains_key("noequals"));

        let mut primary = HashMap::new();
        primary.insert("menu.game".to_string(), "Spielmenü".to_string());
        let mut english = HashMap::new();
        english.insert("menu.options".to_string(), "Options...".to_string());
        let lang = LangMap::with_maps("de_DE", primary, english);
        assert_eq!(lang.get("menu.game"), "Spielmenü");
        assert_eq!(lang.get("menu.options"), "Options...");
        // Built-in defaults when absent from both files.
        assert_eq!(lang.get("menu.returnToGame"), "Back to Game");
        assert_eq!(lang.get("options.ao"), "Smooth Lighting");
        // Unknown keys fall back to the key itself / caller fallback.
        assert_eq!(lang.get("no.such.key"), "no.such.key");
        assert_eq!(lang.get_or("no.such.key", "FB"), "FB");
    }

    #[test]
    fn key_display_names() {
        let lang = LangMap::new("en_US");
        assert_eq!(key_display(KeyBind::Key(Key::W), &lang), "W");
        assert_eq!(key_display(KeyBind::Key(Key::Space), &lang), "Space");
        assert_eq!(key_display(KeyBind::Key(Key::F5), &lang), "F5");
        assert_eq!(key_display(KeyBind::Key(Key::Num3), &lang), "3");
        assert_eq!(key_display(KeyBind::Shift, &lang), "LShift");
        assert_eq!(key_display(KeyBind::Ctrl, &lang), "LCtrl");
        assert_eq!(key_display(KeyBind::Mouse(0), &lang), "Button 1");
        assert_eq!(key_display(KeyBind::Mouse(2), &lang), "Button 3");
        assert_eq!(key_display(KeyBind::Unbound, &lang), "None");
    }

    #[test]
    fn capture_outcomes() {
        let press = |key: Key, repeat: bool| Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat,
            modifiers: Default::default(),
        };
        assert_eq!(
            capture_from_events(&[press(Key::J, false)]),
            CaptureOutcome::Bind(KeyBind::Key(Key::J))
        );
        assert_eq!(
            capture_from_events(&[press(Key::J, true)]),
            CaptureOutcome::None
        );
        assert_eq!(
            capture_from_events(&[press(Key::Escape, false)]),
            CaptureOutcome::Cancel
        );
        let release = Event::Key {
            key: Key::J,
            physical_key: Some(Key::J),
            pressed: false,
            repeat: false,
            modifiers: Default::default(),
        };
        assert_eq!(capture_from_events(&[release]), CaptureOutcome::None);
        assert_eq!(capture_from_events(&[]), CaptureOutcome::None);
    }

    #[test]
    fn screen_transitions_done_pops_stack() {
        let mut ui = ScreensUi::new();
        assert_eq!(ui.screen(), UiScreen::None);
        ui.open(UiScreen::Pause);
        assert_eq!(ui.screen(), UiScreen::Pause);
        ui.open(UiScreen::Options);
        ui.open(UiScreen::Video);
        assert_eq!(ui.done_target(), UiScreen::Options);
        assert_eq!(ui.done_target(), UiScreen::Pause);
        assert_eq!(ui.done_target(), UiScreen::None);
        assert!(!ui.is_open());
    }

    #[test]
    fn enum_cycles_and_raw_values() {
        assert_eq!(Difficulty::Normal.cycle(), Difficulty::Hard);
        assert_eq!(Difficulty::Hard.cycle(), Difficulty::Peaceful);
        assert_eq!(Difficulty::from_raw(9), Difficulty::Hard);
        assert_eq!(GraphicsMode::Fancy.cycle(), GraphicsMode::Fast);
        assert_eq!(SmoothLighting::Maximum.raw(), 2);
        assert_eq!(SmoothLighting::from_raw(1), SmoothLighting::Minimum);
        assert_eq!(ParticlesMode::All.cycle(), ParticlesMode::Decreased);
        assert_eq!(CloudsMode::Fancy.cycle(), CloudsMode::Off);
        assert_eq!(GuiScaleSetting::Large.cycle(), GuiScaleSetting::Auto);
        assert_eq!(ChatVisibility::Shown.cycle(), ChatVisibility::CommandsOnly);
    }

    #[test]
    fn sound_and_chat_clamps() {
        let mut s = SoundVolumes::default();
        s.set(0, 2.0);
        approx(s.master, 1.0);
        s.set(0, -1.0);
        approx(s.master, 0.0);
        s.set(99, 0.25);
        approx(s.records, 0.25);

        let mut c = ChatSettings::default();
        c.scale = 5.0;
        c.opacity = -1.0;
        c.clamp();
        approx(c.scale, 1.0);
        approx(c.opacity, 0.0);
    }

    #[test]
    fn wrap_text_breaks_lines() {
        let lines = wrap_text("one two three four five", 11);
        assert_eq!(
            lines,
            vec![
                "one two".to_string(),
                "three four".to_string(),
                "five".to_string()
            ]
        );
        assert!(wrap_text("", 10).is_empty());
        // A single over-long word stays on one line (no mid-word split).
        assert_eq!(wrap_text("supercalifragilistic", 5).len(), 1);
    }

    #[test]
    fn shadow_color_formula() {
        // (0xE0 & 0xFC) >> 2 = 56; hover yellow (255,255,160) -> (63,63,40).
        assert_eq!(shadow_color((224, 224, 224)), Color32::from_rgb(56, 56, 56));
        assert_eq!(shadow_color((255, 255, 160)), Color32::from_rgb(63, 63, 40));
    }

    #[test]
    fn pause_layout_matches_vanilla_geometry() {
        // 320x240 scaled minimum: half=160, quarter=60.
        let l = pause_layout(320.0, 240.0);
        assert_eq!(l.title_y, 40.0);
        let check = |r: Rect, x: f32, y: f32, w: f32| {
            assert_eq!((r.min.x, r.min.y, r.width(), r.height()), (x, y, w, 20.0));
        };
        check(l.back_to_game, 60.0, 68.0, 200.0); // h/4 + 8
        check(l.achievements, 60.0, 92.0, 98.0); // h/4 + 32
        check(l.stats, 162.0, 92.0, 98.0);
        check(l.options, 60.0, 140.0, 98.0); // h/4 + 80 (empty row at +56)
        check(l.share_to_lan, 162.0, 140.0, 98.0);
        check(l.save_and_quit, 60.0, 164.0, 200.0); // h/4 + 104
                                                    // The pair columns tile the full-width column exactly:
                                                    // left 98 + 4px gutter (half+2 - (half-100+98)) + right 98 = 200.
        assert_eq!(l.stats.min.x - l.achievements.min.x, 102.0);
        assert_eq!(l.stats.max.x - l.achievements.min.x, 200.0);
        // Integer halving at odd sizes (426 wide -> half 213).
        let l2 = pause_layout(426.0, 241.0);
        assert_eq!(l2.back_to_game.min.x, 113.0);
        assert_eq!(l2.back_to_game.min.y, 68.0); // 241/4 = 60 (int), +8
    }

    #[test]
    fn inventory_layout_survival_geometry() {
        let base = pos2(100.0, 50.0);
        let cells = inventory_survival_cells(base);
        assert_eq!(cells.len(), 45);
        let at = |slot: i32| cells.iter().find(|c| c.window_slot == slot).unwrap().rect;
        // Result, crafting 2x2, armor column, main grid, hotbar.
        assert_eq!((at(0).min.x, at(0).min.y), (243.0, 85.0));
        assert_eq!((at(1).min.x, at(1).min.y), (187.0, 75.0));
        assert_eq!((at(2).min.x, at(2).min.y), (205.0, 75.0));
        assert_eq!((at(3).min.x, at(3).min.y), (187.0, 93.0));
        assert_eq!((at(5).min.x, at(5).min.y), (107.0, 57.0));
        assert_eq!((at(8).min.x, at(8).min.y), (107.0, 111.0));
        assert_eq!((at(9).min.x, at(9).min.y), (107.0, 133.0));
        assert_eq!((at(35).min.x, at(35).min.y), (251.0, 169.0));
        assert_eq!((at(36).min.x, at(36).min.y), (107.0, 191.0));
        assert_eq!((at(44).min.x, at(44).min.y), (251.0, 191.0));
        assert!(cells
            .iter()
            .all(|c| c.rect.width() == 18.0 && c.rect.height() == 18.0));
        // Hit-testing: centre of hotbar slot 3 is window 39.
        let p = pos2(107.0 + 3.0 * 18.0 + 9.0, 191.0 + 9.0);
        assert_eq!(inventory_window_slot_at(&cells, p), Some(39));
        assert_eq!(inventory_window_slot_at(&cells, pos2(0.0, 0.0)), None);
        // Centred panel: 176 wide in a 640 screen -> x=232.
        let panel = centered_panel_min(
            Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 356.0)),
            INV_BG_W,
            INV_BG_H,
        );
        assert_eq!((panel.x, panel.y), (232.0, 95.0));
    }

    #[test]
    fn inventory_layout_creative_geometry() {
        let base = pos2(0.0, 0.0);
        let cells = inventory_creative_cells(base);
        assert_eq!(cells.len(), 54);
        assert_eq!(
            creative_entry_at(&cells, pos2(8.0 + 9.0, 17.0 + 9.0)),
            Some(0)
        );
        assert_eq!(
            creative_entry_at(
                &cells,
                pos2(8.0 + 8.0 * 18.0 + 9.0, 17.0 + 4.0 * 18.0 + 9.0)
            ),
            Some(44)
        );
        // Hotbar row maps to window slots, not entries.
        assert_eq!(
            inventory_window_slot_at(&cells, pos2(8.0 + 9.0, 111.0 + 9.0)),
            Some(36)
        );
        assert_eq!(
            creative_entry_at(&cells, pos2(8.0 + 9.0, 111.0 + 9.0)),
            None
        );
        // Tab strips sit directly above/below the panel.
        let top = creative_tab_rect(base, true, 0);
        let bottom = creative_tab_rect(base, false, 5);
        assert_eq!(top.max.y, 0.0);
        assert_eq!(bottom.min.y, CREATIVE_BG_H);
    }

    #[test]
    fn inventory_click_intent_seam() {
        use mc189_sim::inventory::{ClickMode, ItemStack};
        let base = pos2(100.0, 50.0);
        let cells = inventory_survival_cells(base);
        let bg = Rect::from_min_size(base, vec2(INV_BG_W, INV_BG_H));
        let center = |cells: &[InventorySlotCell], slot: i32| {
            let r = cells.iter().find(|c| c.window_slot == slot).unwrap().rect;
            pos2(r.center().x, r.center().y)
        };
        let left = |p| InventoryPointerFrame {
            pointer: Some(p),
            primary_pressed: true,
            ..Default::default()
        };
        // Left/right click pick up from the hit window slot.
        assert_eq!(
            inventory_click_intent(false, &cells, bg, 0, &[], None, &left(center(&cells, 39))),
            Some(InventoryUiEvent::Click {
                mode: ClickMode::Pickup,
                button: 0,
                window_slot: 39,
                hotbar_key: 0,
            })
        );
        let right = InventoryPointerFrame {
            pointer: Some(center(&cells, 10)),
            secondary_pressed: true,
            ..Default::default()
        };
        assert_eq!(
            inventory_click_intent(false, &cells, bg, 0, &[], None, &right),
            Some(InventoryUiEvent::Click {
                mode: ClickMode::Pickup,
                button: 1,
                window_slot: 10,
                hotbar_key: 0,
            })
        );
        // Shift primary is QuickMove; middle is Clone; result is TakeResult.
        let shift = InventoryPointerFrame {
            shift: true,
            ..left(center(&cells, 36))
        };
        assert_eq!(
            inventory_click_intent(false, &cells, bg, 0, &[], None, &shift),
            Some(InventoryUiEvent::Click {
                mode: ClickMode::QuickMove,
                button: 0,
                window_slot: 36,
                hotbar_key: 0,
            })
        );
        let middle = InventoryPointerFrame {
            pointer: Some(center(&cells, 9)),
            middle_pressed: true,
            ..Default::default()
        };
        assert_eq!(
            inventory_click_intent(false, &cells, bg, 0, &[], None, &middle),
            Some(InventoryUiEvent::Click {
                mode: ClickMode::Clone,
                button: 0,
                window_slot: 9,
                hotbar_key: 0,
            })
        );
        assert_eq!(
            inventory_click_intent(false, &cells, bg, 0, &[], None, &left(center(&cells, 0))),
            Some(InventoryUiEvent::TakeResult)
        );
        // Outside the panel drops onto -999; panel background inside
        // (not a cell) is a no-op. Hotbar key wins over a click.
        assert_eq!(
            inventory_click_intent(false, &cells, bg, 0, &[], None, &left(pos2(5.0, 5.0))),
            Some(InventoryUiEvent::Click {
                mode: ClickMode::Pickup,
                button: 0,
                window_slot: -999,
                hotbar_key: 0,
            })
        );
        let bg_only = pos2(base.x + 3.0, base.y + 3.0);
        assert_eq!(
            inventory_click_intent(false, &cells, bg, 0, &[], None, &left(bg_only)),
            None
        );
        assert_eq!(
            inventory_click_intent(
                false,
                &cells,
                bg,
                0,
                &[],
                Some(4),
                &left(center(&cells, 12))
            ),
            Some(InventoryUiEvent::Click {
                mode: ClickMode::SwapHotbar,
                button: 0,
                window_slot: 12,
                hotbar_key: 4,
            })
        );
        // Creative entry click gives the entry on the current page;
        // right click on an entry does nothing.
        let cbase = pos2(0.0, 0.0);
        let ccells = inventory_creative_cells(cbase);
        let cbg = Rect::from_min_size(cbase, vec2(CREATIVE_BG_W, CREATIVE_BG_H));
        let entries = vec![ItemStack::new(1, 64, 0), ItemStack::new(276, 1, 0)];
        let entry0 = pos2(8.0 + 9.0, 17.0 + 9.0);
        assert_eq!(
            inventory_click_intent(true, &ccells, cbg, 0, &entries, None, &left(entry0)),
            Some(InventoryUiEvent::CreativeGive(ItemStack::new(1, 64, 0)))
        );
        let centry = center(&ccells, 36);
        assert_eq!(
            inventory_click_intent(true, &ccells, cbg, 0, &entries, None, &left(centry)),
            Some(InventoryUiEvent::Click {
                mode: ClickMode::Pickup,
                button: 0,
                window_slot: 36,
                hotbar_key: 0,
            })
        );
        let c_right = InventoryPointerFrame {
            pointer: Some(entry0),
            secondary_pressed: true,
            ..Default::default()
        };
        assert_eq!(
            inventory_click_intent(true, &ccells, cbg, 0, &entries, None, &c_right),
            None
        );
    }

    #[test]
    fn dim_gradient_endpoints() {
        assert_eq!(dim_gradient_rgba(0.0), (16, 16, 16, 192)); // 0xC0101010
        assert_eq!(dim_gradient_rgba(1.0), (16, 16, 16, 208)); // 0xD0101010
        assert_eq!(dim_gradient_rgba(0.5), (16, 16, 16, 200));
        // Out-of-range clamps.
        assert_eq!(dim_gradient_rgba(-1.0), dim_gradient_rgba(0.0));
        assert_eq!(dim_gradient_rgba(2.0), dim_gradient_rgba(1.0));
    }

    #[test]
    fn dim_gradient_mesh_is_one_quad_with_vanilla_endpoints() {
        // One quad (4 vertices, 2 triangles) covering the screen
        // exactly: no overlapping bands, so every pixel is dimmed
        // once. Top edge 0xC0101010, bottom edge 0xD0101010.
        let screen = Rect::from_min_size(pos2(10.0, 20.0), vec2(320.0, 240.0));
        let mesh = dim_gradient_mesh(screen);
        assert_eq!(mesh.indices, vec![0, 1, 2, 0, 2, 3]);
        let corners = [
            pos2(10.0, 20.0),
            pos2(330.0, 20.0),
            pos2(330.0, 260.0),
            pos2(10.0, 260.0),
        ];
        assert_eq!(mesh.vertices.len(), corners.len());
        for (v, corner) in mesh.vertices.iter().zip(corners) {
            assert_eq!(v.pos, corner);
        }
        let top = Color32::from_rgba_unmultiplied(16, 16, 16, 192);
        let bottom = Color32::from_rgba_unmultiplied(16, 16, 16, 208);
        assert_eq!(mesh.vertices[0].color, top);
        assert_eq!(mesh.vertices[1].color, top);
        assert_eq!(mesh.vertices[2].color, bottom);
        assert_eq!(mesh.vertices[3].color, bottom);
    }

    #[test]
    fn dim_once_matches_orig_pause_backdrop() {
        // Original 1.8.9 pause capture (regenerated reference
        // 13-pause-menu.png): the dimmed pale fog band near the top is
        // (54, 60, 72); the undimmed fog/horizon is (178, 205, 255).
        // One vanilla dim pass at t=0.05 composites to ~(56, 62, 74).
        // Two overlapping passes (the old per-row band draw) give
        // ~(26, 27, 30) - the measured "~48 too dark" failure.
        let backdrop = [178.0f32, 205.0, 255.0];
        let orig = [54.0f32, 60.0, 72.0];
        let (r, g, b, a) = dim_gradient_rgba(0.05);
        let a = a as f32 / 255.0;
        let src = [r as f32, g as f32, b as f32];
        let once: Vec<f32> = (0..3)
            .map(|i| src[i] * a + backdrop[i] * (1.0 - a))
            .collect();
        let twice_alpha = 1.0 - (1.0 - a) * (1.0 - a);
        let twice: Vec<f32> = (0..3)
            .map(|i| src[i] * twice_alpha + backdrop[i] * (1.0 - twice_alpha))
            .collect();
        for (i, &o) in orig.iter().enumerate() {
            assert!(
                (once[i] - o).abs() <= 4.0,
                "single dim pass {once:?} should match orig {orig:?}"
            );
            assert!(
                (twice[i] - o).abs() >= 20.0,
                "double dim pass {twice:?} must be far from orig {orig:?}"
            );
        }
    }

    #[test]
    fn pause_lang_keys_default_en() {
        assert_eq!(default_en("menu.game"), Some("Game menu"));
        assert_eq!(default_en("menu.returnToGame"), Some("Back to Game"));
        assert_eq!(default_en("gui.achievements"), Some("Achievements"));
        assert_eq!(default_en("gui.stats"), Some("Statistics"));
        assert_eq!(default_en("menu.options"), Some("Options..."));
        assert_eq!(default_en("menu.shareToLan"), Some("Open to LAN"));
        assert_eq!(
            default_en("menu.returnToMenu"),
            Some("Save and Quit to Title")
        );
        let lang = LangMap::new("en_US");
        assert_eq!(lang.get("menu.shareToLan"), "Open to LAN");
    }

    /// Repo vanilla assets, soft-skipping when the tree is absent.
    fn vanilla_root() -> Option<PathBuf> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/vanilla-1.8.9");
        root.join("assets/minecraft/lang/en_US.lang")
            .is_file()
            .then_some(root)
    }

    #[test]
    fn real_en_us_pause_strings_when_present() {
        let Some(root) = vanilla_root() else { return };
        let text = std::fs::read_to_string(root.join("assets/minecraft/lang/en_US.lang")).unwrap();
        let table = parse_lang_text(&text);
        for (key, expected) in [
            ("menu.game", "Game menu"),
            ("menu.returnToGame", "Back to Game"),
            ("gui.achievements", "Achievements"),
            ("gui.stats", "Statistics"),
            ("menu.options", "Options..."),
            ("menu.shareToLan", "Open to LAN"),
            ("menu.returnToMenu", "Save and Quit to Title"),
        ] {
            assert_eq!(
                table.get(key).map(String::as_str),
                Some(expected),
                "en_US {key}"
            );
            // Built-in fallback matches the shipped lang value.
            assert_eq!(default_en(key), Some(expected), "fallback {key}");
        }
    }

    #[test]
    fn real_font_pause_label_coverage_when_present() {
        let Some(root) = vanilla_root() else { return };
        let sizes = root.join("assets/minecraft/font/glyph_sizes.bin");
        if let Ok(meta) = std::fs::metadata(&sizes) {
            assert_eq!(meta.len(), 65536);
        }
        let Ok(font) = Font::load(&root) else { return };
        // Measured ascii advances (same pins as mc189-gui).
        assert_eq!(font.glyph_advance('i'), 2.0);
        assert_eq!(font.glyph_advance('l'), 3.0);
        assert_eq!(font.glyph_advance('t'), 4.0);
        assert_eq!(font.glyph_advance('f'), 5.0);
        assert_eq!(font.glyph_advance('I'), 4.0);
        assert_eq!(font.glyph_advance(' '), 4.0);
        // Every pause label glyph has a real ink rect in the sheet.
        for label in [
            "Game menu",
            "Back to Game",
            "Achievements",
            "Statistics",
            "Options...",
            "Open to LAN",
            "Save and Quit to Title",
        ] {
            for ch in label.chars() {
                if ch == ' ' {
                    continue;
                }
                assert!(
                    font.glyph_rect(ch).is_some(),
                    "no glyph for {ch:?} in {label:?}"
                );
            }
        }
        assert!(font.string_width("Back to Game") > font.string_width("Back"));
        // Bold adds +1 per glyph (4 glyphs in "Back").
        assert_eq!(font.string_width("§lBack"), font.string_width("Back") + 4.0);
        assert_eq!(font.string_width("§cBack"), font.string_width("Back"));
    }

    #[test]
    fn bitmap_fallback_width_without_assets() {
        let bmp = BitmapText::new();
        assert!(!bmp.available());
        assert!(bmp.width("Back") > 0.0);
        // Fallback wrap still produces lines.
        let lines = bmp.wrap("one two three four five", 30.0);
        assert!(lines.len() > 1);
    }

    #[test]
    fn language_display_format() {
        let info = LanguageInfo {
            code: "en_US".to_string(),
            name: "English".to_string(),
            region: "US".to_string(),
        };
        assert_eq!(info.display(), "English (US)");
        let bare = LanguageInfo {
            code: "tlh_AA".to_string(),
            name: String::new(),
            region: String::new(),
        };
        assert_eq!(bare.display(), "tlh_AA");
    }
}
