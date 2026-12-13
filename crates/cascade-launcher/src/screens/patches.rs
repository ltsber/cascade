//! Patches screen (Agent 5).
//!
//! A patch is a local bundle folder holding a `patch.json` manifest plus a
//! `files/` payload. Checking a patch loads the manifest and plans it
//! against the prepared-assets destination; applying recomputes the plan
//! and writes files (replaced files are backed up), all synchronously.

use crate::app::LauncherState;
use crate::theme;
use eframe::egui;
use mc189_assets::patch::{apply_local_patch, load_manifest, plan_patch, PatchPlan};
use std::path::{Path, PathBuf};

/// Record a status line (shown on screen) and mirror it into the log.
fn set_status(state: &mut LauncherState, message: impl Into<String>) {
    let message = message.into();
    state.patch_status = message.clone();
    state.push_log(message);
}

/// Load the manifest from `patch_dir` and plan it against `state.dest`,
/// narrating each step into the log. The plan is deliberately not stored:
/// `LauncherState` has no plan field, so Apply recomputes it in one click.
fn load_and_plan(state: &mut LauncherState, patch_dir: &Path) -> Result<PatchPlan, String> {
    state.push_log(format!(
        "Loading patch manifest from {}...",
        patch_dir.display()
    ));
    let manifest = load_manifest(patch_dir).map_err(|e| {
        format!(
            "Error: could not load patch manifest from {}: {e}",
            patch_dir.display()
        )
    })?;
    state.push_log(format!(
        "Planning patch v{} against {}...",
        manifest.version,
        state.dest.display()
    ));
    plan_patch(&state.dest, &manifest)
        .map_err(|e| format!("Error: could not plan patch v{}: {e}", manifest.version))
}

pub fn draw(ui: &mut egui::Ui, state: &mut LauncherState) {
    ui.heading("Patches");
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(
            "A patch is a local bundle folder: a patch.json manifest (version plus per-file \
             hashes) and a files/ payload tree.",
        )
        .color(theme::INK),
    );
    ui.label(
        egui::RichText::new(
            "Checking compares the bundle with your prepared assets; applying writes only \
             changed files and backs up whatever it replaces.",
        )
        .color(theme::INK),
    );
    ui.add_space(12.0);

    let settings_patch = state.settings.patch_source.clone();

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(egui::RichText::new("Patch folder").strong());
        let mut s = state
            .patch_dir
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label("Folder:");
            let response = ui.add(
                egui::TextEdit::singleline(&mut s)
                    .desired_width(440.0)
                    .hint_text("/path/to/patch-bundle"),
            );
            if response.changed() {
                let trimmed = s.trim();
                state.patch_dir = if trimmed.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(trimmed))
                };
            }
        });
        match &settings_patch {
            Some(p) => {
                ui.label(
                    egui::RichText::new(format!("Settings patch source: {}", p.display()))
                        .color(theme::MUTED),
                );
                if ui
                    .add_enabled(!state.busy, egui::Button::new("Use selected from settings"))
                    .clicked()
                {
                    state.patch_dir = settings_patch.clone();
                    set_status(
                        state,
                        format!("Patch folder set from settings: {}", p.display()),
                    );
                }
            }
            None => {
                ui.label(
                    egui::RichText::new(
                        "No patch source selected in Settings — enter a patch folder above.",
                    )
                    .color(theme::MUTED),
                );
            }
        }
    });
    ui.add_space(8.0);

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(
            egui::RichText::new(format!("Destination: {}", state.dest.display()))
                .color(theme::MUTED),
        );
        ui.label(
            egui::RichText::new(format!(
                "Backups of replaced files go to {}/.patch-backup/<version>/.",
                state.dest.display()
            ))
            .color(theme::MUTED),
        );
        ui.add_space(4.0);

        let patch_dir = state.patch_dir.clone();
        let has_path = patch_dir
            .as_ref()
            .map(|p| !p.to_string_lossy().trim().is_empty())
            .unwrap_or(false);
        let enabled = !state.busy && has_path;

        ui.horizontal(|ui| {
            if ui
                .add_enabled(enabled, egui::Button::new("Check patch"))
                .clicked()
            {
                if let Some(dir) = &patch_dir {
                    match load_and_plan(state, dir) {
                        Ok(plan) => set_status(
                            state,
                            format!(
                                "Patch v{}: {} to write, {} up to date ({} files total).",
                                plan.manifest.version,
                                plan.to_write.len(),
                                plan.up_to_date.len(),
                                plan.manifest.files.len(),
                            ),
                        ),
                        Err(message) => set_status(state, message),
                    }
                }
            }
            if ui
                .add_enabled(enabled, egui::Button::new("Apply patch"))
                .clicked()
            {
                if let Some(dir) = &patch_dir {
                    match load_and_plan(state, dir) {
                        Ok(plan) => {
                            let version = plan.manifest.version.clone();
                            let to_write = plan.to_write.len();
                            let up_to_date = plan.up_to_date.len();
                            state.push_log(format!(
                                "Applying patch v{version}: {to_write} file(s) to write..."
                            ));
                            match apply_local_patch(dir, &state.dest, &plan) {
                                Ok(written) => {
                                    let backup = state.dest.join(".patch-backup").join(&version);
                                    set_status(
                                        state,
                                        format!(
                                            "Patch v{version} applied: {written} file(s) \
                                             written, {up_to_date} already up to date. \
                                             Backup: {}",
                                            backup.display()
                                        ),
                                    );
                                }
                                Err(e) => set_status(
                                    state,
                                    format!("Error: could not apply patch v{version}: {e}"),
                                ),
                            }
                        }
                        Err(message) => set_status(state, message),
                    }
                }
            }
        });
        if !has_path {
            ui.label(
                egui::RichText::new("Enter a patch folder above to enable Check and Apply.")
                    .color(theme::MUTED),
            );
        }
    });
    ui.add_space(8.0);

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(egui::RichText::new("Status").strong());
        let color = if state.patch_status.starts_with("Error:") {
            theme::DANGER
        } else {
            theme::INK
        };
        ui.label(egui::RichText::new(&state.patch_status).color(color));
    });
}
