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
use std::borrow::Cow;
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

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(egui::RichText::new("Patch folder").strong());
        // `Cow` text buffer: for a valid-UTF-8 path this borrows the path's
        // bytes, so an idle frame allocates no String. egui's `TextBuffer`
        // impl for `Cow<str>` materializes an owned string only if the
        // user actually edits the field.
        let mut s: Cow<'_, str> = state
            .patch_dir
            .as_ref()
            .map(|p| p.to_string_lossy())
            .unwrap_or_default();
        // Defer the write-back until after `ui.horizontal` returns: the
        // closure captures `s` (borrowed from `state.patch_dir`), so
        // assigning `state.patch_dir` inside it would not compile.
        let mut folder_changed = false;
        ui.horizontal(|ui| {
            ui.label("Folder:");
            let response = ui.add(
                egui::TextEdit::singleline(&mut s)
                    .desired_width(440.0)
                    .hint_text("/path/to/patch-bundle"),
            );
            folder_changed = response.changed();
        });
        if folder_changed {
            // Copy into an owned PathBuf first so the borrow of
            // `state.patch_dir` (via `s`) has ended before assignment.
            let new_dir = {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(trimmed))
                }
            };
            state.patch_dir = new_dir;
        }
        // Borrow in place instead of cloning `patch_source` every frame;
        // the path is cloned only inside the click branch below.
        match &state.settings.patch_source {
            Some(p) => {
                ui.label(
                    egui::RichText::new(format!("Settings patch source: {}", p.display()))
                        .color(theme::MUTED),
                );
                if ui
                    .add_enabled(!state.busy, egui::Button::new("Use selected from settings"))
                    .clicked()
                {
                    // Build the (owned) message first so the borrow of
                    // `settings.patch_source` ends before `set_status`
                    // takes `&mut state`.
                    let message = format!("Patch folder set from settings: {}", p.display());
                    state.patch_dir = state.settings.patch_source.clone();
                    set_status(state, message);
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

        // Borrow in place; `to_str()` is the zero-allocation fast path and
        // the lossy conversion runs only for non-UTF-8 paths, matching the
        // previous `to_string_lossy().trim()` emptiness check exactly.
        let has_path = state.patch_dir.as_ref().is_some_and(|p| match p.to_str() {
            Some(s) => !s.trim().is_empty(),
            None => !p.to_string_lossy().trim().is_empty(),
        });
        let enabled = !state.busy && has_path;

        // `patch_dir` is cloned only inside a click branch (next to the
        // load/plan/apply I/O it feeds) instead of on every idle frame.
        ui.horizontal(|ui| {
            if ui
                .add_enabled(enabled, egui::Button::new("Check patch"))
                .clicked()
            {
                if let Some(dir) = state.patch_dir.clone() {
                    match load_and_plan(state, &dir) {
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
                if let Some(dir) = state.patch_dir.clone() {
                    match load_and_plan(state, &dir) {
                        Ok(plan) => {
                            let version = plan.manifest.version.clone();
                            let to_write = plan.to_write.len();
                            let up_to_date = plan.up_to_date.len();
                            state.push_log(format!(
                                "Applying patch v{version}: {to_write} file(s) to write..."
                            ));
                            match apply_local_patch(&dir, &state.dest, &plan) {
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
