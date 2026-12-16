//! Vanilla 1.8.9 HUD: hotbar, hearts, hunger drumsticks, XP bar/level.
//!
//! The integrator declares `mod hud;` in `main.rs`, owns a
//! [`HudIcons`], builds a [`HudState`] per frame and calls [`draw`]
//! from `play.rs` (see the wiring note at the end of this doc).
//! Wired: `PlayApp` owns `HudIcons` + the resolved assets root and
//! calls [`draw`] every frame (see `play.rs`).
//!
//! # Spriterects from pixel evidence (stdlib PNG decode, 2026-12)
//!
//! Measured on `local-assets/vanilla-1.8.9/assets/minecraft/textures/`
//! (`icons.png` and `widgets.png`, both 256x256, colour type 6):
//!
//! | sprite | rect (x, y, w, h) | opaque px | dominant colours |
//! |---|---|---|---|
//! | heart container | (16, 0, 9, 9) | 54 | `(40,40,40)` x34, black x20 |
//! | heart full | (52, 0, 9, 9) | 34 | `(255,19,19)` x26, `(187,19,19)` x7 |
//! | heart half | (61, 0, 9, 9) | 20 | `(255,19,19)` x15 (left half) |
//! | poison heart full | (70, 0, 9, 9) | 34 | `(255,161,161)` x26, `(222,161,161)` x7 |
//! | poison heart half | (79, 0, 9, 9) | 20 | `(255,161,161)` x15 (left half) |
//! | hunger container | (16, 27, 9, 9) | 41 | black x21, `(40,40,40)` x20 |
//! | hunger full | (52, 27, 9, 9) | 20 | meat `(212,42,42)`/`(184,132,88)`, bone tip white |
//! | hunger half | (61, 27, 9, 9) | 14 | `(178,24,24)` x4, `(212,42,42)` x2 |
//! | XP bar background | (0, 64, 182, 5) | 906/910 | border `(9,16,12)` x366, interior `(41,53,47)` |
//! | XP bar foreground | (0, 69, 182, 5) | 906/910 | greens `(113,154,80)`, `(129,176,91)` |
//! | hotbar frame | (0, 0, 182, 22) in `widgets.png` | 4004/4004 | black rows y0/y21 x182, slot `(39,37,5,186)` x1167 |
//! | hotbar selection | (0, 22, 24, 24) in `widgets.png` | 320 | black outer frame, white/grey border, transparent centre |
//!
//! Cross-check vs the remembered 1.8.9 layout: heart container/full/half,
//! hunger container/full/half, XP strips at y64/y69, hotbar and selection
//! in `widgets.png` all MATCH. Poison hearts are the pale-pink pair at
//! (70, 0)/(79, 0): the container row shows the poison offset directly —
//! normal container (16, 0), blink container (25, 0), poison container
//! (34, 0), poison blink (43, 0) — i.e. +18 texels for poison, and the
//! foreground pairs follow the same +18 (52→70 full, 61→79 half). The
//! orange-brown pair at (88, 9)/(97, 9) in the y=9 row (whose half mask
//! is a *right* half, and whose row duplicates the heart containers at
//! (52, 9)) belongs to the mount-health group, not the player poison
//! hearts, and is left unused. Template matching also found the unused
//! effect-tinted foreground pairs in row y=0 (olive (88, 0), tan
//! (106, 0), near-black (124, 0), grey (142, 0)), gold absorbing hearts
//! at (160, 0), the matching drumstick effect pairs in row y=27, and a
//! darker hardcore row at y=45; none are used (no state for them in
//! [`HudState`]).
//!
//! # Layout and scale
//!
//! Vanilla coordinates (182x22 hotbar centred at the bottom, hearts/
//! hunger row 39px above the bottom edge, XP bar 29px above it), scaled
//! by [`gui_scale`] and converted to egui points via pixels-per-point.
//! Vanilla "auto" picks the largest scale keeping a scaled height of
//! 240 and width of 320; [`gui_scale`] is that rule simplified to
//! `min(floor(h/240), floor(w/320))` clamped to `1..=8` (no user scale
//! setting). At 1280x720 that gives 3, at 854x480 it gives 2, at
//! 1920x1080 it gives 4 — physical proportions matching vanilla auto.
//!
//! The only HUD text (hotbar stack counts, XP level number) draws
//! with the vanilla bitmap font through
//! [`crate::screens_ui::BitmapText`] at the same `unit` scale —
//! glyphs 8 GUI px tall like every other screen — instead of egui's
//! proportional font. There is no chat-line surface in this module
//! (no chat renderer exists in the play slice yet); chat *settings*
//! live on the options screens.
//!
//! # Integrator wiring (play.rs / main.rs, not done here)
//!
//! 1. `main.rs`: add `mod hud;` next to `mod play;`.
//! 2. `PlayApp`: add `hud_icons: crate::hud::HudIcons` (init
//!    `HudIcons::new()`) and the assets root already used by
//!    `load_atlas` (`CASCADE_ASSETS` or `local-assets/vanilla-1.8.9`,
//!    thread it through or recompute the same candidate list).
//! 3. In `update`, after the GL present / crosshair block (egui paints
//!    last), before or after the `hud_box` debug boxes:
//!    `crate::hud::draw(ctx, &hud_state, &assets_root, &mut self.hud_icons);`
//! 4. Fill [`HudState`] cheaply: `health` from the player's
//!    `mc189_sim::survival::HealthState.health`, `hunger` from
//!    `FoodState.food.clamp(0, 20) as u32`, `xp_level`/`xp_progress`
//!    from `level_for_points(total_xp)`, `selected_slot` from
//!    `self.selected.min(8)`, `hotbar[i]` from the first 9 `HOTBAR`
//!    entries as `Some((id as u16, 1))` (or the real inventory stack
//!    count when one exists), `poison` from the poison potion effect.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{
    pos2, vec2, Color32, ColorImage, Context, Id, LayerId, Order, Painter, Pos2, Rect, Rounding,
    Stroke, TextureHandle, TextureOptions, Vec2,
};
use mc189_core::{BlockId, BlockState, ItemId};
use mc189_registry::VanillaRegistry;
use mc189_render::atlas::decode_png;
use mc189_render::mesher::{texture_name_for, FaceDir};

use crate::screens_ui::BitmapText;

// ---------------------------------------------------------------------------
// Sprite rects (texels in the 256x256 sheets; see module evidence table)
// ---------------------------------------------------------------------------

/// A texel rect `[x, y, w, h]` in a sprite sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpriteRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl SpriteRect {
    pub const fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    /// Normalised UV rect inside a sheet of `sheet_w` x `sheet_h` texels.
    pub fn uv(self, sheet_w: f32, sheet_h: f32) -> Rect {
        Rect::from_min_max(
            pos2(self.x as f32 / sheet_w, self.y as f32 / sheet_h),
            pos2(
                (self.x + self.w) as f32 / sheet_w,
                (self.y + self.h) as f32 / sheet_h,
            ),
        )
    }
}

/// `icons.png` heart container (dark outline heart, drawn under every slot).
pub const HEART_CONTAINER: SpriteRect = SpriteRect::new(16, 0, 9, 9);
/// `icons.png` full red heart.
pub const HEART_FULL: SpriteRect = SpriteRect::new(52, 0, 9, 9);
/// `icons.png` half red heart (left half).
pub const HEART_HALF: SpriteRect = SpriteRect::new(61, 0, 9, 9);
/// `icons.png` full poison heart (pale-pink pair, +18 from normal).
pub const HEART_POISON_FULL: SpriteRect = SpriteRect::new(70, 0, 9, 9);
/// `icons.png` half poison heart (left half, like the normal half).
pub const HEART_POISON_HALF: SpriteRect = SpriteRect::new(79, 0, 9, 9);
/// `icons.png` hunger drumstick container.
pub const HUNGER_CONTAINER: SpriteRect = SpriteRect::new(16, 27, 9, 9);
/// `icons.png` full hunger drumstick.
pub const HUNGER_FULL: SpriteRect = SpriteRect::new(52, 27, 9, 9);
/// `icons.png` half hunger drumstick.
pub const HUNGER_HALF: SpriteRect = SpriteRect::new(61, 27, 9, 9);
/// `icons.png` XP bar background strip.
pub const XP_BAR_BG: SpriteRect = SpriteRect::new(0, 64, 182, 5);
/// `icons.png` XP bar foreground strip (cropped to progress when drawn).
pub const XP_BAR_FG: SpriteRect = SpriteRect::new(0, 69, 182, 5);
/// `widgets.png` hotbar frame.
pub const HOTBAR_FRAME: SpriteRect = SpriteRect::new(0, 0, 182, 22);
/// `widgets.png` hotbar selection outline.
pub const HOTBAR_SELECTION: SpriteRect = SpriteRect::new(0, 22, 24, 24);

/// Both vanilla sheets are 256x256 texels (measured).
pub const SHEET_SIZE: f32 = 256.0;

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

/// Per-frame HUD inputs. Plain data so the integrator can fill it from
/// `mc189_sim` state without this module knowing about the sim.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudState {
    /// Player health, vanilla 0..=20 (clamped at use; NaN reads as 0).
    pub health: f32,
    /// Food level, 0..=20 (clamped at use).
    pub hunger: u32,
    /// Experience level drawn above the XP bar (0 draws no number).
    pub xp_level: u32,
    /// Progress through the current level, 0..=1 (clamped at use).
    pub xp_progress: f32,
    /// Selected hotbar slot, 0..=8 (clamped at use).
    pub selected_slot: usize,
    /// Hotbar stacks as `(item_id, count)`; `None` is an empty slot.
    pub hotbar: [Option<(u16, u32)>; 9],
    /// Poisoned: hearts use the poison sprites instead of the normal ones.
    pub poison: bool,
    /// Show the hearts + hunger rows. Vanilla hides both vitals in
    /// Creative and Spectator; the integrator sets this from the
    /// gamemode (`hunger_affects`). The hotbar/XP bar still draw.
    pub show_vitals: bool,
}

impl HudState {
    /// Full health/hunger, level 0, slot 0, empty hotbar, not poisoned.
    pub fn new() -> Self {
        Self {
            health: 20.0,
            hunger: 20,
            xp_level: 0,
            xp_progress: 0.0,
            selected_slot: 0,
            hotbar: [None; 9],
            poison: false,
            show_vitals: true,
        }
    }
}

impl Default for HudState {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Pure logic: hearts / hunger / shakes / scale
// ---------------------------------------------------------------------------

/// One heart slot. `Empty` draws only the container sprite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeartKind {
    Empty,
    Half,
    Full,
    PoisonHalf,
    PoisonFull,
}

/// Hearts left-to-right for `health` (0..=20, clamped; NaN reads as 0).
/// Each heart covers 2 HP: full at >= 2 remaining, half at > 0.
pub fn hearts_for_health(health: f32, poison: bool) -> [HeartKind; 10] {
    let health = if health.is_finite() {
        health.clamp(0.0, 20.0)
    } else {
        0.0
    };
    let mut out = [HeartKind::Empty; 10];
    for (i, slot) in out.iter_mut().enumerate() {
        let remaining = health - (i * 2) as f32;
        *slot = if remaining >= 2.0 {
            if poison {
                HeartKind::PoisonFull
            } else {
                HeartKind::Full
            }
        } else if remaining > 0.0 {
            if poison {
                HeartKind::PoisonHalf
            } else {
                HeartKind::Half
            }
        } else {
            HeartKind::Empty
        };
    }
    out
}

/// One hunger drumstick slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HungerKind {
    Empty,
    Half,
    Full,
}

/// Drumsticks left-to-right for a food level (0..=20, clamped).
/// Mirrors vanilla's right-to-left loop: the rightmost drumstick is
/// filled first, so a half drumstick at odd food levels is leftmost.
pub fn hunger_for_level(food: u32) -> [HungerKind; 10] {
    let food = food.min(20);
    let mut out = [HungerKind::Empty; 10];
    for (i, slot) in out.iter_mut().enumerate() {
        let from_right = (9 - i) as u32;
        *slot = if from_right * 2 + 1 < food {
            HungerKind::Full
        } else if from_right * 2 < food {
            HungerKind::Half
        } else {
            HungerKind::Empty
        };
    }
    out
}

/// Hearts jitter when health is at most 6 (3 hearts); NaN never shakes.
pub fn hearts_shaking(health: f32) -> bool {
    health.is_finite() && health.clamp(0.0, 20.0) <= 6.0
}

/// Drumsticks jitter when food is at most 6.
pub fn hunger_shaking(food: u32) -> bool {
    food.min(20) <= 6
}

/// Deterministic jitter in `[-unit, unit]`: a cheap stand-in for
/// vanilla's per-frame `Random` picks (vanilla draws a random 0/1px
/// offset, so the row vibrates rather than drifting). `unit` is points
/// per vanilla pixel (see [`HudLayout::unit`]).
pub fn shake_offset(time_secs: f64, index: usize, unit: f32) -> f32 {
    if !time_secs.is_finite() || !unit.is_finite() {
        return 0.0;
    }
    let tick = (time_secs * 20.0).floor() as i64;
    let step = (tick.wrapping_mul(31).wrapping_add(index as i64 * 17)).rem_euclid(3) - 1;
    step as f32 * unit
}

/// Vanilla "auto" GUI scale simplified: largest integer keeping scaled
/// height >= 240 and width >= 320, clamped to `1..=8`. Physical pixels.
pub fn gui_scale(screen_w_px: f32, screen_h_px: f32) -> f32 {
    if !screen_w_px.is_finite()
        || !screen_h_px.is_finite()
        || screen_w_px <= 0.0
        || screen_h_px <= 0.0
    {
        return 1.0;
    }
    let by_height = (screen_h_px / 240.0).floor();
    let by_width = (screen_w_px / 320.0).floor();
    by_height.min(by_width).clamp(1.0, 8.0)
}

// ---------------------------------------------------------------------------
// Layout (pure; egui points in, vanilla-proportioned rects out)
// ---------------------------------------------------------------------------

/// Screen-space HUD geometry for one frame, in egui points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudLayout {
    /// Integer GUI scale (`floor` of physical px / vanilla px).
    pub scale: f32,
    /// Points per vanilla pixel: `scale / pixels_per_point`.
    pub unit: f32,
    pub hotbar: Rect,
    pub slots: [Rect; 9],
    /// Selection outline rect for the selected slot (24x24 vanilla px).
    pub selection: Rect,
    pub hearts: [Rect; 10],
    pub hunger: [Rect; 10],
    pub xp_bar: Rect,
    /// Centre point for the XP level number (just above the XP bar).
    pub xp_level_pos: Pos2,
}

/// Compute the HUD layout inside `screen` (egui points). All vanilla
/// sizes are multiplied by `scale / pixels_per_point`, so the HUD
/// occupies the same *physical* fraction as vanilla at that GUI scale.
pub fn layout(screen: Rect, pixels_per_point: f32, selected_slot: usize) -> HudLayout {
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let phys_w = screen.width() * ppp;
    let phys_h = screen.height() * ppp;
    let scale = gui_scale(phys_w, phys_h);
    let unit = scale / ppp;
    let scaled_w = phys_w / scale;
    let scaled_h = phys_h / scale;

    let at = |vx: f32, vy: f32| Pos2::new(screen.min.x + vx * unit, screen.min.y + vy * unit);
    let rect_v = |vx: f32, vy: f32, vw: f32, vh: f32| {
        Rect::from_min_size(at(vx, vy), Vec2::new(vw * unit, vh * unit))
    };

    let hotbar_left = (scaled_w - 182.0) / 2.0;
    let hotbar_top = scaled_h - 22.0;
    let hotbar = rect_v(hotbar_left, hotbar_top, 182.0, 22.0);

    let mut slots = [Rect::from_min_size(pos2(0.0, 0.0), Vec2::ZERO); 9];
    for (i, slot) in slots.iter_mut().enumerate() {
        *slot = rect_v(
            hotbar_left + 1.0 + (i * 20) as f32,
            hotbar_top + 1.0,
            20.0,
            20.0,
        );
    }
    let sel = selected_slot.min(8);
    let selection = rect_v(
        hotbar_left - 1.0 + (sel * 20) as f32,
        hotbar_top - 1.0,
        24.0,
        24.0,
    );

    let row_top = scaled_h - 39.0;
    let mut hearts = [Rect::from_min_size(pos2(0.0, 0.0), Vec2::ZERO); 10];
    for (i, heart) in hearts.iter_mut().enumerate() {
        *heart = rect_v(hotbar_left + (i * 8) as f32, row_top, 9.0, 9.0);
    }
    let hotbar_right = hotbar_left + 182.0;
    let mut hunger = [Rect::from_min_size(pos2(0.0, 0.0), Vec2::ZERO); 10];
    for (i, drum) in hunger.iter_mut().enumerate() {
        // Visual left-to-right; rightmost drumstick's right edge aligns
        // with the hotbar's right edge (vanilla right-to-left loop).
        let x = hotbar_right - ((9 - i) * 8) as f32 - 9.0;
        *drum = rect_v(x, row_top, 9.0, 9.0);
    }

    let xp_bar = rect_v(hotbar_left, scaled_h - 29.0, 182.0, 5.0);
    let xp_level_pos = at(scaled_w / 2.0, scaled_h - 34.0);

    HudLayout {
        scale,
        unit,
        hotbar,
        slots,
        selection,
        hearts,
        hunger,
        xp_bar,
        xp_level_pos,
    }
}

// ---------------------------------------------------------------------------
// Textures (lazy, NEAREST)
// ---------------------------------------------------------------------------

/// File stem under `textures/items/` for registry items whose
/// sprite file name differs from the registry short name.
fn item_sprite_stem_override(item_id: u16) -> Option<&'static str> {
    Some(match item_id {
        325 => "bucket_empty",
        326 => "bucket_water",
        327 => "bucket_lava",
        335 => "bucket_milk",
        386 => "book_writable",
        387 => "book_written",
        403 => "book_enchanted",
        395 => "map_empty",
        358 => "map_filled",
        340 => "book_normal",
        297 => "bread",
        _ => return None,
    })
}

/// Legacy numeric item id -> texture path under `textures/`, for the
/// block ids `play.rs` puts in the hotbar plus a few common items.
/// Block icons use the side face texture (vanilla renders a small 3D
/// cube; a flat side texture is the documented 2D fallback). Unknown
/// ids return `None` and draw count-only (no icon).
pub fn item_texture_relpath(item_id: u16) -> Option<&'static str> {
    Some(match item_id {
        1 => "blocks/stone.png",
        2 => "blocks/grass_side.png",
        3 => "blocks/dirt.png",
        4 => "blocks/cobblestone.png",
        5 => "blocks/planks_oak.png",
        12 => "blocks/sand.png",
        17 => "blocks/log_oak.png",
        18 => "blocks/leaves_oak.png",
        20 => "blocks/glass.png",
        45 => "blocks/brick.png",
        260 => "items/apple.png",
        261 => "items/bow_standby.png",
        262 => "items/arrow.png",
        263 => "items/coal.png",
        276 => "items/diamond_sword.png",
        297 => "items/bread.png",
        344 => "items/egg.png",
        364 => "items/beef_cooked.png",
        _ => return None,
    })
}

/// Candidate roots under an assets root, longest (standard prepared
/// tree) first, mirroring `mc189_render::atlas` discovery.
fn sheet_candidates(assets_root: &Path, rel: &str) -> Vec<PathBuf> {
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

/// Read + decode the first candidate that works and upload it NEAREST.
fn load_texture_from(
    ctx: &Context,
    name: &str,
    assets_root: &Path,
    rel: &str,
) -> Option<TextureHandle> {
    for path in sheet_candidates(assets_root, rel) {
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

/// Lazily loaded HUD sprite sheets + per-item icon cache. Own one in
/// the app struct; every texture is attempted at most once (failures
/// are cached as `None` and fall back to coloured rects), so a missing
/// asset tree costs one filesystem probe per sheet/item, not per frame.
#[derive(Default)]
pub struct HudIcons {
    /// Vanilla bitmap font for the HUD numbers (hotbar counts, XP
    /// level); loaded once, egui text only as the missing-assets
    /// fallback inside [`BitmapText`]. Also borrowed by the play
    /// debug boxes, which draw through the same cache.
    pub bitmap: BitmapText,
    icons: Option<TextureHandle>,
    icons_tried: bool,
    widgets: Option<TextureHandle>,
    widgets_tried: bool,
    items: HashMap<u16, Option<TextureHandle>>,
    stacks: HashMap<(u16, u16), Option<TextureHandle>>,
}

impl HudIcons {
    pub fn new() -> Self {
        Self::default()
    }

    /// `icons.png` (hearts, hunger, XP), loaded on first use.
    pub fn icons_texture(&mut self, ctx: &Context, assets_root: &Path) -> Option<TextureHandle> {
        if self.icons.is_none() && !self.icons_tried {
            self.icons_tried = true;
            self.icons = load_texture_from(ctx, "mc189-hud-icons", assets_root, "gui/icons.png");
        }
        self.icons.clone()
    }

    /// `widgets.png` (hotbar frame + selection), loaded on first use.
    pub fn widgets_texture(&mut self, ctx: &Context, assets_root: &Path) -> Option<TextureHandle> {
        if self.widgets.is_none() && !self.widgets_tried {
            self.widgets_tried = true;
            self.widgets =
                load_texture_from(ctx, "mc189-hud-widgets", assets_root, "gui/widgets.png");
        }
        self.widgets.clone()
    }

    /// Block/item icon for `item_id`, loaded on first ask (and cached,
    /// including misses). `None` means: no known texture for this id.
    pub fn item_texture(
        &mut self,
        ctx: &Context,
        assets_root: &Path,
        item_id: u16,
    ) -> Option<TextureHandle> {
        if let Some(cached) = self.items.get(&item_id) {
            return cached.clone();
        }
        let loaded = item_texture_relpath(item_id).and_then(|rel| {
            load_texture_from(ctx, &format!("mc189-item-{item_id}"), assets_root, rel)
        });
        self.items.insert(item_id, loaded.clone());
        loaded
    }

    /// Flat icon for a full stack identity (`id`, subtype/damage),
    /// loaded on first ask (misses cached). Block items resolve
    /// their side-face texture through the mesher's texture-name
    /// table at the stack's meta (wool colours, planks species,
    /// logs), items resolve through the legacy table first and
    /// then the registry-name sprite stem (with the known
    /// bucket/book/map renames). `None` draws count-only.
    pub fn stack_texture(
        &mut self,
        ctx: &Context,
        assets_root: &Path,
        item_id: u16,
        damage: u16,
    ) -> Option<TextureHandle> {
        let key = (item_id, damage);
        if let Some(cached) = self.stacks.get(&key) {
            return cached.clone();
        }
        let relpaths = stack_texture_relpaths(item_id, damage);
        let mut loaded = None;
        for rel in &relpaths {
            loaded = load_texture_from(
                ctx,
                &format!("mc189-stack-{item_id}-{damage}"),
                assets_root,
                rel,
            );
            if loaded.is_some() {
                break;
            }
        }
        self.stacks.insert(key, loaded.clone());
        loaded
    }
}

/// Candidate texture relpaths for a stack icon, most specific
/// first (see [`HudIcons::stack_texture`]).
pub fn stack_texture_relpaths(item_id: u16, damage: u16) -> Vec<String> {
    let mut out = Vec::new();
    if item_id == 0 {
        return out;
    }
    if let Ok(block_id) = u8::try_from(item_id) {
        let name = texture_name_for(
            BlockState::new(BlockId(block_id), (damage & 0xF) as u8),
            FaceDir::East,
        );
        if name != "missingno" {
            out.push(format!("{name}.png"));
        }
        return out;
    }
    if let Some(rel) = item_texture_relpath(item_id) {
        out.push(rel.to_string());
    }
    if let Some(stem) = item_sprite_stem_override(item_id) {
        out.push(format!("items/{stem}.png"));
    }
    if let Some(def) = VanillaRegistry::item(ItemId::new(item_id)) {
        out.push(format!("items/{}.png", def.name));
    }
    out
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

fn sheet_uv(tex: &TextureHandle, sprite: SpriteRect) -> Rect {
    let size = tex.size_vec2();
    let (w, h) = if size.x > 0.0 && size.y > 0.0 {
        (size.x, size.y)
    } else {
        (SHEET_SIZE, SHEET_SIZE)
    };
    sprite.uv(w, h)
}

/// Draw `sprite` into `dest`, or a flat `fallback` rect without a texture.
fn draw_sprite(
    painter: &Painter,
    tex: Option<&TextureHandle>,
    sprite: SpriteRect,
    dest: Rect,
    fallback: Color32,
) {
    match tex {
        Some(tex) => {
            painter.image(tex.id(), dest, sheet_uv(tex, sprite), Color32::WHITE);
        }
        None => {
            painter.rect_filled(dest, Rounding::ZERO, fallback);
        }
    }
}

/// Shadowed HUD number via the vanilla bitmap font (the shadow is
/// the `(c & 0xFCFCFC) >> 2` pass at (+1,+1) vanilla px, exactly as
/// in vanilla `drawStringWithShadow`).
#[allow(clippy::too_many_arguments)]
fn shadowed_number(
    icons: &mut HudIcons,
    ctx: &Context,
    painter: &Painter,
    pos: Pos2,
    right_aligned: bool,
    text: &str,
    rgb: (u8, u8, u8),
    unit: f32,
) {
    if right_aligned {
        icons
            .bitmap
            .draw_right_bottom(ctx, painter, pos, unit, text, rgb, true);
    } else {
        icons
            .bitmap
            .draw_centered_at(ctx, painter, pos, unit, text, rgb, true);
    }
}

/// Draw the full HUD for one frame. Cheap when assets are missing:
/// every sprite falls back to a coloured rect of the same size/place.
pub fn draw(ctx: &Context, state: &HudState, assets_root: &Path, icons: &mut HudIcons) {
    let screen = ctx.screen_rect();
    let ppp = ctx.pixels_per_point();
    let time = ctx.input(|i| i.time);
    let lay = layout(screen, ppp, state.selected_slot);
    let unit = lay.unit;
    let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("mc189-hud")));

    let icons_tex = icons.icons_texture(ctx, assets_root);
    let widgets_tex = icons.widgets_texture(ctx, assets_root);
    icons.bitmap.ensure(ctx, assets_root, "mc189-hud-font");

    // --- Hotbar frame ------------------------------------------------------
    draw_sprite(
        &painter,
        widgets_tex.as_ref(),
        HOTBAR_FRAME,
        lay.hotbar,
        Color32::from_black_alpha(170),
    );
    if widgets_tex.is_none() {
        painter.rect_stroke(lay.hotbar, Rounding::ZERO, Stroke::new(unit, Color32::GRAY));
    }

    // --- Item icons + counts ----------------------------------------------
    for (slot_rect, stack) in lay.slots.iter().zip(state.hotbar.iter()) {
        let Some((item_id, count)) = stack.filter(|&(id, c)| id != 0 && c > 0) else {
            continue;
        };
        let item_rect = Rect::from_min_size(
            slot_rect.min + vec2(2.0 * unit, 2.0 * unit),
            vec2(16.0 * unit, 16.0 * unit),
        );
        // No known texture: count-only fallback (no icon drawn).
        if let Some(tex) = icons.item_texture(ctx, assets_root, item_id) {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(tex.id(), item_rect, uv, Color32::WHITE);
        }
        if count > 1 {
            let pos = Pos2::new(item_rect.max.x - unit, item_rect.max.y - unit);
            shadowed_number(
                icons,
                ctx,
                &painter,
                pos,
                true,
                &count.to_string(),
                (255, 255, 255),
                unit,
            );
        }
    }

    // --- Selection outline --------------------------------------------------
    draw_sprite(
        &painter,
        widgets_tex.as_ref(),
        HOTBAR_SELECTION,
        lay.selection,
        Color32::TRANSPARENT,
    );
    if widgets_tex.is_none() {
        painter.rect_stroke(
            lay.selection,
            Rounding::ZERO,
            Stroke::new(unit, Color32::WHITE),
        );
    }

    // --- Hearts (left, above hotbar) ---------------------------------------
    // Creative/Spectator hide both vitals rows (see `show_vitals`).
    if state.show_vitals {
        let heart_kinds = hearts_for_health(state.health, state.poison);
        let shake = hearts_shaking(state.health);
        for (i, (rect, kind)) in lay.hearts.iter().zip(heart_kinds.iter()).enumerate() {
            let rect = if shake {
                rect.translate(vec2(shake_offset(time, i, unit), 0.0))
            } else {
                *rect
            };
            draw_sprite(
                &painter,
                icons_tex.as_ref(),
                HEART_CONTAINER,
                rect,
                Color32::from_rgb(40, 40, 40),
            );
            let (sprite, fallback) = match kind {
                HeartKind::Full => (HEART_FULL, Color32::from_rgb(255, 19, 19)),
                HeartKind::Half => (HEART_HALF, Color32::from_rgb(255, 19, 19)),
                HeartKind::PoisonFull => (HEART_POISON_FULL, Color32::from_rgb(255, 161, 161)),
                HeartKind::PoisonHalf => (HEART_POISON_HALF, Color32::from_rgb(255, 161, 161)),
                HeartKind::Empty => continue,
            };
            // Half sprites are already half-filled 9x9 cells (left half
            // painted, right half transparent over the container), so draw
            // at full slot size exactly like vanilla.
            draw_sprite(&painter, icons_tex.as_ref(), sprite, rect, fallback);
        }

        // --- Hunger (right-aligned above hotbar) -------------------------------
        let hunger_kinds = hunger_for_level(state.hunger);
        let shake = hunger_shaking(state.hunger);
        for (i, (rect, kind)) in lay.hunger.iter().zip(hunger_kinds.iter()).enumerate() {
            let rect = if shake {
                rect.translate(vec2(shake_offset(time, i + 100, unit), 0.0))
            } else {
                *rect
            };
            draw_sprite(
                &painter,
                icons_tex.as_ref(),
                HUNGER_CONTAINER,
                rect,
                Color32::from_rgb(40, 40, 40),
            );
            let (sprite, fallback) = match kind {
                HungerKind::Full => (HUNGER_FULL, Color32::from_rgb(184, 132, 88)),
                HungerKind::Half => (HUNGER_HALF, Color32::from_rgb(184, 132, 88)),
                HungerKind::Empty => continue,
            };
            draw_sprite(&painter, icons_tex.as_ref(), sprite, rect, fallback);
        }
    } // show_vitals

    // --- XP bar + level ------------------------------------------------------
    draw_sprite(
        &painter,
        icons_tex.as_ref(),
        XP_BAR_BG,
        lay.xp_bar,
        Color32::from_rgb(9, 16, 12),
    );
    let progress = if state.xp_progress.is_finite() {
        state.xp_progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if progress > 0.0 {
        let fill = Rect::from_min_size(
            lay.xp_bar.min,
            Vec2::new(lay.xp_bar.width() * progress, lay.xp_bar.height()),
        );
        match icons_tex.as_ref() {
            Some(tex) => {
                // Crop the foreground strip's UV to the filled fraction.
                let size = tex.size_vec2();
                let (sw, sh) = if size.x > 0.0 && size.y > 0.0 {
                    (size.x, size.y)
                } else {
                    (SHEET_SIZE, SHEET_SIZE)
                };
                let uv = Rect::from_min_max(
                    pos2(XP_BAR_FG.x as f32 / sw, XP_BAR_FG.y as f32 / sh),
                    pos2(
                        (XP_BAR_FG.x as f32 + XP_BAR_FG.w as f32 * progress) / sw,
                        (XP_BAR_FG.y + XP_BAR_FG.h) as f32 / sh,
                    ),
                );
                painter.image(tex.id(), fill, uv, Color32::WHITE);
            }
            None => {
                painter.rect_filled(fill, Rounding::ZERO, Color32::from_rgb(128, 255, 32));
            }
        }
    }
    if state.xp_level > 0 {
        shadowed_number(
            icons,
            ctx,
            &painter,
            lay.xp_level_pos,
            false,
            &state.xp_level.to_string(),
            (0x80, 0xFF, 0x20),
            unit,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap as StdHashMap;

    // Helper alias so the dominant-colour helper below reads plainly.
    type Counter<K> = StdHashMap<K, usize>;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn hud_icons_bitmap_starts_unloaded_with_fallback_width() {
        let icons = HudIcons::new();
        assert!(!icons.bitmap.available());
        // Fallback sizing stays positive so count/XP boxes keep a
        // sane size when no prepared asset tree is present.
        assert!(icons.bitmap.width("64") > 0.0);
        assert!(icons.bitmap.width("12") > icons.bitmap.width("1"));
    }

    #[test]
    fn show_vitals_defaults_on_and_can_hide() {
        // Default preserves the pre-gamemode behaviour (vitals shown);
        // Creative/Spectator integrators set it false to hide both rows.
        assert!(HudState::new().show_vitals);
        assert!(HudState::default().show_vitals);
        let hidden = HudState {
            show_vitals: false,
            ..HudState::new()
        };
        assert!(!hidden.show_vitals);
        assert_eq!(hidden.health, 20.0);
    }

    #[test]
    fn hearts_table() {
        use HeartKind::{Empty, Full, Half};
        assert_eq!(hearts_for_health(20.0, false), [Full; 10]);
        assert_eq!(
            hearts_for_health(19.0, false),
            [Full, Full, Full, Full, Full, Full, Full, Full, Full, Half]
        );
        assert_eq!(
            hearts_for_health(10.0, false),
            [Full, Full, Full, Full, Full, Empty, Empty, Empty, Empty, Empty]
        );
        assert_eq!(hearts_for_health(1.0, false)[0], Half);
        assert!(hearts_for_health(1.0, false)[1..]
            .iter()
            .all(|k| *k == Empty));
        assert_eq!(hearts_for_health(0.0, false), [Empty; 10]);
        assert_eq!(hearts_for_health(0.5, false)[0], Half);
        // 7 HP = 3 full + 1 half.
        assert_eq!(
            hearts_for_health(7.0, false),
            [Full, Full, Full, Half, Empty, Empty, Empty, Empty, Empty, Empty]
        );
        // Clamps.
        assert_eq!(hearts_for_health(25.0, false), [Full; 10]);
        assert_eq!(hearts_for_health(-3.0, false), [Empty; 10]);
        assert_eq!(hearts_for_health(f32::NAN, false), [Empty; 10]);
    }

    #[test]
    fn hearts_poison_variant() {
        use HeartKind::{Empty, PoisonFull, PoisonHalf};
        assert_eq!(hearts_for_health(20.0, true), [PoisonFull; 10]);
        let kinds = hearts_for_health(19.0, true);
        assert_eq!(kinds[8], PoisonFull);
        assert_eq!(kinds[9], PoisonHalf);
        let kinds = hearts_for_health(10.0, true);
        assert!(kinds[..5].iter().all(|k| *k == PoisonFull));
        assert!(kinds[5..].iter().all(|k| *k == Empty));
        // Poison never changes the counts, only the sprites.
        for health in [0.0, 1.0, 9.0, 13.0, 20.0] {
            let plain = hearts_for_health(health, false);
            let poisoned = hearts_for_health(health, true);
            for (p, q) in plain.iter().zip(poisoned.iter()) {
                let rank = |k: &HeartKind| match k {
                    HeartKind::Empty => 0,
                    HeartKind::Half | HeartKind::PoisonHalf => 1,
                    HeartKind::Full | HeartKind::PoisonFull => 2,
                };
                assert_eq!(rank(p), rank(q), "health {health}");
            }
        }
    }

    #[test]
    fn hunger_table() {
        use HungerKind::{Empty, Full, Half};
        assert_eq!(hunger_for_level(20), [Full; 10]);
        // Odd food: half drumstick is leftmost (right-to-left fill).
        assert_eq!(
            hunger_for_level(19),
            [Half, Full, Full, Full, Full, Full, Full, Full, Full, Full]
        );
        assert_eq!(
            hunger_for_level(10),
            [Empty, Empty, Empty, Empty, Empty, Full, Full, Full, Full, Full]
        );
        assert_eq!(hunger_for_level(1)[9], Half);
        assert!(hunger_for_level(1)[..9].iter().all(|k| *k == Empty));
        assert_eq!(hunger_for_level(0), [Empty; 10]);
        assert_eq!(hunger_for_level(25), [Full; 10]);
    }

    #[test]
    fn shake_predicates_and_bounds() {
        assert!(hearts_shaking(6.0));
        assert!(hearts_shaking(0.0));
        assert!(!hearts_shaking(6.5));
        assert!(!hearts_shaking(20.0));
        assert!(!hearts_shaking(f32::NAN));
        assert!(hunger_shaking(6));
        assert!(hunger_shaking(0));
        assert!(!hunger_shaking(7));
        for time in [0.0, 0.37, 1.9, 123.456] {
            for i in 0..10 {
                let off = shake_offset(time, i, 3.0);
                assert!(off.abs() <= 3.0, "offset {off} out of bounds");
            }
        }
        assert_eq!(shake_offset(f64::NAN, 0, 3.0), 0.0);
    }

    #[test]
    fn gui_scale_table() {
        assert_eq!(gui_scale(1280.0, 720.0), 3.0);
        assert_eq!(gui_scale(854.0, 480.0), 2.0);
        assert_eq!(gui_scale(1920.0, 1080.0), 4.0);
        assert_eq!(gui_scale(320.0, 240.0), 1.0);
        assert_eq!(gui_scale(0.0, 0.0), 1.0);
        assert_eq!(gui_scale(800.0, 600.0), 2.0);
    }

    #[test]
    fn layout_1280x720() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0));
        let lay = layout(screen, 1.0, 0);
        assert_eq!(lay.scale, 3.0);
        assert!(close(lay.unit, 3.0));
        assert!(close(lay.hotbar.width(), 182.0 * 3.0));
        assert!(close(lay.hotbar.height(), 22.0 * 3.0));
        assert!(close(lay.hotbar.center().x, 640.0));
        assert!(close(lay.hotbar.max.y, 720.0));
        // Hearts start at the hotbar's left edge, 8px pitch, 9px wide.
        assert!(close(lay.hearts[0].min.x, lay.hotbar.min.x));
        assert!(close(lay.hearts[1].min.x - lay.hearts[0].min.x, 24.0));
        assert!(close(lay.hearts[0].width(), 27.0));
        assert!(close(lay.hearts[0].min.y, (240.0 - 39.0) * 3.0));
        // Hunger right edge aligns with the hotbar's right edge.
        assert!(close(lay.hunger[9].max.x, lay.hotbar.max.x));
        assert!(lay.hunger[0].min.x > lay.hearts[9].max.x);
        // XP bar spans the hotbar width, 29px above the bottom.
        assert!(close(lay.xp_bar.min.x, lay.hotbar.min.x));
        assert!(close(lay.xp_bar.width(), lay.hotbar.width()));
        assert!(close(lay.xp_bar.height(), 15.0));
        assert!(close(lay.xp_bar.min.y, (240.0 - 29.0) * 3.0));
        // Selection for slot 0 sits 1 vanilla px outside the frame corner.
        assert!(close(lay.selection.min.x, lay.hotbar.min.x - 3.0));
        assert!(close(lay.selection.width(), 72.0));
        // Slots are 20px pitch starting 1px inside the frame.
        assert!(close(lay.slots[0].min.x, lay.hotbar.min.x + 3.0));
        assert!(close(lay.slots[8].max.x, lay.hotbar.max.x - 3.0));
    }

    #[test]
    fn layout_854x480() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(854.0, 480.0));
        let lay = layout(screen, 1.0, 8);
        assert_eq!(lay.scale, 2.0);
        assert!(close(lay.hotbar.width(), 364.0));
        assert!(close(lay.hotbar.max.y, 480.0));
        assert!(close(lay.hotbar.center().x, 427.0));
        assert!(close(lay.hearts[0].min.x, lay.hotbar.min.x));
        assert!(close(lay.hunger[9].max.x, lay.hotbar.max.x));
        // Slot 8 selection is inside the hotbar's right end.
        assert!(lay.selection.max.x <= lay.hotbar.max.x + 2.0);
        assert!(lay.selection.min.x > lay.hotbar.center().x);
    }

    #[test]
    fn layout_pixels_per_point_halves_points() {
        // Same physical window at 2x ppp: points halve, physical size same.
        let points = Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 360.0));
        let lay = layout(points, 2.0, 0);
        assert_eq!(lay.scale, 3.0);
        assert!(close(lay.unit, 1.5));
        assert!(close(lay.hotbar.width() * 2.0, 546.0));
        assert!(close(lay.hotbar.max.y, 360.0));
    }

    #[test]
    fn sprite_uvs_inside_sheet() {
        for sprite in [
            HEART_CONTAINER,
            HEART_FULL,
            HEART_HALF,
            HEART_POISON_FULL,
            HEART_POISON_HALF,
            HUNGER_CONTAINER,
            HUNGER_FULL,
            HUNGER_HALF,
            XP_BAR_BG,
            XP_BAR_FG,
            HOTBAR_FRAME,
            HOTBAR_SELECTION,
        ] {
            let uv = sprite.uv(SHEET_SIZE, SHEET_SIZE);
            assert!(uv.min.x >= 0.0 && uv.min.y >= 0.0, "{sprite:?}");
            assert!(uv.max.x <= 1.0 && uv.max.y <= 1.0, "{sprite:?}");
            assert!(uv.width() > 0.0 && uv.height() > 0.0, "{sprite:?}");
        }
    }

    #[test]
    fn item_relpath_table() {
        assert_eq!(item_texture_relpath(1), Some("blocks/stone.png"));
        assert_eq!(item_texture_relpath(2), Some("blocks/grass_side.png"));
        assert_eq!(item_texture_relpath(45), Some("blocks/brick.png"));
        assert_eq!(item_texture_relpath(260), Some("items/apple.png"));
        assert_eq!(item_texture_relpath(297), Some("items/bread.png"));
        assert_eq!(item_texture_relpath(364), Some("items/beef_cooked.png"));
        assert_eq!(item_texture_relpath(0), None);
        assert_eq!(item_texture_relpath(9999), None);
    }

    #[test]
    fn stack_relpaths_blocks_items_and_misses() {
        // Blocks resolve through the mesher table at the stack meta.
        assert_eq!(stack_texture_relpaths(1, 0), vec!["blocks/stone.png"]);
        assert_eq!(stack_texture_relpaths(2, 0), vec!["blocks/grass_side.png"]);
        assert_eq!(
            stack_texture_relpaths(35, 14),
            vec!["blocks/wool_colored_red.png"]
        );
        assert_eq!(
            stack_texture_relpaths(5, 1),
            vec!["blocks/planks_spruce.png"]
        );
        // Barrier (166) has no block texture in the atlas table.
        assert!(stack_texture_relpaths(166, 0).is_empty());
        assert!(stack_texture_relpaths(0, 0).is_empty());
        // Items: legacy table first, rename overrides, registry stem.
        assert_eq!(stack_texture_relpaths(260, 0)[0], "items/apple.png");
        assert!(stack_texture_relpaths(276, 0).contains(&"items/diamond_sword.png".to_string()));
        assert!(stack_texture_relpaths(325, 0).contains(&"items/bucket_empty.png".to_string()));
        assert!(stack_texture_relpaths(335, 0).contains(&"items/bucket_milk.png".to_string()));
        assert!(stack_texture_relpaths(280, 0).contains(&"items/stick.png".to_string()));
        assert!(stack_texture_relpaths(9999, 0).is_empty());
    }

    /// Repo vanilla assets, if prepared; tests using it skip gracefully.
    fn vanilla_root() -> Option<PathBuf> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/vanilla-1.8.9");
        let probe = root.join("assets/minecraft/textures/gui/icons.png");
        probe.is_file().then_some(root)
    }

    fn px(pixels: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * w + x) * 4) as usize;
        [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
    }

    fn colour_counts(pixels: &[u8], w: u32, sprite: SpriteRect) -> Counter<[u8; 4]> {
        let mut counts = Counter::new();
        for y in sprite.y..sprite.y + sprite.h {
            for x in sprite.x..sprite.x + sprite.w {
                let c = px(pixels, w, x, y);
                if c[3] > 0 {
                    *counts.entry(c).or_insert(0) += 1;
                }
            }
        }
        counts
    }

    /// Pixel-evidence test: asserts the dominant colours measured from
    /// the real sheets (soft-skips when the asset tree is absent).
    #[test]
    fn derived_sprites_match_real_assets_when_present() {
        let Some(root) = vanilla_root() else { return };
        let gui = root.join("assets/minecraft/textures/gui");

        let icons_png = decode_png(&std::fs::read(gui.join("icons.png")).unwrap()).unwrap();
        assert_eq!((icons_png.width, icons_png.height), (256, 256));
        let w = icons_png.width;
        let pxs = &icons_png.pixels;

        let heart_full = colour_counts(pxs, w, HEART_FULL);
        assert_eq!(heart_full.get(&[255, 19, 19, 255]), Some(&26));
        let heart_half = colour_counts(pxs, w, HEART_HALF);
        assert_eq!(heart_half.get(&[255, 19, 19, 255]), Some(&15));
        let container = colour_counts(pxs, w, HEART_CONTAINER);
        assert_eq!(container.get(&[40, 40, 40, 255]), Some(&34));
        let poison = colour_counts(pxs, w, HEART_POISON_FULL);
        assert_eq!(poison.get(&[255, 161, 161, 255]), Some(&26));
        let poison_half = colour_counts(pxs, w, HEART_POISON_HALF);
        assert_eq!(poison_half.get(&[255, 161, 161, 255]), Some(&15));
        let hunger_full = colour_counts(pxs, w, HUNGER_FULL);
        assert!(hunger_full.get(&[212, 42, 42, 255]).copied().unwrap_or(0) >= 1);
        let hunger_container = colour_counts(pxs, w, HUNGER_CONTAINER);
        assert_eq!(hunger_container.get(&[40, 40, 40, 255]), Some(&20));

        let xp_bg = colour_counts(pxs, w, XP_BAR_BG);
        assert_eq!(xp_bg.get(&[9, 16, 12, 255]), Some(&366));
        let xp_fg = colour_counts(pxs, w, XP_BAR_FG);
        assert!(xp_fg.get(&[113, 154, 80, 255]).copied().unwrap_or(0) >= 1);
        assert!(xp_fg.get(&[22, 45, 26, 255]).copied().unwrap_or(0) >= 50);

        let widgets_png = decode_png(&std::fs::read(gui.join("widgets.png")).unwrap()).unwrap();
        assert_eq!((widgets_png.width, widgets_png.height), (256, 256));
        let ww = widgets_png.width;
        let wpx = &widgets_png.pixels;
        // Hotbar frame corners/edges are solid black; centre is a slot.
        assert_eq!(px(wpx, ww, 0, 0), [0, 0, 0, 255]);
        assert_eq!(px(wpx, ww, 181, 21), [0, 0, 0, 255]);
        assert_eq!(px(wpx, ww, 90, 21), [0, 0, 0, 255]);
        // Selection outline: black outer corner, transparent centre.
        assert_eq!(px(wpx, ww, 0, 22), [0, 0, 0, 255]);
        assert_eq!(px(wpx, ww, 12, 34)[3], 0);
        let frame = colour_counts(wpx, ww, HOTBAR_FRAME);
        assert!(frame.get(&[39, 37, 5, 186]).copied().unwrap_or(0) >= 1000);
    }
}
