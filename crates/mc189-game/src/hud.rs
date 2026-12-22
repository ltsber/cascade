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
//! | poison heart full | (88, 0, 9, 9) | 34 | `(148,120,24)` x16, `(139,135,18)` x10 |
//! | poison heart half | (97, 0, 9, 9) | 20 | `(148,120,24)` x9, `(139,135,18)` x6 |
//! | blink overlay full/half | (70, 0, 9, 9)/(79, 0, 9, 9) | 34/20 | `(255,161,161)` x26/x15 |
//! | armor empty/half/full | (16, 9, 9, 9)/(25, 9, 9, 9)/(34, 9, 9, 9) | 61/63/63 | grey/silver outline |
//! | air bubble full/pop | (16, 18, 9, 9)/(25, 18, 9, 9) | 39/23 | blue `(0,148,255)`, black rim |
//! | hunger container | (16, 27, 9, 9) | 41 | black x21, `(40,40,40)` x20 |
//! | hunger full | (52, 27, 9, 9) | 20 | meat `(212,42,42)`/`(184,132,88)`, bone tip white |
//! | hunger half | (61, 27, 9, 9) | 14 | `(178,24,24)` x4, `(212,42,42)` x2 |
//! | XP bar background | (0, 64, 182, 5) | 906/910 | border `(9,16,12)` x366, interior `(41,53,47)` |
//! | XP bar foreground | (0, 69, 182, 5) | 906/910 | greens `(113,154,80)`, `(129,176,91)` |
//! | hotbar frame | (0, 0, 182, 22) in `widgets.png` | 4004/4004 | black rows y0/y21 x182, slot `(39,37,5,186)` x1167 |
//! | hotbar selection | (0, 22, 24, 24) in `widgets.png` | 320 | black outer frame, white/grey border, transparent centre |
//!
//! Cross-check vs the 1.8.9 sources (`GuiIngame.renderPlayerStats`):
//! heart container/full/half, hunger container/full/half, XP strips at
//! y64/y69, hotbar and selection in `widgets.png` all MATCH. The heart
//! container is always (16, 0) — or (25, 0) while the post-damage blink
//! flag is set, no poison offset there; the foreground is (52, 0)/
//! (61, 0) normally, (88, 0)/(97, 0) under poison and (124, 0)/
//! (133, 0) under wither. The blink overlay of the previous health uses
//! (70, 0)/(79, 0), (106, 0)/(115, 0) and (142, 0)/(151, 0) resp.; gold
//! absorbing hearts are at (144, 0)/(153, 0) full/half and (160, 0)
//! when odd. Armor icons are (16, 9)/(25, 9)/(34, 9) (empty/half/full),
//! air bubbles (16, 18) full and (25, 18) popping, and the mount-health
//! pair is (88, 9)/(97, 9). The matching drumstick effect pairs sit in
//! row y=27 and a darker hardcore row at y=45; the wither/absorption/
//! mount/effect sprites are not drawn yet (no state for them in
//! [`HudState`]).
//!
//! # Layout and scale
//!
//! Vanilla coordinates (182x22 hotbar centred at the bottom, hearts/
//! hunger row 39px above the bottom edge, XP bar 29px above it), scaled
//! by [`gui_scale_for_setting`] and converted to egui points via
//! pixels-per-point. Vanilla "auto" picks the largest scale keeping a
//! scaled size of at least 320x240 under ceiling division; both
//! [`gui_scale`] (auto) and [`gui_scale_for_setting`] delegate to
//! `mc189_gui::screens::gui_scale` (the single shared rule, also
//! used by `screens_ui::auto_gui_scale`). At 1280x712 auto gives 2
//! (ceil(712/3) = 238 < 240), at 1280x720 it gives 3, at 854x480 it
//! gives 2, at 1920x1080 it gives 4. Literal settings (1/2/3) pass
//! through, matching `GuiScaleSetting::effective` in `screens_ui`.
//!
//! The only HUD text (hotbar stack counts, XP level number) draws
//! with the vanilla bitmap font through
//! [`crate::screens_ui::BitmapText`] at the same `unit` scale —
//! glyphs 8 GUI px tall like every other screen — instead of egui's
//! proportional font. Stack counts are the inventory counts: any
//! count above 1 draws (a Creative give stack carries its real
//! max-stack count, so full stacks read `64` like the original
//! `/give` reference shot), count 1 never does. Block stacks draw
//! as shaded iso cubes (top + two sides) when the mesher face table
//! has a texture for every visible face (see [`iso_icon_eligible`]);
//! other items and texture-less blocks fall back to flat icons.
//! Chat lines/input draw through [`draw_chat`] (local echo only; no
//! network yet) with the existing chat settings from `screens_ui`.
//!
//! # Wiring (play.rs)
//!
//! `PlayApp` owns a [`HudIcons`], a [`HudVisibility`] (F1 = hide all,
//! F3 = debug box, default off) and a [`ChatState`]; each frame it
//! builds a [`HudState`] from the sim (health, food, the inventory's
//! first 9 slots with their real counts and damage, the gamemode
//! gates `show_vitals`/`show_xp` = `hunger_affects()`, and the GUI
//! scale setting) and calls [`draw_with_visibility`] + [`draw_chat`]
//! after the GL present.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui::epaint::Vertex;
use eframe::egui::{
    pos2, vec2, Color32, ColorImage, Context, Id, LayerId, Mesh, Order, PaintCallback, Painter,
    Pos2, Rect, Rounding, Shape, Stroke, TextureHandle, TextureOptions, Vec2,
};
use eframe::glow::{self, HasContext};
use mc189_core::{BlockId, BlockState, ItemId};
use mc189_registry::VanillaRegistry;
use mc189_render::atlas::decode_png;
use mc189_render::mesher::{texture_name_for, FaceDir};

use crate::screens_ui::{BitmapText, ChatSettings, ChatVisibility};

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
/// `icons.png` heart container while the post-damage blink flag is set.
pub const HEART_CONTAINER_BLINK: SpriteRect = SpriteRect::new(25, 0, 9, 9);
/// `icons.png` full red heart.
pub const HEART_FULL: SpriteRect = SpriteRect::new(52, 0, 9, 9);
/// `icons.png` half red heart (left half).
pub const HEART_HALF: SpriteRect = SpriteRect::new(61, 0, 9, 9);
/// `icons.png` full poison heart (sickly olive pair).
pub const HEART_POISON_FULL: SpriteRect = SpriteRect::new(88, 0, 9, 9);
/// `icons.png` half poison heart.
pub const HEART_POISON_HALF: SpriteRect = SpriteRect::new(97, 0, 9, 9);
/// `icons.png` blink overlay of the previous health: normal full/half.
pub const HEART_BLINK_FULL: SpriteRect = SpriteRect::new(70, 0, 9, 9);
pub const HEART_BLINK_HALF: SpriteRect = SpriteRect::new(79, 0, 9, 9);
/// `icons.png` blink overlay of the previous health: poison full/half.
pub const HEART_BLINK_POISON_FULL: SpriteRect = SpriteRect::new(106, 0, 9, 9);
pub const HEART_BLINK_POISON_HALF: SpriteRect = SpriteRect::new(115, 0, 9, 9);
/// `icons.png` armor icons: empty, half, full.
pub const ARMOR_EMPTY: SpriteRect = SpriteRect::new(16, 9, 9, 9);
pub const ARMOR_HALF: SpriteRect = SpriteRect::new(25, 9, 9, 9);
pub const ARMOR_FULL: SpriteRect = SpriteRect::new(34, 9, 9, 9);
/// `icons.png` air bubbles: full and popping.
pub const AIR_BUBBLE: SpriteRect = SpriteRect::new(16, 18, 9, 9);
pub const AIR_BUBBLE_POP: SpriteRect = SpriteRect::new(25, 18, 9, 9);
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
    /// Subtype/damage per hotbar slot (parallel to `hotbar`): selects
    /// block-icon face textures (wool colour, planks species, ...).
    pub hotbar_damage: [u16; 9],
    /// Draw the invert-blend crosshair at the exact screen centre
    /// (integrator sets this from mouse capture and the F1/F3 state).
    pub show_crosshair: bool,
    /// Poisoned: hearts use the poison sprites instead of the normal ones.
    pub poison: bool,
    /// Show the hearts + hunger rows. Vanilla hides both vitals in
    /// Creative and Spectator; the integrator sets this from the
    /// gamemode (`hunger_affects`).
    pub show_vitals: bool,
    /// Show the XP strip (background, foreground and level number).
    /// Vanilla hides the whole strip in Creative and Spectator
    /// (survival-only element alongside hearts/hunger); the
    /// integrator sets this from the gamemode.
    pub show_xp: bool,
    /// GUI scale setting, raw 0..=3 (0 = Auto), as in
    /// `screens_ui::GuiScaleSetting::raw`. Resolved through the one
    /// shared rule by [`gui_scale_for_setting`] so the HUD matches
    /// the egui zoom the screens use.
    pub gui_scale_setting: u8,
    /// Saturation (vanilla `FoodStats.getSaturationLevel()`). With no
    /// saturation left the drumstick row jitters on vanilla's
    /// food-dependent period (see [`hunger_shaking`]).
    pub saturation: f32,
    /// Post-damage heart blink flag (vanilla `healthUpdateCounter`
    /// phase): uses the white-outline container and overlays
    /// `last_health`. The integrator alternates it every 3 ticks while
    /// `hurt_resistant_time > 0`.
    pub heart_blink: bool,
    /// Health before the last change, drawn under the current hearts
    /// while `heart_blink` is set (vanilla `lastPlayerHealth`).
    pub last_health: f32,
    /// Equipped armor pieces in feet..head order (item ids; only the
    /// item type counts, durability is ignored). Drives the armor row.
    pub armor: [Option<u16>; 4],
    /// Remaining air ticks and the max (vanilla 300).
    pub air: u32,
    pub max_air: u32,
    /// Whether the player's head is in water: air bubbles draw
    /// right-aligned on the armor row only while underwater.
    pub underwater: bool,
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
            hotbar_damage: [0; 9],
            show_crosshair: false,
            poison: false,
            show_vitals: true,
            show_xp: true,
            gui_scale_setting: 0,
            saturation: 5.0,
            heart_blink: false,
            last_health: 20.0,
            armor: [None; 4],
            air: 300,
            max_air: 300,
            underwater: false,
        }
    }

    /// Whether the XP strip (including the level number) draws.
    pub fn xp_visible(&self) -> bool {
        self.show_xp
    }
}

/// F1/F3 visibility toggles (pure). F1 hides the whole HUD; F3
/// toggles the debug overlay (hidden by default).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HudVisibility {
    /// F1: hide every HUD surface (hotbar, vitals, XP, crosshair,
    /// chat lines, debug box).
    pub hide_all: bool,
    /// F3: show the debug overlay.
    pub show_debug: bool,
}

impl HudVisibility {
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply one frame's F1/F3 key presses (edges only).
    pub fn apply_keys(&mut self, f1_pressed: bool, f3_pressed: bool) {
        if f1_pressed {
            self.hide_all = !self.hide_all;
        }
        if f3_pressed {
            self.show_debug = !self.show_debug;
        }
    }

    /// HUD surfaces draw unless F1 hid them.
    pub fn hud_visible(&self) -> bool {
        !self.hide_all
    }

    /// Debug box draws only under F3 and never under F1.
    pub fn debug_visible(&self) -> bool {
        self.show_debug && !self.hide_all
    }
}

/// Whether a hotbar stack count is drawn: any count above 1, in
/// every gamemode (finite/given stacks show their number; a
/// count-1 stack never does).
pub fn stack_count_visible(count: u32) -> bool {
    count > 1
}

/// Ticks the held-item name stays up after the selected stack changes
/// (vanilla `GuiIngame.remainingHighlightTicks = 40` at 20 Hz = 2 s).
pub const HELD_NAME_TICKS: u32 = 40;

/// Ticks over which the held-item name fades out (vanilla alpha
/// `(int)(ticks * 256.0F / 10.0F)` clamped to 255, so the fade covers
/// the last 10 ticks = 0.5 s).
pub const HELD_NAME_FADE_TICKS: u32 = 10;

/// Vanilla held-item name alpha byte from the remaining ticks:
/// `min(255, ticks * 256 / 10)`.
pub fn held_name_alpha(remaining_ticks: u32) -> u8 {
    (remaining_ticks.saturating_mul(256) / HELD_NAME_FADE_TICKS).min(255) as u8
}

/// Cross-frame held-item name state (vanilla
/// `GuiIngame.highlightingItemStack` and `remainingHighlightTicks`),
/// driven by egui time instead of 20 Hz ticks: the overlay restarts
/// when the held stack identity changes and lives [`HELD_NAME_TICKS`]
/// ticks after that.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeldItemHighlight {
    /// Last observed stack identity `(item id, damage)`; `None` = empty hand.
    stack: Option<(u16, u16)>,
    /// egui seconds when `stack` last changed.
    started: f64,
}

impl HeldItemHighlight {
    /// Observe the held stack identity at time `now` (egui seconds).
    /// A change restarts the overlay; the same identity keeps the
    /// running countdown (vanilla compares item + damage, not the slot,
    /// so two identical stacks do not retrigger it).
    pub fn observe(&mut self, held: Option<(u16, u16)>, now: f64) {
        if held != self.stack {
            self.stack = held;
            self.started = now;
        }
    }

    /// Remaining ticks of the overlay at `now`, 0..=[`HELD_NAME_TICKS`].
    pub fn remaining_ticks(&self, now: f64) -> u32 {
        if self.stack.is_none() || !now.is_finite() {
            return 0;
        }
        let elapsed = (now - self.started).max(0.0);
        let secs = f64::from(HELD_NAME_TICKS) / 20.0 - elapsed;
        if secs <= 0.0 {
            0
        } else {
            (secs * 20.0).round() as u32
        }
    }

    /// Alpha byte of the overlay at `now` (see [`held_name_alpha`]).
    pub fn alpha(&self, now: f64) -> u8 {
        held_name_alpha(self.remaining_ticks(now))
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

/// Hearts jitter when `ceil(health) <= 4` (vanilla `i <= 4`, i.e. at
/// most 2 hearts); NaN never shakes.
pub fn hearts_shaking(health: f32) -> bool {
    health.is_finite() && health.clamp(0.0, 20.0).ceil() <= 4.0
}

/// Vanilla hunger jitter: only with no saturation left and when the
/// 20 Hz tick hits the food-dependent period
/// (`updateCounter % (food * 3 + 1) == 0`).
pub fn hunger_shaking(food: u32, saturation: f32, time_secs: f64) -> bool {
    if saturation.is_nan() || saturation > 0.0 || !time_secs.is_finite() {
        return false;
    }
    let period = i64::from(food.min(20) * 3 + 1);
    hud_tick(time_secs) % period == 0
}

/// 20 Hz tick counter from egui seconds (0 for non-finite input).
fn hud_tick(time_secs: f64) -> i64 {
    if time_secs.is_finite() {
        (time_secs * 20.0).floor() as i64
    } else {
        0
    }
}

/// Deterministic jitter in `[-unit, unit]`: a cheap stand-in for
/// vanilla's per-frame `Random` picks (the hunger row draws
/// `nextInt(3) - 1`, so the row vibrates rather than drifting). `unit`
/// is points per vanilla pixel (see [`HudLayout::unit`]).
pub fn shake_offset(time_secs: f64, index: usize, unit: f32) -> f32 {
    if !time_secs.is_finite() || !unit.is_finite() {
        return 0.0;
    }
    let tick = hud_tick(time_secs);
    let step = (tick.wrapping_mul(31).wrapping_add(index as i64 * 17)).rem_euclid(3) - 1;
    step as f32 * unit
}

/// Heart jitter in `[0, unit]`: vanilla uses `rand.nextInt(2)` (0 or 1,
/// never negative) for the heart row, unlike hunger's
/// `nextInt(3) - 1` in [`shake_offset`].
pub fn heart_shake_offset(time_secs: f64, index: usize, unit: f32) -> f32 {
    if !time_secs.is_finite() || !unit.is_finite() {
        return 0.0;
    }
    let tick = hud_tick(time_secs);
    let step = (tick.wrapping_mul(31).wrapping_add(index as i64 * 17)).rem_euclid(2);
    step as f32 * unit
}

/// Vanilla armor points for one wearable item
/// (`ItemArmor.damageReduceAmount`): across the four pieces leather
/// totals 7, chain 12, gold 11, iron 15 and diamond 20.
pub fn armor_points_for_item(item_id: u16) -> u32 {
    match item_id {
        // leather helmet/chest/legs/boots
        298 => 1,
        299 => 3,
        300 => 2,
        301 => 1,
        // chain
        302 => 2,
        303 => 5,
        304 => 4,
        305 => 1,
        // iron
        306 => 2,
        307 => 6,
        308 => 5,
        309 => 2,
        // diamond
        310 => 3,
        311 => 8,
        312 => 6,
        313 => 3,
        // gold
        314 => 2,
        315 => 5,
        316 => 3,
        317 => 1,
        _ => 0,
    }
}

/// Total armor points for equipped pieces in feet..head order
/// (vanilla `EntityPlayer.getTotalArmorValue`, max 20).
pub fn armor_points(pieces: [Option<u16>; 4]) -> u32 {
    pieces
        .iter()
        .flatten()
        .map(|&id| armor_points_for_item(id))
        .sum()
}

/// Air bubbles `(full, popping)` for the remaining air ticks, vanilla
/// `renderAir`: 10 full bubbles at max air; as air runs out the
/// rightmost bubble pops first. `max_air == 0` yields none.
pub fn air_bubbles(air: u32, max_air: u32) -> (u32, u32) {
    if max_air == 0 {
        return (0, 0);
    }
    let air = air.min(max_air) as f64;
    let max = f64::from(max_air);
    let full = (((air - 2.0) * 10.0 / max).ceil() as i64).clamp(0, 10) as u32;
    let total = ((air * 10.0 / max).ceil() as i64).clamp(0, 10) as u32;
    (full, total.saturating_sub(full))
}

/// Blink-overlay foreground sprite for the previous health of one heart
/// slot: vanilla draws `lastPlayerHealth` under the current hearts
/// while the container flashes (pale-pink pair for the normal case).
pub fn blink_overlay_sprite(kind: HeartKind) -> Option<SpriteRect> {
    match kind {
        HeartKind::Full => Some(HEART_BLINK_FULL),
        HeartKind::Half => Some(HEART_BLINK_HALF),
        HeartKind::PoisonFull => Some(HEART_BLINK_POISON_FULL),
        HeartKind::PoisonHalf => Some(HEART_BLINK_POISON_HALF),
        HeartKind::Empty => None,
    }
}

/// Vanilla "auto" GUI scale: the single shared ceiling-division rule
/// (`mc189_gui::screens::gui_scale`, setting 0 = Auto), also used by
/// `screens_ui::auto_gui_scale` — largest integer whose scaled size
/// stays at least 320x240. Physical pixels in, scale factor out.
/// Invalid/non-positive sizes read as scale 1.
#[allow(dead_code)] // Auto entry point; live code uses gui_scale_for_setting
pub fn gui_scale(screen_w_px: f32, screen_h_px: f32) -> f32 {
    if !screen_w_px.is_finite()
        || !screen_h_px.is_finite()
        || screen_w_px <= 0.0
        || screen_h_px <= 0.0
    {
        return 1.0;
    }
    mc189_gui::screens::gui_scale(
        screen_w_px.round() as u32,
        screen_h_px.round() as u32,
        0,
        false,
    ) as f32
}

/// Effective GUI scale for a raw setting (0 = Auto, 1/2/3 literal;
/// values above 3 clamp to Large, mirroring
/// `GuiScaleSetting::from_raw`). The one shared rule behind
/// [`gui_scale`] and `screens_ui::GuiScaleSetting::effective`.
/// Invalid/non-positive sizes read as scale 1 (auto) resp. the
/// literal setting.
pub fn gui_scale_for_setting(screen_w_px: f32, screen_h_px: f32, setting: u8) -> f32 {
    let setting = setting.min(3);
    if !screen_w_px.is_finite()
        || !screen_h_px.is_finite()
        || screen_w_px <= 0.0
        || screen_h_px <= 0.0
    {
        return if setting == 0 {
            1.0
        } else {
            f32::from(setting)
        };
    }
    mc189_gui::screens::gui_scale(
        screen_w_px.round() as u32,
        screen_h_px.round() as u32,
        setting,
        false,
    ) as f32
}

/// Block state for an item id + damage, when the id is a registered
/// block (ids above the block table are items, never blocks; id 0
/// is air, never a block item).
pub fn block_state_for(item_id: u16, damage: u16) -> Option<BlockState> {
    if item_id == 0 {
        return None;
    }
    let block_id = u8::try_from(item_id).ok()?;
    VanillaRegistry::block(BlockId::new(block_id))?;
    Some(BlockState::new(
        BlockId::new(block_id),
        (damage & 0xF) as u8,
    ))
}

/// Whether `item_id` + `damage` can draw as a shaded iso cube:
/// the id is a registered block and the mesher's face table names
/// a real texture (not `missingno`) for the top and both visible
/// sides. Blocks failing this (e.g. barrier, ender chest) and all
/// non-block items use the flat stack icon instead.
pub fn iso_icon_eligible(item_id: u16, damage: u16) -> bool {
    let Some(state) = block_state_for(item_id, damage) else {
        return false;
    };
    [FaceDir::Up, FaceDir::West, FaceDir::South]
        .iter()
        .all(|&dir| texture_name_for(state, dir) != "missingno")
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
    /// Armor icons left-aligned on the row 10 GUI px above the hearts
    /// (vanilla `height - 49` for one health row).
    pub armor: [Rect; 10],
    /// Air bubbles right-aligned on the armor row, index 0 rightmost
    /// (vanilla `renderAir`).
    pub air: [Rect; 10],
    pub xp_bar: Rect,
    /// Centre point for the XP level number (just above the XP bar).
    pub xp_level_pos: Pos2,
    /// Top-centre anchor for the held-item name (vanilla
    /// `scaledHeight - 59`; the draw adds 14 GUI px when the vitals
    /// rows are hidden).
    pub held_name_pos: Pos2,
}

/// Compute the HUD layout inside `screen` (egui points) at Auto GUI
/// scale. All vanilla sizes are multiplied by
/// `scale / pixels_per_point`, so the HUD occupies the same
/// *physical* fraction as vanilla at that GUI scale.
#[allow(dead_code)] // Auto entry point; live code uses layout_with_setting
pub fn layout(screen: Rect, pixels_per_point: f32, selected_slot: usize) -> HudLayout {
    layout_with_setting(screen, pixels_per_point, selected_slot, 0)
}

/// [`layout`] with an explicit raw GUI scale setting (0 = Auto,
/// 1/2/3 literal), resolved by [`gui_scale_for_setting`] against
/// the physical framebuffer size (`screen` points times
/// `pixels_per_point`, which in egui includes the zoom factor, so
/// the physical size is zoom-invariant).
pub fn layout_with_setting(
    screen: Rect,
    pixels_per_point: f32,
    selected_slot: usize,
    gui_scale_setting: u8,
) -> HudLayout {
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let phys_w = screen.width() * ppp;
    let phys_h = screen.height() * ppp;
    let scale = gui_scale_for_setting(phys_w, phys_h, gui_scale_setting);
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
    let held_name_pos = at(scaled_w / 2.0, scaled_h - 59.0);

    // Armor and air share the row 10 GUI px above the hearts (one
    // health row; vanilla `k1 - (rows-1)*pitch - 10`).
    let armor_top = scaled_h - 49.0;
    let mut armor = [Rect::from_min_size(pos2(0.0, 0.0), Vec2::ZERO); 10];
    for (i, slot) in armor.iter_mut().enumerate() {
        *slot = rect_v(hotbar_left + (i * 8) as f32, armor_top, 9.0, 9.0);
    }
    let mut air = [Rect::from_min_size(pos2(0.0, 0.0), Vec2::ZERO); 10];
    for (i, bubble) in air.iter_mut().enumerate() {
        *bubble = rect_v(hotbar_right - (i * 8) as f32 - 9.0, armor_top, 9.0, 9.0);
    }

    HudLayout {
        scale,
        unit,
        hotbar,
        slots,
        selection,
        hearts,
        hunger,
        armor,
        air,
        xp_bar,
        xp_level_pos,
        held_name_pos,
    }
}

// ---------------------------------------------------------------------------
// Crosshair geometry (pure) + iso block-icon geometry (pure)
// ---------------------------------------------------------------------------

/// Crosshair span in GUI pixels (9 GUI = 18 physical px at scale 2,
/// as measured on the original 1280x712 capture).
pub const CROSSHAIR_SPAN_GUI: f32 = 9.0;
/// Crosshair arm thickness in GUI pixels (1 GUI = 2 physical px at
/// scale 2).
pub const CROSSHAIR_ARM_GUI: f32 = 1.0;

/// Crosshair arms in GUI units relative to the centre: horizontal
/// then vertical. Vanilla arms meet at the centre (no gap).
pub fn crosshair_arms_gui() -> [Rect; 2] {
    let half = CROSSHAIR_SPAN_GUI / 2.0;
    let arm_half = CROSSHAIR_ARM_GUI / 2.0;
    [
        Rect::from_min_size(
            pos2(-half, -arm_half),
            vec2(CROSSHAIR_SPAN_GUI, CROSSHAIR_ARM_GUI),
        ),
        Rect::from_min_size(
            pos2(-arm_half, -half),
            vec2(CROSSHAIR_ARM_GUI, CROSSHAIR_SPAN_GUI),
        ),
    ]
}

/// Crosshair arms in points around `center` (`unit` points per GUI
/// pixel, from [`HudLayout::unit`]). The centre is exact: arms are
/// symmetric about `center`, so a half-pixel centre stays half.
pub fn crosshair_arms(center: Pos2, unit: f32) -> [Rect; 2] {
    let mut out = crosshair_arms_gui();
    for rect in &mut out {
        *rect = Rect::from_min_size(
            pos2(center.x + rect.min.x * unit, center.y + rect.min.y * unit),
            vec2(rect.width() * unit, rect.height() * unit),
        );
    }
    out
}

/// One iso-cube face: four screen corners (in order), its mesher
/// face direction and that direction's vanilla shade multiplier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IsoFace {
    pub corners: [Pos2; 4],
    pub dir: FaceDir,
    pub shade: f32,
}

/// Iso cube faces inside `rect` (the 16x16 GUI item rect): top
/// rhombus (Up, fully lit), left face (West) and right face (South)
/// with the mesher's directional shades (1.0 / 0.6 / 0.8).
pub fn iso_cube_faces(rect: Rect) -> [IsoFace; 3] {
    let at = |fx: f32, fy: f32| {
        pos2(
            rect.min.x + fx * rect.width(),
            rect.min.y + fy * rect.height(),
        )
    };
    [
        IsoFace {
            corners: [at(0.5, 0.0), at(1.0, 0.25), at(0.5, 0.5), at(0.0, 0.25)],
            dir: FaceDir::Up,
            shade: FaceDir::Up.shade(),
        },
        IsoFace {
            corners: [at(0.0, 0.25), at(0.5, 0.5), at(0.5, 1.0), at(0.0, 1.0)],
            dir: FaceDir::West,
            shade: FaceDir::West.shade(),
        },
        IsoFace {
            corners: [at(0.5, 0.5), at(1.0, 0.25), at(1.0, 1.0), at(0.5, 1.0)],
            dir: FaceDir::South,
            shade: FaceDir::South.shade(),
        },
    ]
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

/// Legacy numeric item id -> texture path under `textures/`, for a
/// few common items. Block stacks draw as iso cubes first (see
/// [`iso_icon_eligible`]); this table is the flat fallback for the
/// ids listed here, with [`stack_texture_relpaths`] resolving the
/// rest. Unknown ids return `None` and draw count-only (no icon).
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
    #[allow(dead_code)]
    items: HashMap<u16, Option<TextureHandle>>,
    stacks: HashMap<(u16, u16), Option<TextureHandle>>,
    block_faces: HashMap<(u16, u16, FaceDir), Option<TextureHandle>>,
    /// Held-item name overlay state (vanilla `GuiIngame` highlight):
    /// cross-frame, so it lives with the other persistent HUD state.
    held_name: HeldItemHighlight,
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
    #[allow(dead_code)]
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

    /// One iso-cube face texture for a block stack, via the mesher's
    /// per-face texture-name table. `None` (cached) when the block
    /// has no texture for that face — the caller then falls back to
    /// the flat side-face icon.
    pub fn block_face_texture(
        &mut self,
        ctx: &Context,
        assets_root: &Path,
        item_id: u16,
        damage: u16,
        dir: FaceDir,
    ) -> Option<TextureHandle> {
        let key = (item_id, damage, dir);
        if let Some(cached) = self.block_faces.get(&key) {
            return cached.clone();
        }
        let loaded = block_state_for(item_id, damage).and_then(|state| {
            let name = texture_name_for(state, dir);
            if name == "missingno" {
                None
            } else {
                load_texture_from(
                    ctx,
                    &format!("mc189-blockface-{item_id}-{damage}-{dir:?}"),
                    assets_root,
                    &format!("{name}.png"),
                )
            }
        });
        self.block_faces.insert(key, loaded.clone());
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
        // Flat fallback (iso-ineligible blocks, or a missing face
        // file): every distinct face texture, side first. Blocks
        // whose whole face row is `missingno` (barrier, ender
        // chest) stay count-only.
        let state = BlockState::new(BlockId(block_id), (damage & 0xF) as u8);
        for dir in [
            FaceDir::East,
            FaceDir::Up,
            FaceDir::West,
            FaceDir::South,
            FaceDir::Down,
        ] {
            let name = texture_name_for(state, dir);
            if name != "missingno" {
                let rel = format!("{name}.png");
                if !out.contains(&rel) {
                    out.push(rel);
                }
            }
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

/// Draw a block stack as a shaded iso cube (top + two sides, mesher
/// face textures) into `rect`. Returns `false` without drawing when
/// the id is not a block or any face texture is missing, so the
/// caller can fall back to the flat side-face icon.
fn draw_block_icon_iso(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    item_id: u16,
    damage: u16,
    assets_root: &Path,
    icons: &mut HudIcons,
) -> bool {
    if !iso_icon_eligible(item_id, damage) {
        return false;
    }
    let faces = iso_cube_faces(rect);
    let mut textures = [None, None, None];
    for (slot, face) in textures.iter_mut().zip(faces.iter()) {
        *slot = icons.block_face_texture(ctx, assets_root, item_id, damage, face.dir);
        if slot.is_none() {
            return false;
        }
    }
    let uvs = [
        pos2(0.0, 0.0),
        pos2(1.0, 0.0),
        pos2(1.0, 1.0),
        pos2(0.0, 1.0),
    ];
    for (face, tex) in faces.iter().zip(textures.iter()) {
        let Some(tex) = tex else { return false };
        let shade = (face.shade.clamp(0.0, 1.0) * 255.0).round() as u8;
        let tint = Color32::from_rgb(shade, shade, shade);
        let mesh = Mesh {
            indices: vec![0, 1, 2, 0, 2, 3],
            vertices: face
                .corners
                .iter()
                .zip(uvs.iter())
                .map(|(&pos, &uv)| Vertex {
                    pos,
                    uv,
                    color: tint,
                })
                .collect(),
            texture_id: tex.id(),
        };
        painter.add(Shape::Mesh(mesh));
    }
    true
}

/// Draw the crosshair with invert blending. egui/epaint/egui_glow
/// 0.29.1 export no `BlendMode` type and shapes carry no blend mode
/// (checked in the registry sources), so this registers a glow
/// `PaintCallback` that draws the two arm quads with vanilla's exact
/// factors `tryBlendFuncSeparate(ONE_MINUS_DST_COLOR, ONE_MINUS_SRC_COLOR,
/// ONE, ZERO)` and a white source — i.e. `1 - dst` on the opaque arms,
/// the invert result measured on the original capture;
/// `egui_glow` restores its own state after every callback.
/// Fallback: if the tiny shader program ever fails to compile or
/// link, the failure is logged once and no crosshair is drawn —
/// a plain white egui crosshair would be invisible over bright
/// blocks, which is the failure the invert blend exists to avoid.
pub fn draw_crosshair(ctx: &Context, center: Pos2, unit: f32) {
    let arms = crosshair_arms(center, unit);
    let bounds = Rect::from_min_max(arms[0].min.min(arms[1].min), arms[0].max.max(arms[1].max));
    let callback = eframe::egui_glow::CallbackFn::new(move |info, painter| {
        draw_crosshair_gl(&info, painter, &arms);
    });
    let callback: Arc<dyn std::any::Any + Send + Sync> = Arc::new(callback);
    let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("mc189-crosshair")));
    painter.add(Shape::Callback(PaintCallback {
        rect: bounds,
        callback,
    }));
}

struct CrosshairGl {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    attrib: u32,
}

static CROSSHAIR_GL: OnceLock<Mutex<(bool, Option<Arc<CrosshairGl>>)>> = OnceLock::new();

fn crosshair_gl(gl: &glow::Context) -> Option<Arc<CrosshairGl>> {
    let cell = CROSSHAIR_GL.get_or_init(|| Mutex::new((false, None)));
    let Ok(mut guard) = cell.lock() else {
        return None;
    };
    if !guard.0 {
        guard.0 = true;
        guard.1 = create_crosshair_gl(gl);
    }
    guard.1.clone()
}

fn create_crosshair_gl(gl: &glow::Context) -> Option<Arc<CrosshairGl>> {
    // Safety: `gl` is egui_glow's live context during its paint pass.
    unsafe {
        let compile = |kind: u32, src: &str| -> Option<glow::Shader> {
            let shader = gl.create_shader(kind).ok()?;
            gl.shader_source(shader, src);
            gl.compile_shader(shader);
            if gl.get_shader_compile_status(shader) {
                Some(shader)
            } else {
                eprintln!(
                    "cascade-crosshair: shader compile failed: {}",
                    gl.get_shader_info_log(shader)
                );
                gl.delete_shader(shader);
                None
            }
        };
        let vs = compile(
            glow::VERTEX_SHADER,
            "attribute vec2 a_pos;\nvoid main() { gl_Position = vec4(a_pos, 0.0, 1.0); }\n",
        )?;
        let fs = compile(
            glow::FRAGMENT_SHADER,
            // No `precision` statement: the egui_glow context is
            // desktop GL, where the ES precision statement is a
            // syntax error (live-verified: compile failed, logged
            // once, no crosshair drawn).
            "void main() { gl_FragColor = vec4(1.0, 1.0, 1.0, 1.0); }\n",
        )?;
        let program = gl.create_program().ok()?;
        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);
        gl.link_program(program);
        let linked = gl.get_program_link_status(program);
        gl.detach_shader(program, vs);
        gl.detach_shader(program, fs);
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        if !linked {
            eprintln!(
                "cascade-crosshair: program link failed: {}",
                gl.get_program_info_log(program)
            );
            gl.delete_program(program);
            return None;
        }
        let attrib = gl.get_attrib_location(program, "a_pos")?;
        let vao = gl.create_vertex_array().ok()?;
        gl.bind_vertex_array(Some(vao));
        let vbo = gl.create_buffer().ok()?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.vertex_attrib_pointer_f32(attrib, 2, glow::FLOAT, false, 8, 0);
        gl.enable_vertex_attrib_array(attrib);
        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        Some(Arc::new(CrosshairGl {
            program,
            vao,
            vbo,
            attrib,
        }))
    }
}

fn draw_crosshair_gl(
    info: &eframe::egui::PaintCallbackInfo,
    painter: &eframe::egui_glow::Painter,
    arms: &[Rect; 2],
) {
    let gl = painter.gl();
    let Some(cg) = crosshair_gl(gl) else {
        return;
    };
    let (sw, sh) = (
        info.screen_size_px[0].max(1) as f32,
        info.screen_size_px[1].max(1) as f32,
    );
    let ppp = info.pixels_per_point;
    let ndc = |p: Pos2| [2.0 * (p.x * ppp) / sw - 1.0, 1.0 - 2.0 * (p.y * ppp) / sh];
    let mut verts: Vec<f32> = Vec::with_capacity(24);
    for arm in arms {
        let (x0, y0) = (arm.min.x, arm.min.y);
        let (x1, y1) = (arm.max.x, arm.max.y);
        for p in [
            pos2(x0, y0),
            pos2(x1, y0),
            pos2(x1, y1),
            pos2(x0, y0),
            pos2(x1, y1),
            pos2(x0, y1),
        ] {
            verts.extend_from_slice(&ndc(p));
        }
    }
    let bytes: Vec<u8> = verts.iter().flat_map(|v| v.to_le_bytes()).collect();
    // Safety: live egui_glow context mid-paint; state is restored by
    // egui_glow's `prepare_painting` after this callback returns.
    unsafe {
        gl.enable(glow::BLEND);
        gl.blend_equation_separate(glow::FUNC_ADD, glow::FUNC_ADD);
        gl.blend_func_separate(
            glow::ONE_MINUS_DST_COLOR,
            glow::ONE_MINUS_SRC_COLOR,
            glow::ONE,
            glow::ZERO,
        );
        // egui_glow sets the viewport to this callback's rect before
        // invoking us; our vertices are full-screen NDC, so restore
        // the full viewport first (`prepare_painting` resets state
        // again after the callback returns).
        gl.viewport(0, 0, sw as i32, sh as i32);
        gl.use_program(Some(cg.program));
        gl.bind_vertex_array(Some(cg.vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(cg.vbo));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes, glow::STREAM_DRAW);
        gl.enable_vertex_attrib_array(cg.attrib);
        gl.draw_arrays(glow::TRIANGLES, 0, 12);
        gl.disable_vertex_attrib_array(cg.attrib);
    }
}

/// Draw the full HUD for one frame. Cheap when assets are missing:
/// every sprite falls back to a coloured rect of the same size/place.
#[allow(dead_code)]
pub fn draw(ctx: &Context, state: &HudState, assets_root: &Path, icons: &mut HudIcons) {
    draw_with_visibility(ctx, state, HudVisibility::new(), assets_root, icons);
}

/// [`draw`] with F1/F3 visibility applied: F1 hides every surface
/// (this HUD and the crosshair) and the debug box never shows
/// under F1.
pub fn draw_with_visibility(
    ctx: &Context,
    state: &HudState,
    visibility: HudVisibility,
    assets_root: &Path,
    icons: &mut HudIcons,
) {
    if !visibility.hud_visible() {
        return;
    }
    let screen = ctx.screen_rect();
    let ppp = ctx.pixels_per_point();
    let time = ctx.input(|i| i.time);
    let lay = layout_with_setting(screen, ppp, state.selected_slot, state.gui_scale_setting);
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
    for (slot_index, (slot_rect, stack)) in lay.slots.iter().zip(state.hotbar.iter()).enumerate() {
        let Some((item_id, count)) = stack.filter(|&(id, c)| id != 0 && c > 0) else {
            continue;
        };
        let item_rect = Rect::from_min_size(
            slot_rect.min + vec2(2.0 * unit, 2.0 * unit),
            vec2(16.0 * unit, 16.0 * unit),
        );
        let damage = state.hotbar_damage[slot_index];
        // Block stacks render as shaded iso cubes; anything else (or
        // a block with a missing face texture) falls back to the flat
        // meta-aware stack icon. No texture at all: count-only.
        if !draw_block_icon_iso(
            ctx,
            &painter,
            item_rect,
            item_id,
            damage,
            assets_root,
            icons,
        ) {
            if let Some(tex) = icons.stack_texture(ctx, assets_root, item_id, damage) {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(tex.id(), item_rect, uv, Color32::WHITE);
            }
        }
        if stack_count_visible(count) {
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
        // Vanilla overlays the previous health while the container
        // flashes after a damage change.
        let blink_kinds = if state.heart_blink {
            Some(hearts_for_health(state.last_health, state.poison))
        } else {
            None
        };
        let shake = hearts_shaking(state.health);
        for (i, (rect, kind)) in lay.hearts.iter().zip(heart_kinds.iter()).enumerate() {
            let rect = if shake {
                rect.translate(vec2(heart_shake_offset(time, i, unit), 0.0))
            } else {
                *rect
            };
            draw_sprite(
                &painter,
                icons_tex.as_ref(),
                if state.heart_blink {
                    HEART_CONTAINER_BLINK
                } else {
                    HEART_CONTAINER
                },
                rect,
                Color32::from_rgb(40, 40, 40),
            );
            if let Some(blink) = blink_kinds {
                if let Some(sprite) = blink_overlay_sprite(blink[i]) {
                    draw_sprite(
                        &painter,
                        icons_tex.as_ref(),
                        sprite,
                        rect,
                        Color32::from_rgb(255, 161, 161),
                    );
                }
            }
            let (sprite, fallback) = match kind {
                HeartKind::Full => (HEART_FULL, Color32::from_rgb(255, 19, 19)),
                HeartKind::Half => (HEART_HALF, Color32::from_rgb(255, 19, 19)),
                HeartKind::PoisonFull => (HEART_POISON_FULL, Color32::from_rgb(148, 120, 24)),
                HeartKind::PoisonHalf => (HEART_POISON_HALF, Color32::from_rgb(148, 120, 24)),
                HeartKind::Empty => continue,
            };
            // Half sprites are already half-filled 9x9 cells (left half
            // painted, right half transparent over the container), so draw
            // at full slot size exactly like vanilla.
            draw_sprite(&painter, icons_tex.as_ref(), sprite, rect, fallback);
        }

        // --- Hunger (right-aligned above hotbar) -------------------------------
        let hunger_kinds = hunger_for_level(state.hunger);
        let shake = hunger_shaking(state.hunger, state.saturation, time);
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

        // --- Armor (left) + air bubbles (right), row above hearts ---------
        let points = armor_points(state.armor);
        if points > 0 {
            for (i, rect) in lay.armor.iter().enumerate() {
                let (sprite, fallback) = if i as u32 * 2 + 1 < points {
                    (ARMOR_FULL, Color32::from_rgb(184, 185, 196))
                } else if i as u32 * 2 + 1 == points {
                    (ARMOR_HALF, Color32::from_rgb(184, 185, 196))
                } else {
                    (ARMOR_EMPTY, Color32::from_rgb(61, 61, 61))
                };
                draw_sprite(&painter, icons_tex.as_ref(), sprite, *rect, fallback);
            }
        }
        if state.underwater {
            let (full, popping) = air_bubbles(state.air, state.max_air);
            for i in 0..(full + popping) as usize {
                let sprite = if (i as u32) < full {
                    AIR_BUBBLE
                } else {
                    AIR_BUBBLE_POP
                };
                draw_sprite(
                    &painter,
                    icons_tex.as_ref(),
                    sprite,
                    lay.air[i],
                    Color32::from_rgb(0, 148, 255),
                );
            }
        }
    } // show_vitals

    // --- Crosshair (behind the screens, above the world) --------------------
    if state.show_crosshair {
        draw_crosshair(ctx, screen.center(), unit);
    }

    // --- XP bar + level (survival-family only; hidden in Creative) ----------
    if state.xp_visible() {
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
    } // xp_visible
}

/// Draw the held-item name above the hotbar (vanilla
/// `GuiIngame.renderTooltip`): centred, top edge at `scaledHeight - 59`
/// GUI px, 14 px lower when the vitals rows are hidden (vanilla
/// `!playerController.shouldDrawHUD()` = Creative/Spectator), white with
/// shadow and the vanilla fade over the last [`HELD_NAME_FADE_TICKS`].
/// `held` is the held stack identity `(item id, damage)` and `name` its
/// display name; the highlight restarts when the identity changes, not
/// when the slot does (vanilla compares item + damage), so two identical
/// stacks do not retrigger it.
pub fn draw_held_item_name(
    ctx: &Context,
    state: &HudState,
    held: Option<(u16, u16)>,
    name: &str,
    visibility: HudVisibility,
    assets_root: &Path,
    icons: &mut HudIcons,
) {
    let now = ctx.input(|i| i.time);
    // Observe even when hidden so the countdown tracks vanilla ticks.
    icons.held_name.observe(held, now);
    if !visibility.hud_visible() || name.is_empty() {
        return;
    }
    let alpha = icons.held_name.alpha(now);
    if alpha == 0 {
        return;
    }
    let lay = layout_with_setting(
        ctx.screen_rect(),
        ctx.pixels_per_point(),
        state.selected_slot.min(8),
        state.gui_scale_setting,
    );
    let pos = lay.held_name_pos
        + vec2(
            0.0,
            if state.show_vitals {
                0.0
            } else {
                14.0 * lay.unit
            },
        );
    let mut painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("mc189-hud")));
    painter.multiply_opacity(f32::from(alpha) / 255.0);
    icons.bitmap.ensure(ctx, assets_root, "mc189-hud-font");
    icons.bitmap.draw_centered_top(
        ctx,
        &painter,
        pos.x,
        pos.y,
        lay.unit,
        name,
        (255, 255, 255),
        true,
    );
}

// ---------------------------------------------------------------------------
// Chat (minimal local surface: lines + T input, no network)
// ---------------------------------------------------------------------------

/// Seconds a chat line stays visible after the input closes
/// (vanilla unfocused fade lifetime).
pub const CHAT_LINE_LIFETIME_SECS: f64 = 10.0;

/// One displayed chat line with its insertion time (egui seconds).
#[derive(Clone, Debug, PartialEq)]
pub struct ChatLine {
    pub text: String,
    pub born: f64,
}

/// Local chat state: displayed lines plus the open input field.
/// Enter echoes the typed text as a local line (leading `/` kept,
/// nothing is sent anywhere in this slice).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatState {
    lines: Vec<ChatLine>,
    input: String,
    open: bool,
    /// The frame the input was opened on: that frame's text event
    /// is the opening key itself (`t`, or `/` when prefilled) and
    /// must not be appended to the fresh input.
    freshly_opened: bool,
}

impl ChatState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    #[allow(dead_code)] // exercised by tests below
    pub fn input(&self) -> &str {
        &self.input
    }

    #[allow(dead_code)] // exercised by tests below
    pub fn lines(&self) -> &[ChatLine] {
        &self.lines
    }

    /// Open the input field with `initial` text (e.g. `"/"`).
    pub fn open_chat(&mut self, initial: &str) {
        self.open = true;
        self.freshly_opened = true;
        self.input = initial.to_string();
    }

    pub fn close_chat(&mut self) {
        self.open = false;
        self.freshly_opened = false;
    }

    /// Take the opened-this-frame marker: `true` exactly once per
    /// [`Self::open_chat`]. The frame renderer uses it to drop the
    /// opening key's text event instead of typing it into the
    /// fresh input.
    pub fn take_freshly_opened(&mut self) -> bool {
        let fresh = self.freshly_opened;
        self.freshly_opened = false;
        fresh
    }

    /// Append a line stamped `now`; empty text is dropped.
    pub fn push_line(&mut self, text: impl Into<String>, now: f64) {
        let text = text.into();
        if !text.is_empty() {
            self.lines.push(ChatLine { text, born: now });
        }
    }

    /// Submit the input: echoes it as a line, clears and closes.
    /// Returns the submitted text (`None` when nothing was typed).
    pub fn submit(&mut self, now: f64) -> Option<String> {
        let text = std::mem::take(&mut self.input);
        self.open = false;
        self.freshly_opened = false;
        if text.is_empty() {
            None
        } else {
            self.push_line(text.clone(), now);
            Some(text)
        }
    }

    /// Apply one frame of input-field keys/text (open state only;
    /// caller passes the frame's edge flags). Returns submitted text.
    pub fn apply_frame_input(
        &mut self,
        now: f64,
        enter: bool,
        escape: bool,
        backspace: bool,
        text_events: &[String],
    ) -> Option<String> {
        if !self.open {
            return None;
        }
        if escape {
            self.close_chat();
            return None;
        }
        if backspace {
            self.input.pop();
        }
        for text in text_events {
            for ch in text.chars() {
                if !ch.is_control() {
                    self.input.push(ch);
                }
            }
        }
        if enter {
            return self.submit(now);
        }
        None
    }

    /// Drop lines older than the unfocused lifetime (no-op while open).
    pub fn prune(&mut self, now: f64) {
        if self.open {
            return;
        }
        self.lines
            .retain(|line| now - line.born <= CHAT_LINE_LIFETIME_SECS);
    }
}

/// Visible line count cap from the chat height settings: focused
/// input shows more history than the unfocused HUD. Settings are
/// normalised 0..=1 (vanilla slider fractions).
pub fn chat_line_limit(settings: &ChatSettings, open: bool) -> usize {
    let (base, span) = if open { (10.0, 10.0) } else { (5.0, 5.0) };
    let height = if open {
        settings.height_focused
    } else {
        settings.height_unfocused
    };
    let clamped = if height.is_finite() {
        height.clamp(0.0, 1.0)
    } else {
        1.0
    };
    (base + span * clamped).round() as usize
}

/// Chat text width in GUI pixels from the width setting (vanilla
/// slider: half-width at 0, full 320 GUI at 1).
pub fn chat_width_gui(settings: &ChatSettings) -> f32 {
    let width = if settings.width.is_finite() {
        settings.width.clamp(0.0, 1.0)
    } else {
        1.0
    };
    320.0 * (0.5 + 0.5 * width)
}

/// Lines to display now: age-filtered while closed, capped to the
/// most recent `chat_line_limit`; `Hidden` visibility shows none.
pub fn visible_chat_lines<'a>(
    chat: &'a ChatState,
    settings: &ChatSettings,
    now: f64,
) -> Vec<&'a ChatLine> {
    if settings.visibility == ChatVisibility::Hidden {
        return Vec::new();
    }
    let limit = chat_line_limit(settings, chat.is_open());
    let visible: Vec<&ChatLine> = chat
        .lines
        .iter()
        .filter(|line| chat.is_open() || now - line.born <= CHAT_LINE_LIFETIME_SECS)
        .collect();
    let start = visible.len().saturating_sub(limit);
    visible[start..].to_vec()
}

/// Draw chat lines (bottom-left, bitmap font) and, while open, the
/// translucent input strip along the bottom. Also consumes this
/// frame's text/key events for the input field. Local echo only.
pub fn draw_chat(
    ctx: &Context,
    chat: &mut ChatState,
    settings: &ChatSettings,
    assets_root: &Path,
    icons: &mut HudIcons,
    visibility: HudVisibility,
    gui_scale_setting: u8,
) {
    let now = ctx.input(|i| i.time);
    if chat.is_open() {
        let (enter, escape, backspace, texts) = ctx.input(|i| {
            let texts: Vec<String> = i
                .events
                .iter()
                .filter_map(|e| match e {
                    eframe::egui::Event::Text(text) => Some(text.clone()),
                    _ => None,
                })
                .collect();
            (
                i.key_pressed(eframe::egui::Key::Enter),
                i.key_pressed(eframe::egui::Key::Escape),
                i.key_pressed(eframe::egui::Key::Backspace),
                texts,
            )
        });
        // On the opening frame the text events are the opening key
        // itself (`t`, or the `/` already prefilled): drop them.
        let texts: &[String] = if chat.take_freshly_opened() {
            &[]
        } else {
            &texts
        };
        chat.apply_frame_input(now, enter, escape, backspace, texts);
    } else {
        chat.prune(now);
    }
    if visibility.hide_all {
        return;
    }
    let screen = ctx.screen_rect();
    let lay = layout_with_setting(screen, ctx.pixels_per_point(), 0, gui_scale_setting);
    let scale_factor = if settings.scale.is_finite() {
        0.5 + 0.5 * settings.scale.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let unit = lay.unit * scale_factor;
    let opacity = if settings.opacity.is_finite() {
        settings.opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    icons.bitmap.ensure(ctx, assets_root, "mc189-hud-font");
    let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("mc189-chat")));
    let width_gui = chat_width_gui(settings).min((screen.width() / unit.max(0.01)).max(1.0));

    // Flatten wrapped display lines (oldest first).
    let mut display: Vec<String> = Vec::new();
    for line in visible_chat_lines(chat, settings, now) {
        display.extend(icons.bitmap.wrap(&line.text, width_gui));
    }
    let strip_h = 10.0 * unit;
    let bottom = if chat.is_open() {
        screen.max.y - strip_h
    } else {
        screen.max.y
    };
    let line_alpha = ((if chat.is_open() { 160.0 } else { 96.0 }) * opacity) as u8;
    for (i, text) in display.iter().enumerate() {
        let y = bottom - ((display.len() - i) as f32) * 10.0 * unit;
        let text_w = icons.bitmap.width(text) * unit;
        let bg = Rect::from_min_size(
            pos2(screen.min.x, y),
            vec2(text_w + 4.0 * unit, 10.0 * unit),
        );
        painter.rect_filled(bg, Rounding::ZERO, Color32::from_black_alpha(line_alpha));
        icons.bitmap.draw_left_top(
            ctx,
            &painter,
            screen.min.x + 2.0 * unit,
            y + unit,
            unit,
            text,
            (255, 255, 255),
            true,
        );
    }

    if chat.is_open() {
        let strip = Rect::from_min_size(
            pos2(screen.min.x, screen.max.y - strip_h),
            vec2(screen.width().min(width_gui * unit + 4.0 * unit), strip_h),
        );
        let strip_alpha = (160.0 * opacity) as u8;
        painter.rect_filled(
            strip,
            Rounding::ZERO,
            Color32::from_black_alpha(strip_alpha),
        );
        icons.bitmap.draw_left_top(
            ctx,
            &painter,
            strip.min.x + 2.0 * unit,
            strip.min.y + unit,
            unit,
            &chat.input,
            (255, 255, 255),
            true,
        );
        if now.fract() < 0.5 {
            let caret_x = strip.min.x + (2.0 + icons.bitmap.width(&chat.input)) * unit;
            let caret =
                Rect::from_min_size(pos2(caret_x, strip.min.y + unit), vec2(unit, 8.0 * unit));
            painter.rect_filled(caret, Rounding::ZERO, Color32::WHITE);
        }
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
        // Vanilla hearts jitter at ceil(health) <= 4.
        assert!(hearts_shaking(4.0));
        assert!(hearts_shaking(3.9));
        assert!(hearts_shaking(0.0));
        assert!(!hearts_shaking(4.1));
        assert!(!hearts_shaking(20.0));
        assert!(!hearts_shaking(f32::NAN));
        // Vanilla hunger jitter: zero saturation only, on the
        // food-dependent 20 Hz tick period.
        assert!(hunger_shaking(20, 0.0, 0.0)); // tick 0
        assert!(!hunger_shaking(20, 0.0, 0.05)); // tick 1
        assert!(hunger_shaking(20, 0.0, 3.075)); // tick 61 = period
        assert!(!hunger_shaking(20, 0.5, 0.0)); // saturation remains
        assert!(hunger_shaking(0, 0.0, 0.05)); // period 1: every tick
        assert!(!hunger_shaking(20, f32::NAN, 0.0));
        for time in [0.0, 0.37, 1.9, 123.456] {
            for i in 0..10 {
                let off = shake_offset(time, i, 3.0);
                assert!(off.abs() <= 3.0, "offset {off} out of bounds");
                let heart = heart_shake_offset(time, i, 3.0);
                assert!((0.0..=3.0).contains(&heart), "heart offset {heart}");
            }
        }
        assert_eq!(shake_offset(f64::NAN, 0, 3.0), 0.0);
        assert_eq!(heart_shake_offset(f64::NAN, 0, 3.0), 0.0);
    }

    #[test]
    fn held_name_alpha_table() {
        // Vanilla min(255, ticks * 256 / 10): opaque until the last 10
        // ticks, then linear to 0.
        assert_eq!(held_name_alpha(0), 0);
        assert_eq!(held_name_alpha(1), 25);
        assert_eq!(held_name_alpha(5), 128);
        assert_eq!(held_name_alpha(9), 230);
        assert_eq!(held_name_alpha(10), 255);
        assert_eq!(held_name_alpha(HELD_NAME_TICKS), 255);
        assert_eq!(held_name_alpha(u32::MAX), 255);
    }

    #[test]
    fn held_highlight_restarts_only_on_stack_change() {
        let mut hl = HeldItemHighlight::default();
        assert_eq!(hl.alpha(0.0), 0);
        hl.observe(Some((1, 0)), 10.0);
        assert_eq!(hl.alpha(10.0), 255);
        assert_eq!(hl.alpha(11.0), 255); // 20 ticks left
        assert_eq!(hl.alpha(11.6), 204); // 8 ticks left: fading
        assert_eq!(hl.alpha(12.0), 0); // 2 s window over

        // Same identity does not restart the countdown (vanilla
        // compares item + damage, not the slot).
        hl.observe(Some((1, 0)), 20.0);
        assert_eq!(hl.alpha(20.0), 0);
        // A different stack (damage counts) restarts it.
        hl.observe(Some((1, 1)), 30.0);
        assert_eq!(hl.alpha(30.0), 255);
        // Empty hand hides the overlay immediately.
        hl.observe(None, 31.0);
        assert_eq!(hl.alpha(31.0), 0);
        // Non-finite time never reads as a live overlay.
        hl.observe(Some((2, 0)), 32.0);
        assert_eq!(hl.alpha(f64::NAN), 0);
    }

    #[test]
    fn armor_points_table() {
        assert_eq!(armor_points([None; 4]), 0);
        assert_eq!(armor_points_for_item(298), 1); // leather helmet
        assert_eq!(armor_points_for_item(311), 8); // diamond chestplate
        assert_eq!(armor_points_for_item(260), 0); // not armor
                                                   // Full sets match vanilla totals (10 full icons at 20).
        assert_eq!(
            armor_points([Some(313), Some(312), Some(311), Some(310)]),
            20
        );
        assert_eq!(
            armor_points([Some(309), Some(308), Some(307), Some(306)]),
            15
        );
        assert_eq!(
            armor_points([Some(301), Some(300), Some(299), Some(298)]),
            7
        );
        assert_eq!(
            armor_points([Some(305), Some(304), Some(303), Some(302)]),
            12
        );
        assert_eq!(
            armor_points([Some(317), Some(316), Some(315), Some(314)]),
            11
        );
    }

    #[test]
    fn air_bubbles_table() {
        assert_eq!(air_bubbles(300, 300), (10, 0));
        assert_eq!(air_bubbles(400, 300), (10, 0)); // clamped to max
        assert_eq!(air_bubbles(299, 300), (10, 0));
        assert_eq!(air_bubbles(271, 300), (9, 1));
        assert_eq!(air_bubbles(270, 300), (9, 0));
        assert_eq!(air_bubbles(30, 300), (1, 0));
        assert_eq!(air_bubbles(2, 300), (0, 1));
        assert_eq!(air_bubbles(1, 300), (0, 1));
        assert_eq!(air_bubbles(0, 300), (0, 0));
        assert_eq!(air_bubbles(150, 0), (0, 0)); // no max: no bubbles
                                                 // Never more than ten bubbles in total.
        for air in (0..=300).step_by(7) {
            let (full, popping) = air_bubbles(air, 300);
            assert!(full + popping <= 10, "air {air}");
        }
    }

    #[test]
    fn blink_overlay_maps_previous_health() {
        assert_eq!(
            blink_overlay_sprite(HeartKind::Full),
            Some(HEART_BLINK_FULL)
        );
        assert_eq!(
            blink_overlay_sprite(HeartKind::Half),
            Some(HEART_BLINK_HALF)
        );
        assert_eq!(
            blink_overlay_sprite(HeartKind::PoisonFull),
            Some(HEART_BLINK_POISON_FULL)
        );
        assert_eq!(
            blink_overlay_sprite(HeartKind::PoisonHalf),
            Some(HEART_BLINK_POISON_HALF)
        );
        assert_eq!(blink_overlay_sprite(HeartKind::Empty), None);
    }

    #[test]
    fn hud_state_vitals_defaults() {
        let state = HudState::new();
        assert_eq!(state.saturation, 5.0);
        assert!(!state.heart_blink);
        assert_eq!(state.last_health, 20.0);
        assert_eq!(state.armor, [None; 4]);
        assert_eq!(
            (state.air, state.max_air, state.underwater),
            (300, 300, false)
        );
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
        // Armor and air share the row 10 px above the hearts.
        assert!(close(lay.armor[0].min.x, lay.hotbar.min.x));
        assert!(close(lay.armor[0].min.y, (240.0 - 49.0) * 3.0));
        assert!(close(lay.armor[1].min.x - lay.armor[0].min.x, 24.0));
        assert!(close(lay.air[0].max.x, lay.hotbar.max.x));
        assert!(close(lay.air[0].min.y, lay.armor[0].min.y));
        // 8 GUI px pitch, 9 px sprites: neighbouring bubbles overlap 1 px.
        assert!(close(lay.air[0].min.x - lay.air[1].min.x, 24.0));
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
        // Held-item name: horizontally centred, 59 GUI px above the
        // bottom (vanilla `scaledHeight - 59`).
        assert!(close(lay.held_name_pos.x, 640.0));
        assert!(close(lay.held_name_pos.y, (240.0 - 59.0) * 3.0));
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
            HEART_CONTAINER_BLINK,
            HEART_FULL,
            HEART_HALF,
            HEART_POISON_FULL,
            HEART_POISON_HALF,
            HEART_BLINK_FULL,
            HEART_BLINK_HALF,
            HEART_BLINK_POISON_FULL,
            HEART_BLINK_POISON_HALF,
            ARMOR_EMPTY,
            ARMOR_HALF,
            ARMOR_FULL,
            AIR_BUBBLE,
            AIR_BUBBLE_POP,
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
        // Flat fallback is side-first, then the other distinct faces.
        let grass = stack_texture_relpaths(2, 0);
        assert_eq!(grass[0], "blocks/grass_side.png");
        assert!(grass.contains(&"blocks/grass_top.png".to_string()));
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
        assert_eq!(poison.get(&[148, 120, 24, 255]), Some(&16));
        let poison_half = colour_counts(pxs, w, HEART_POISON_HALF);
        assert_eq!(poison_half.get(&[148, 120, 24, 255]), Some(&9));
        let blink = colour_counts(pxs, w, HEART_BLINK_FULL);
        assert_eq!(blink.get(&[255, 161, 161, 255]), Some(&26));
        let armor_full = colour_counts(pxs, w, ARMOR_FULL);
        assert_eq!(armor_full.get(&[184, 185, 196, 255]), Some(&28));
        let bubble = colour_counts(pxs, w, AIR_BUBBLE);
        assert_eq!(bubble.get(&[0, 148, 255, 255]), Some(&9));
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

    #[test]
    fn xp_gate_defaults_on_and_hides_in_creative() {
        assert!(HudState::new().xp_visible());
        let creative = HudState {
            show_xp: false,
            ..HudState::new()
        };
        assert!(!creative.xp_visible());
        assert!(creative.show_vitals);
    }

    #[test]
    fn crosshair_geometry_exact_centre() {
        let [h, v] = crosshair_arms_gui();
        assert!(close(h.min.x, -4.5) && close(h.max.x, 4.5));
        assert!(close(h.min.y, -0.5) && close(h.max.y, 0.5));
        assert!(close(v.min.x, -0.5) && close(v.max.x, 0.5));
        assert!(close(v.min.y, -4.5) && close(v.max.y, 4.5));
        // At unit 2 (scale 2, 1 point per GUI px at ppp 2): the
        // measured 18x18 span with 2px arms, centred exactly on a
        // half-pixel centre like the 1280x712 original capture.
        let center = pos2(640.5, 356.5);
        let [h, v] = crosshair_arms(center, 2.0);
        assert!(close(h.width(), 18.0) && close(h.height(), 2.0));
        assert!(close(v.width(), 2.0) && close(v.height(), 18.0));
        assert!(close(h.center().x, 640.5) && close(h.center().y, 356.5));
        assert!(close(v.center().x, 640.5) && close(v.center().y, 356.5));
    }

    #[test]
    fn gui_scale_table_vanilla_ceil_div() {
        assert_eq!(gui_scale(1280.0, 712.0), 2.0);
        assert_eq!(gui_scale(1280.0, 719.0), 3.0);
        assert_eq!(gui_scale(1280.0, 720.0), 3.0);
        assert_eq!(gui_scale(854.0, 480.0), 2.0);
        assert_eq!(gui_scale(1920.0, 1080.0), 4.0);
        assert_eq!(gui_scale(320.0, 240.0), 1.0);
        assert_eq!(gui_scale(800.0, 600.0), 2.0);
        assert_eq!(gui_scale(0.0, 0.0), 1.0);
        assert_eq!(gui_scale(f32::NAN, 720.0), 1.0);
        assert_eq!(gui_scale(-5.0, 720.0), 1.0);
        // One shared rule: hud and screens_ui agree everywhere.
        for (w, h) in [
            (1280u32, 712u32),
            (1280, 720),
            (854, 480),
            (1920, 1080),
            (320, 240),
            (800, 600),
            (427, 240),
        ] {
            assert_eq!(
                gui_scale(w as f32, h as f32),
                crate::screens_ui::auto_gui_scale(w, h) as f32,
                "{w}x{h}"
            );
        }
    }

    #[test]
    fn f1_f3_toggles() {
        let mut vis = HudVisibility::new();
        assert!(!vis.hide_all && !vis.show_debug);
        assert!(vis.hud_visible());
        assert!(!vis.debug_visible());
        vis.apply_keys(false, true);
        assert!(vis.debug_visible());
        vis.apply_keys(false, true);
        assert!(!vis.debug_visible());
        vis.apply_keys(false, true);
        vis.apply_keys(true, false);
        assert!(!vis.hud_visible());
        assert!(!vis.debug_visible());
        vis.apply_keys(true, false);
        assert!(vis.hud_visible());
        assert!(vis.debug_visible());
        vis.apply_keys(false, false);
        assert!(vis.debug_visible());
    }

    #[test]
    fn stack_counts_follow_inventory_counts() {
        // Counts above 1 draw in every gamemode; 0/1 never do. The
        // number is the inventory count itself: a give stack of 64
        // (the original Creative reference shot) reads `64`, a
        // count-1 stack reads nothing — no gamemode rewriting.
        assert!(!stack_count_visible(0));
        assert!(!stack_count_visible(1));
        assert!(stack_count_visible(2));
        assert!(stack_count_visible(64));
        // Block detection behind iso eligibility / flat fallbacks.
        assert!(block_state_for(1, 0).is_some());
        assert!(block_state_for(20, 0).is_some());
        assert!(block_state_for(260, 0).is_none());
        assert!(block_state_for(0, 0).is_none());
        assert!(block_state_for(9999, 0).is_none());
    }

    #[test]
    fn gui_scale_for_setting_table_and_layout() {
        // Auto follows the shared ceil-div rule.
        assert_eq!(gui_scale_for_setting(1280.0, 712.0, 0), 2.0);
        assert_eq!(gui_scale_for_setting(1280.0, 720.0, 0), 3.0);
        // Literal settings pass through at any size (clamped to 3),
        // matching GuiScaleSetting::effective.
        assert_eq!(gui_scale_for_setting(1280.0, 720.0, 1), 1.0);
        assert_eq!(gui_scale_for_setting(1280.0, 720.0, 2), 2.0);
        assert_eq!(gui_scale_for_setting(320.0, 240.0, 3), 3.0);
        assert_eq!(gui_scale_for_setting(1280.0, 720.0, 99), 3.0);
        assert_eq!(gui_scale_for_setting(0.0, 0.0, 0), 1.0);
        assert_eq!(gui_scale_for_setting(0.0, 0.0, 2), 2.0);
        assert_eq!(gui_scale_for_setting(f32::NAN, 720.0, 0), 1.0);
        // Layout honours the setting: Small at 1280x720 is scale 1.
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0));
        let small = layout_with_setting(screen, 1.0, 0, 1);
        assert_eq!(small.scale, 1.0);
        assert!(close(small.unit, 1.0));
        assert!(close(small.hotbar.width(), 182.0));
        // Auto at the same size is scale 3; HudState default is Auto.
        assert_eq!(layout_with_setting(screen, 1.0, 0, 0).scale, 3.0);
        assert_eq!(HudState::new().gui_scale_setting, 0);
    }

    #[test]
    fn iso_icon_eligibility_table() {
        // Registered blocks whose mesher face table names textures
        // for the top and both visible sides draw iso cubes.
        assert!(iso_icon_eligible(1, 0)); // stone
        assert!(iso_icon_eligible(2, 0)); // grass (top/sides differ)
        assert!(iso_icon_eligible(5, 1)); // spruce planks
        assert!(iso_icon_eligible(35, 14)); // red wool
        assert!(iso_icon_eligible(17, 0)); // oak log
                                           // Texture-less blocks and non-blocks fall back flat.
        assert!(!iso_icon_eligible(166, 0)); // barrier: missingno
        assert!(!iso_icon_eligible(130, 0)); // ender chest: missingno
        assert!(!iso_icon_eligible(260, 0)); // apple: not a block
        assert!(!iso_icon_eligible(0, 0));
        assert!(!iso_icon_eligible(9999, 0));
    }

    #[test]
    fn iso_cube_faces_geometry_and_shades() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(16.0, 16.0));
        let faces = iso_cube_faces(rect);
        assert_eq!(faces[0].dir, FaceDir::Up);
        assert_eq!(faces[1].dir, FaceDir::West);
        assert_eq!(faces[2].dir, FaceDir::South);
        assert!(close(faces[0].shade, 1.0));
        assert!(close(faces[1].shade, 0.6));
        assert!(close(faces[2].shade, 0.8));
        // Top vertex at top-centre; every corner inside the rect.
        assert!(close(faces[0].corners[0].x, 18.0));
        assert!(close(faces[0].corners[0].y, 20.0));
        for face in &faces {
            for corner in &face.corners {
                assert!(rect.contains(*corner), "{corner:?} outside {rect:?}");
            }
        }
        // Shared centre vertex where the three faces meet.
        assert_eq!(faces[0].corners[2], faces[1].corners[1]);
        assert_eq!(faces[0].corners[2], faces[2].corners[0]);
    }

    #[test]
    fn chat_state_echo_submit_and_prune() {
        let mut chat = ChatState::new();
        assert!(!chat.is_open());
        chat.open_chat("");
        let typed = vec!["hello".to_string()];
        assert_eq!(
            chat.apply_frame_input(1.0, false, false, false, &typed),
            None
        );
        assert_eq!(chat.input(), "hello");
        chat.apply_frame_input(1.0, false, false, true, &[]);
        assert_eq!(chat.input(), "hell");
        let submitted = chat.apply_frame_input(2.0, true, false, false, &[]);
        assert_eq!(submitted.as_deref(), Some("hell"));
        assert!(!chat.is_open());
        assert_eq!(chat.lines().len(), 1);
        assert_eq!(chat.lines()[0].text, "hell");
        // Escape cancels without echoing.
        chat.open_chat("/time");
        chat.apply_frame_input(3.0, false, true, false, &[]);
        assert!(!chat.is_open());
        assert_eq!(chat.lines().len(), 1);
        // Aged lines prune once closed; fresh lines stay.
        chat.push_line("old", 0.0);
        chat.push_line("fresh", 100.0);
        chat.prune(100.0);
        assert!(chat
            .lines()
            .iter()
            .all(|l| l.text != "old" || l.born > 90.0));
        // While open, pruning is suspended.
        chat.open_chat("");
        let before = chat.lines().len();
        chat.prune(1_000.0);
        assert_eq!(chat.lines().len(), before);
    }

    #[test]
    fn chat_opening_frame_marker_fires_once() {
        let mut chat = ChatState::new();
        assert!(!chat.take_freshly_opened());
        // Opening with T: the frame's `t` text event is dropped by
        // the renderer (see draw_chat); the marker fires once.
        chat.open_chat("");
        assert!(chat.take_freshly_opened());
        assert!(!chat.take_freshly_opened());
        // Opening with `/` prefilled: same one-shot marker.
        chat.close_chat();
        assert!(!chat.take_freshly_opened());
        chat.open_chat("/");
        assert_eq!(chat.input(), "/");
        assert!(chat.take_freshly_opened());
        assert!(!chat.take_freshly_opened());
        // Submit clears a still-pending marker.
        chat.open_chat("hi");
        chat.submit(0.0);
        assert!(!chat.take_freshly_opened());
    }

    #[test]
    fn chat_visibility_and_limits() {
        let mut settings = ChatSettings::default();
        assert_eq!(chat_line_limit(&settings, true), 20);
        assert_eq!(chat_line_limit(&settings, false), 10);
        settings.height_focused = 0.0;
        settings.height_unfocused = 0.0;
        assert_eq!(chat_line_limit(&settings, true), 10);
        assert_eq!(chat_line_limit(&settings, false), 5);
        assert!(close(chat_width_gui(&ChatSettings::default()), 320.0));

        let mut chat = ChatState::new();
        for i in 0..25 {
            chat.push_line(format!("line{i}"), 50.0);
        }
        settings.height_unfocused = 1.0;
        let visible = visible_chat_lines(&chat, &settings, 50.0);
        assert_eq!(visible.len(), 10);
        assert_eq!(visible[0].text, "line15");
        // Aged past the lifetime: nothing shows while closed.
        assert!(visible_chat_lines(&chat, &settings, 61.0).is_empty());
        // Open input ignores age.
        chat.open_chat("");
        settings.height_focused = 1.0;
        assert_eq!(visible_chat_lines(&chat, &settings, 61.0).len(), 20);
        // Hidden visibility suppresses everything.
        settings.visibility = ChatVisibility::Hidden;
        assert!(visible_chat_lines(&chat, &settings, 61.0).is_empty());
    }
}
