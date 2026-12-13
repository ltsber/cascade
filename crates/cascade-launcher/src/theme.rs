//! Clean flat light theme (Minimalism / Swiss).
//! Rules: NO purple anywhere, NO gradients. Flat slate surfaces,
//! slate ink, deep-teal accent, 1px borders, generous spacing.

use eframe::egui;

/// App background: `#F8FAFC`.
pub const BG: egui::Color32 = egui::Color32::from_rgb(0xF8, 0xFA, 0xFC);
/// Card / window surface: white.
pub const CARD: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// Primary text: `#1E293B`.
pub const INK: egui::Color32 = egui::Color32::from_rgb(0x1E, 0x29, 0x3B);
/// Secondary text: `#64748B`.
pub const MUTED: egui::Color32 = egui::Color32::from_rgb(0x64, 0x74, 0x8B);
/// Hairlines and widget strokes: `#E2E8F0`.
pub const BORDER: egui::Color32 = egui::Color32::from_rgb(0xE2, 0xE8, 0xF0);
/// Deep teal accent: `#0F766E`.
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(0x0F, 0x76, 0x6E);
/// Deep teal accent hover: `#115E57`.
#[allow(dead_code)] // for screens to use on accent hover states
pub const ACCENT_HOVER: egui::Color32 = egui::Color32::from_rgb(0x11, 0x5E, 0x57);
/// Text on [`ACCENT`] fills: white.
pub const ON_ACCENT: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// Errors / destructive actions: `#DC2626`.
pub const DANGER: egui::Color32 = egui::Color32::from_rgb(0xDC, 0x26, 0x26);
/// Success / healthy state: `#166534`.
pub const OK: egui::Color32 = egui::Color32::from_rgb(0x16, 0x65, 0x34);

/// Flat hover surface (`#F1F5F9`, slate-100).
const SURFACE_HOVER: egui::Color32 = egui::Color32::from_rgb(0xF1, 0xF5, 0xF9);
/// Flat pressed surface (same value as [`BORDER`], `#E2E8F0`).
const SURFACE_PRESSED: egui::Color32 = BORDER;

/// A white card with a 1px [`BORDER`] stroke, 8px rounding and 12px
/// inner margin. Flat: no shadow, no gradient.
#[allow(dead_code)] // helper for screens
pub fn card_frame() -> egui::Frame {
    egui::Frame {
        inner_margin: egui::Margin::same(12.0),
        outer_margin: egui::Margin::ZERO,
        rounding: egui::Rounding::same(8.0),
        shadow: egui::Shadow::NONE,
        fill: CARD,
        stroke: egui::Stroke::new(1.0f32, BORDER),
    }
}

/// Section title: Heading text style (22pt), strong, in [`INK`],
/// with a little extra space before and after the section.
#[allow(dead_code)] // helper for screens
pub fn section_heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(text)
            .text_style(egui::TextStyle::Heading)
            .strong()
            .color(INK),
    );
    ui.add_space(2.0);
}

/// Strong white text for use on [`ACCENT`] / [`ACCENT_HOVER`] fills.
#[allow(dead_code)] // helper for screens
pub fn primary_text(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).strong().color(ON_ACCENT)
}

/// Secondary text in [`MUTED`].
#[allow(dead_code)] // helper for screens
pub fn muted_text(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).color(MUTED)
}

pub fn apply_clean_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    // --- Text styles -----------------------------------------------------
    // Heading 22 (render strong via RichText::strong), Body 14,
    // Monospace 12 for logs and paths.
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(22.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, egui::FontId::monospace(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));

    // --- Spacing ----------------------------------------------------------
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(14.0, 7.0);
    style.spacing.window_margin = egui::Margin::same(14.0);
    style.spacing.menu_margin = egui::Margin::same(10.0);
    style.spacing.indent = 18.0;
    style.spacing.icon_spacing = 6.0;

    // Thin subtle scrollbars: narrow floating bar, faint when dormant.
    let mut scroll = egui::style::ScrollStyle::thin();
    scroll.bar_width = 6.0;
    scroll.floating_width = 3.0;
    scroll.floating_allocated_width = 0.0;
    scroll.handle_min_length = 20.0;
    scroll.bar_inner_margin = 2.0;
    scroll.bar_outer_margin = 2.0;
    scroll.dormant_background_opacity = 0.0;
    scroll.active_background_opacity = 0.15;
    scroll.interact_background_opacity = 0.3;
    scroll.dormant_handle_opacity = 0.35;
    scroll.active_handle_opacity = 0.6;
    scroll.interact_handle_opacity = 0.8;
    scroll.foreground_color = false;
    style.spacing.scroll = scroll;

    // --- Visuals ----------------------------------------------------------
    let mut v = egui::Visuals::light();
    v.dark_mode = false;
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.faint_bg_color = SURFACE_HOVER;
    v.extreme_bg_color = CARD;
    v.code_bg_color = SURFACE_HOVER;
    v.override_text_color = Some(INK);
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = egui::Color32::from_rgb(0xB4, 0x53, 0x09);
    v.error_fg_color = DANGER;
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = egui::Stroke::new(1.0f32, ON_ACCENT);
    v.window_rounding = egui::Rounding::same(8.0);
    v.menu_rounding = egui::Rounding::same(8.0);
    v.window_stroke = egui::Stroke::new(1.0f32, BORDER);
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    v.button_frame = true;

    // Flat widgets: solid fills only, 1px border strokes, 6px rounding.
    let flat = |bg_fill: egui::Color32,
                weak_bg_fill: egui::Color32,
                fg: egui::Color32|
     -> egui::style::WidgetVisuals {
        egui::style::WidgetVisuals {
            bg_fill,
            weak_bg_fill,
            bg_stroke: egui::Stroke::new(1.0f32, BORDER),
            fg_stroke: egui::Stroke::new(1.0f32, fg),
            rounding: egui::Rounding::same(6.0),
            expansion: 0.0,
        }
    };

    v.widgets.noninteractive = flat(CARD, CARD, INK);
    v.widgets.inactive = flat(CARD, CARD, INK);
    v.widgets.hovered = flat(SURFACE_HOVER, SURFACE_HOVER, INK);
    v.widgets.active = flat(SURFACE_PRESSED, SURFACE_PRESSED, INK);
    v.widgets.open = flat(SURFACE_HOVER, SURFACE_HOVER, INK);

    style.visuals = v;
    ctx.set_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(c: egui::Color32) -> [u8; 4] {
        c.to_array()
    }

    #[test]
    fn palette_constants_match_exact_hexes() {
        let cases: [(egui::Color32, [u8; 4], &str); 10] = [
            (BG, [0xF8, 0xFA, 0xFC, 0xFF], "BG #F8FAFC"),
            (CARD, [0xFF, 0xFF, 0xFF, 0xFF], "CARD #FFFFFF"),
            (INK, [0x1E, 0x29, 0x3B, 0xFF], "INK #1E293B"),
            (MUTED, [0x64, 0x74, 0x8B, 0xFF], "MUTED #64748B"),
            (BORDER, [0xE2, 0xE8, 0xF0, 0xFF], "BORDER #E2E8F0"),
            (ACCENT, [0x0F, 0x76, 0x6E, 0xFF], "ACCENT #0F766E"),
            (
                ACCENT_HOVER,
                [0x11, 0x5E, 0x57, 0xFF],
                "ACCENT_HOVER #115E57",
            ),
            (ON_ACCENT, [0xFF, 0xFF, 0xFF, 0xFF], "ON_ACCENT #FFFFFF"),
            (DANGER, [0xDC, 0x26, 0x26, 0xFF], "DANGER #DC2626"),
            (OK, [0x16, 0x65, 0x34, 0xFF], "OK #166534"),
        ];
        for (color, expected, name) in cases {
            assert_eq!(rgb(color), expected, "{name}");
        }
    }

    #[test]
    fn accent_is_teal_not_purple() {
        // Teal #0F766E = (R 15, G 118, B 110): green is the dominant
        // channel and blue sits below green. Purple would have high
        // red + blue with low green, so green-dominance excludes it.
        // (A literal `B < R` check cannot hold for this teal, since
        // B=110 > R=15; the discriminating check is `B < G` with
        // `G` maximal.)
        for c in [ACCENT, ACCENT_HOVER] {
            assert!(c.g() > c.b(), "ACCENT green must exceed blue: {c:?}");
            assert!(c.g() > c.r(), "ACCENT green must exceed red: {c:?}");
            assert!(c.b() > c.r(), "ACCENT blue must exceed red: {c:?}");
        }
        assert!(ACCENT.g() > ACCENT.b() && ACCENT.b() > ACCENT.r());
    }

    /// WCAG 2.x relative luminance of an sRGB color.
    fn relative_luminance(c: egui::Color32) -> f64 {
        fn linearize(v: u8) -> f64 {
            let s = f64::from(v) / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linearize(c.r()) + 0.7152 * linearize(c.g()) + 0.0722 * linearize(c.b())
    }

    fn contrast_ratio(a: egui::Color32, b: egui::Color32) -> f64 {
        let (la, lb) = (relative_luminance(a), relative_luminance(b));
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn ink_on_bg_contrast_at_least_7() {
        let ratio = contrast_ratio(INK, BG);
        assert!(ratio >= 7.0, "INK on BG contrast {ratio:.2} < 7.0");
    }

    #[test]
    fn muted_on_bg_contrast_at_least_4_5() {
        let ratio = contrast_ratio(MUTED, BG);
        assert!(ratio >= 4.5, "MUTED on BG contrast {ratio:.2} < 4.5");
    }

    #[test]
    fn on_accent_on_accent_contrast_at_least_4_5() {
        let ratio = contrast_ratio(ON_ACCENT, ACCENT);
        assert!(
            ratio >= 4.5,
            "ON_ACCENT on ACCENT contrast {ratio:.2} < 4.5"
        );
    }
}
