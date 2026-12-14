//! Settings screen.
use crate::app::LauncherState;
use crate::theme;
use eframe::egui;
use std::path::{Path, PathBuf};

/// Whether `text` already equals the lossy form of `path` (`""` for `None`).
///
/// For valid-UTF-8 paths `to_string_lossy` borrows, so this comparison
/// allocates nothing; it is the guard that lets the jar/root fields below
/// edit their persistent buffers in place instead of rebuilding an owned
/// `String` from the `PathBuf` every frame.
fn text_matches_path(text: &str, path: Option<&Path>) -> bool {
    match path {
        Some(path) => {
            let lossy = path.to_string_lossy();
            text == &*lossy
        }
        None => text.is_empty(),
    }
}

/// Owned lossy text for `path` (`""` for `None`); the original per-frame
/// rebuild, now only used when a buffer has diverged (see `path_text_edit`).
fn path_to_lossy_string(path: Option<&Path>) -> String {
    path.map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Trimmed field text -> `Some(PathBuf)`, blank text -> `None`.
///
/// Builds the `PathBuf` straight from the trimmed slice, without the
/// intermediate owned `String` the original `trim().to_owned()` made.
fn trimmed_non_empty_path(text: &str) -> Option<PathBuf> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

/// Single-line editor for an optional-path setting backed by a persistent
/// text buffer (`manual_jar_text` / `manual_root_text`).
///
/// Fast path: when the buffer already equals the setting's lossy path --
/// the steady state, and the state after every keystroke whose text needs
/// no trimming -- edit the buffer in place: no per-frame allocation, and
/// egui's cursor state (keyed by widget id, unchanged) applies to the
/// same string it was editing last frame.
///
/// Divergent path: when the buffer differs -- text typed on the Prepare
/// screen but not yet applied, or untrimmed text whose trimmed form was
/// stored -- rebuild an owned string from the setting exactly as the
/// original code did every frame, so the settings path stays
/// authoritative and the buffer is only overwritten on an actual edit
/// here (assigning the edited text, whitespace included).
fn path_text_edit(ui: &mut egui::Ui, buffer: &mut String, setting: &mut Option<PathBuf>) {
    if text_matches_path(buffer, setting.as_deref()) {
        if ui.text_edit_singleline(buffer).changed() {
            *setting = trimmed_non_empty_path(buffer);
        }
    } else {
        let mut text = path_to_lossy_string(setting.as_deref());
        if ui.text_edit_singleline(&mut text).changed() {
            *setting = trimmed_non_empty_path(&text);
            *buffer = text;
        }
    }
}

pub fn draw(ui: &mut egui::Ui, state: &mut LauncherState) {
    // Computed once per frame (was once at the bottom plus once more
    // inside each click handler below).
    let settings_path = crate::settings::settings_path();
    ui.heading("Settings");
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(
            "Overrides are kept in memory until you save them. Empty manual paths fall back to auto-detection.",
        )
        .color(theme::MUTED),
    );
    ui.add_space(12.0);

    ui.label(egui::RichText::new("Manual Minecraft JAR path").strong());
    path_text_edit(
        ui,
        &mut state.manual_jar_text,
        &mut state.settings.jar_override,
    );
    ui.label(
        egui::RichText::new("Auto-detected when empty. Takes precedence over install folder.")
            .color(theme::MUTED),
    );
    ui.add_space(8.0);

    ui.label(egui::RichText::new("Install folder override").strong());
    path_text_edit(
        ui,
        &mut state.manual_root_text,
        &mut state.settings.install_override,
    );
    ui.label(egui::RichText::new("Auto-detected when empty.").color(theme::MUTED));
    ui.add_space(8.0);

    ui.label(egui::RichText::new("Prepared assets destination").strong());
    let mut dest_text = state.settings.dest.to_string_lossy().into_owned();
    if ui.text_edit_singleline(&mut dest_text).changed() {
        let trimmed = dest_text.trim();
        if !trimmed.is_empty() {
            let path = PathBuf::from(trimmed);
            state.settings.dest = path.clone();
            state.dest = path;
        }
    }
    ui.add_space(8.0);

    ui.label(egui::RichText::new("Patch source folder").strong());
    let mut patch_text = state
        .settings
        .patch_source
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    if ui.text_edit_singleline(&mut patch_text).changed() {
        let value = trimmed_non_empty_path(&patch_text);
        state.settings.patch_source = value.clone();
        state.patch_dir = value;
    }
    ui.label(
        egui::RichText::new("Leave empty when no patch source is configured.").color(theme::MUTED),
    );
    ui.add_space(12.0);

    ui.horizontal(|ui| {
        if ui.button("Save settings").clicked() {
            match crate::settings::save_settings(&state.settings) {
                Ok(()) => state.push_log(format!("Settings saved to {}", settings_path.display())),
                Err(e) => state.push_log(format!("Failed to save settings: {e}")),
            }
        }
        if ui.button("Reload from disk").clicked() {
            let loaded = crate::settings::load_settings();
            state.manual_jar_text = loaded
                .jar_override
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            state.manual_root_text = loaded
                .install_override
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            state.dest = loaded.dest.clone();
            state.patch_dir = loaded.patch_source.clone();
            state.settings = loaded;
            state.push_log(format!(
                "Settings reloaded from {}",
                settings_path.display()
            ));
        }
        if ui.button("Reset manual overrides").clicked() {
            state.settings.jar_override = None;
            state.settings.install_override = None;
            state.manual_jar_text.clear();
            state.manual_root_text.clear();
            state.installations = mc189_assets::detect_with_overrides(None, None);
            state.selected = 0;
            state.push_log("Manual overrides cleared. Installations re-detected.");
        }
    });
    ui.add_space(12.0);

    ui.label(
        egui::RichText::new(format!("Settings file: {}", settings_path.display()))
            .color(theme::MUTED),
    );
    ui.add_space(4.0);
    if ui.button("Open settings folder").clicked() {
        match settings_path.parent() {
            Some(parent) => {
                if let Err(e) = crate::platform::open_folder(parent) {
                    state.push_log(format!("Failed to open settings folder: {e}"));
                }
            }
            None => state.push_log("Settings file has no parent folder."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_matches_path_compares_lossy_form() {
        let path = Path::new("/a/b");
        assert!(text_matches_path("/a/b", Some(path)));
        assert!(!text_matches_path("/a/b ", Some(path)));
        assert!(!text_matches_path("", Some(path)));
        assert!(text_matches_path("", None));
        assert!(!text_matches_path("x", None));
    }

    #[test]
    fn trimmed_non_empty_path_trims_and_empties_to_none() {
        assert_eq!(
            trimmed_non_empty_path("  /a/b  "),
            Some(PathBuf::from("/a/b"))
        );
        assert_eq!(trimmed_non_empty_path(""), None);
        assert_eq!(trimmed_non_empty_path("   "), None);
    }

    #[test]
    fn path_to_lossy_string_handles_none_and_some() {
        assert_eq!(path_to_lossy_string(None), "");
        assert_eq!(path_to_lossy_string(Some(Path::new("/a"))), "/a");
    }
}
