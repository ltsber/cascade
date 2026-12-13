//! Clean flat theme (Agent 7 owns final polish).
//! Rules: NO purple, NO gradients anywhere. Flat off-white/mist background,
//! slate text, deep-teal accent, thin borders, visible focus, generous
//! spacing. Light theme is the v1 default (dark variant later).

use eframe::egui;

pub const BG: egui::Color32 = egui::Color32::from_rgb(0xF8, 0xFA, 0xFC);
pub const CARD: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const INK: egui::Color32 = egui::Color32::from_rgb(0x1E, 0x29, 0x3B);
pub const MUTED: egui::Color32 = egui::Color32::from_rgb(0x64, 0x74, 0x8B);
pub const BORDER: egui::Color32 = egui::Color32::from_rgb(0xE2, 0xE8, 0xF0);
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(0x0F, 0x76, 0x6E);
pub const ACCENT_HOVER: egui::Color32 = egui::Color32::from_rgb(0x11, 0x5E, 0x57);
pub const ON_ACCENT: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const DANGER: egui::Color32 = egui::Color32::from_rgb(0xDC, 0x26, 0x26);
pub const OK: egui::Color32 = egui::Color32::from_rgb(0x16, 0x65, 0x2D);

pub fn apply_clean_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.faint_bg_color = CARD;
    v.extreme_bg_color = egui::Color32::WHITE;
    v.override_text_color = Some(INK);
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = egui::Stroke::new(1.0f32, ON_ACCENT);
    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.weak_bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0f32, BORDER);
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0f32, BORDER);
    v.widgets.hovered.bg_fill = egui::Color32::from_rgb(0xF1, 0xF5, 0xF9);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0f32, BORDER);
    v.widgets.active.bg_fill = egui::Color32::from_rgb(0xE2, 0xE8, 0xF0);
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(14.0, 7.0);
    style.spacing.window_margin = egui::Margin::same(14.0f32);
    ctx.set_style(style);
}
