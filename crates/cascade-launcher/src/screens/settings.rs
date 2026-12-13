//! Settings screen.
use crate::app::LauncherState;
use crate::theme;
use eframe::egui;
use std::path::PathBuf;

pub fn draw(ui: &mut egui::Ui, state: &mut LauncherState) {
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
    let mut jar_text = state
        .settings
        .jar_override
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    if ui.text_edit_singleline(&mut jar_text).changed() {
        let trimmed = jar_text.trim().to_owned();
        state.settings.jar_override = if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        };
        state.manual_jar_text = jar_text;
    }
    ui.label(
        egui::RichText::new("Auto-detected when empty. Takes precedence over install folder.")
            .color(theme::MUTED),
    );
    ui.add_space(8.0);

    ui.label(egui::RichText::new("Install folder override").strong());
    let mut root_text = state
        .settings
        .install_override
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    if ui.text_edit_singleline(&mut root_text).changed() {
        let trimmed = root_text.trim().to_owned();
        state.settings.install_override = if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        };
        state.manual_root_text = root_text;
    }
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
        let trimmed = patch_text.trim().to_owned();
        let value = if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        };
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
                Ok(()) => state.push_log(format!(
                    "Settings saved to {}",
                    crate::settings::settings_path().display()
                )),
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
                crate::settings::settings_path().display()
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

    let settings_path = crate::settings::settings_path();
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
