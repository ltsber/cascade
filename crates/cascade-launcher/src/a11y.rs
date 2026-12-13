//! Accessibility helpers for the Cascade launcher.
//!
//! Std-only on purpose: this module has no `egui` (or any other crate)
//! dependency, so the colour-contrast maths and the keyboard-shortcut
//! table can be verified standalone with `rustc --test`. The GUI layer
//! adapts its native key events to the plain `&str` keys used here
//! (for example `"1"`, `"Escape"`) and passes its text-focus /
//! modifier state in explicitly.

/// Primary text colour (slate 800).
pub const INK: [u8; 3] = [0x1E, 0x29, 0x3B];
/// Default background colour (slate 50).
pub const BG: [u8; 3] = [0xF8, 0xFA, 0xFC];
/// Secondary / muted text colour (slate 500).
pub const MUTED: [u8; 3] = [0x64, 0x74, 0x8B];
/// Accent colour (teal 700).
pub const ACCENT: [u8; 3] = [0x0F, 0x76, 0x6E];
/// Pure white (text on the accent colour, cards).
pub const WHITE: [u8; 3] = [255, 255, 255];

/// WCAG 2.x relative luminance of an sRGB colour.
///
/// Each 8-bit channel is normalised to `0.0..=1.0` and linearised
/// (piecewise: `c / 12.92` at or below `0.04045`, otherwise
/// `((c + 0.055) / 1.055) ^ 2.4`), then combined as
/// `0.2126 * R + 0.7152 * G + 0.0722 * B`. Pure black yields `0.0`
/// and pure white yields `1.0`.
pub fn relative_luminance(rgb: [u8; 3]) -> f64 {
    fn linearise(channel: u8) -> f64 {
        let c = f64::from(channel) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linearise(rgb[0]) + 0.7152 * linearise(rgb[1]) + 0.0722 * linearise(rgb[2])
}

/// WCAG contrast ratio between two colours, in the range `1.0..=21.0`.
///
/// Defined as `(L_lighter + 0.05) / (L_darker + 0.05)` where `L` is
/// [`relative_luminance`], so the ratio is symmetric in its arguments.
pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let lum_a = relative_luminance(a);
    let lum_b = relative_luminance(b);
    let lighter = lum_a.max(lum_b);
    let darker = lum_a.min(lum_b);
    (lighter + 0.05) / (darker + 0.05)
}

/// Whether `fg` on `bg` meets WCAG AA for normal-sized text
/// (contrast ratio `>= 4.5`).
pub fn passes_aa_normal(fg: [u8; 3], bg: [u8; 3]) -> bool {
    contrast_ratio(fg, bg) >= 4.5
}

/// Whether `fg` on `bg` meets WCAG AAA for normal-sized text
/// (contrast ratio `>= 7.0`).
pub fn passes_aaa_normal(fg: [u8; 3], bg: [u8; 3]) -> bool {
    contrast_ratio(fg, bg) >= 7.0
}

/// A launcher UI action triggered from the keyboard.
///
/// [`UiAction::None`] means "not a launcher shortcut": the key event
/// should be left for the toolkit / focused widget to handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiAction {
    /// Switch to the Overview tab.
    TabOverview,
    /// Switch to the Prepare tab.
    TabPrepare,
    /// Switch to the Verify tab.
    TabVerify,
    /// Switch to the Patches tab.
    TabPatches,
    /// Switch to the Settings tab.
    TabSettings,
    /// Cancel the current operation / close the current transient UI.
    Cancel,
    /// No launcher action for this key press.
    None,
}

/// Map a key press to a [`UiAction`] without depending on `egui`.
///
/// `key` is the plain key name supplied by the caller's adapter
/// (e.g. `"1"`, `"Escape"`); `ctrl` reports whether Ctrl was held;
/// `text_focused` reports whether a text field currently has focus.
///
/// Documented mapping table (deliberately simple):
///
/// | `key`     | `ctrl` | `text_focused` | result         |
/// |-----------|--------|----------------|----------------|
/// | `"1"`     | false  | false          | `TabOverview`  |
/// | `"2"`     | false  | false          | `TabPrepare`   |
/// | `"3"`     | false  | false          | `TabVerify`    |
/// | `"4"`     | false  | false          | `TabPatches`   |
/// | `"5"`     | false  | false          | `TabSettings`  |
/// | `"Escape"`| false  | false          | `Cancel`       |
/// | any       | any    | true           | `None`         |
/// | any       | true   | any            | `None`         |
/// | anything else | false | false         | `None`         |
///
/// Rules behind the table:
///
/// * While a text field is focused, digits are typing, not tab
///   shortcuts, and `Escape` is left to the text field (e.g. to abort
///   editing) instead of cancelling the whole operation — so every
///   key maps to [`UiAction::None`] when `text_focused` is true.
/// * Ctrl-modified presses are never bare shortcuts in this table
///   (`Ctrl+1`..`Ctrl+4`, `Ctrl+Escape`, `Ctrl+Shift+P`, … all yield
///   `None`), so the launcher does not hijack Ctrl combinations that
///   the OS, toolkit, or a later shortcut set may own. Shift is not
///   an input to this mapping; a Ctrl+Shift press arrives with
///   `ctrl == true` and is therefore `None` here.
/// * `Escape` maps to [`UiAction::Cancel`] only when it is not
///   Ctrl-modified and no text field is focused.
/// * Focus traversal (the physical Tab key) is left to the toolkit
///   and is intentionally not mapped here.
pub fn action_for_key(key: &str, ctrl: bool, text_focused: bool) -> UiAction {
    if text_focused || ctrl {
        return UiAction::None;
    }
    match key {
        "1" => UiAction::TabOverview,
        "2" => UiAction::TabPrepare,
        "3" => UiAction::TabVerify,
        "4" => UiAction::TabPatches,
        "5" => UiAction::TabSettings,
        "Escape" => UiAction::Cancel,
        _ => UiAction::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-12,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn luminance_black_is_zero_white_is_one() {
        assert_close(relative_luminance([0, 0, 0]), 0.0);
        assert_close(relative_luminance(WHITE), 1.0);
    }

    #[test]
    fn ink_on_bg_passes_aaa() {
        assert!(
            contrast_ratio(INK, BG) >= 7.0,
            "{}",
            contrast_ratio(INK, BG)
        );
        assert!(passes_aaa_normal(INK, BG));
        assert!(passes_aa_normal(INK, BG));
    }

    #[test]
    fn muted_on_bg_passes_aa() {
        assert!(
            contrast_ratio(MUTED, BG) >= 4.5,
            "{}",
            contrast_ratio(MUTED, BG)
        );
        assert!(passes_aa_normal(MUTED, BG));
    }

    #[test]
    fn white_on_accent_passes_aa() {
        assert!(
            contrast_ratio(WHITE, ACCENT) >= 4.5,
            "{}",
            contrast_ratio(WHITE, ACCENT)
        );
        assert!(passes_aa_normal(WHITE, ACCENT));
    }

    #[test]
    fn contrast_ratio_is_symmetric_and_self_is_one() {
        assert_close(contrast_ratio(MUTED, BG), contrast_ratio(BG, MUTED));
        assert_close(contrast_ratio(INK, INK), 1.0);
    }

    #[test]
    fn plain_digits_map_to_tabs() {
        assert_eq!(action_for_key("1", false, false), UiAction::TabOverview);
        assert_eq!(action_for_key("2", false, false), UiAction::TabPrepare);
        assert_eq!(action_for_key("3", false, false), UiAction::TabVerify);
        assert_eq!(action_for_key("4", false, false), UiAction::TabPatches);
        assert_eq!(action_for_key("5", false, false), UiAction::TabSettings);
    }

    #[test]
    fn digits_are_suppressed_while_text_is_focused() {
        for key in ["1", "2", "3", "4", "5"] {
            assert_eq!(action_for_key(key, false, true), UiAction::None);
        }
    }

    #[test]
    fn escape_cancels_only_when_not_text_focused_and_not_ctrl() {
        assert_eq!(action_for_key("Escape", false, false), UiAction::Cancel);
        assert_eq!(action_for_key("Escape", false, true), UiAction::None);
        assert_eq!(action_for_key("Escape", true, false), UiAction::None);
        assert_eq!(action_for_key("Escape", true, true), UiAction::None);
    }

    #[test]
    fn ctrl_modified_digits_are_not_shortcuts() {
        for key in ["1", "2", "3", "4", "5"] {
            assert_eq!(action_for_key(key, true, false), UiAction::None);
        }
    }

    #[test]
    fn unmapped_keys_are_none() {
        assert_eq!(action_for_key("6", false, false), UiAction::None);
        assert_eq!(action_for_key("a", false, false), UiAction::None);
        assert_eq!(action_for_key("Tab", false, false), UiAction::None);
        assert_eq!(action_for_key("Enter", false, false), UiAction::None);
        assert_eq!(action_for_key("P", true, false), UiAction::None);
    }
}
