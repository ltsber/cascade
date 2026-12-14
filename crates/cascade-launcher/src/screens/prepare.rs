//! Prepare-assets screen: installation picker, manual JAR finder,
//! destination + dry-run, Prepare/Cancel, progress, report summary and log.
use crate::app::CascadeApp;
use crate::theme;
use eframe::egui;
use mc189_assets::PrepareOptions;
use std::path::PathBuf;

/// Trimmed text field -> `Some(PathBuf)`, empty text -> `None`.
fn non_empty_path(text: &str) -> Option<PathBuf> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

/// Re-detect installations from the given overrides, replace the picker
/// list, persist the overrides in settings, and log the outcome.
/// Failure lines are tinted danger-red when the log is rendered.
fn refresh_installations(
    app: &mut CascadeApp,
    root_opt: Option<PathBuf>,
    jar_opt: Option<PathBuf>,
    source: &str,
) {
    let found = mc189_assets::detect_with_overrides(root_opt.as_deref(), jar_opt.as_deref());
    let count = found.len();
    app.state.installations = found;
    app.state.selected = 0;
    app.state.settings.install_override = root_opt;
    app.state.settings.jar_override = jar_opt;
    if let Err(e) = crate::settings::save_settings(&app.state.settings) {
        app.state
            .push_log(format!("{source}: could not save settings: {e}"));
    }
    if count > 0 {
        app.state
            .push_log(format!("{source}: found {count} installation(s)."));
    } else {
        app.state.push_log(format!(
            "{source}: no installation found for the given paths."
        ));
    }
}

fn log_color(line: &str) -> egui::Color32 {
    if line.contains("no installation found")
        || line.contains("could not")
        || line.contains("Failed")
    {
        theme::DANGER
    } else {
        theme::INK
    }
}

pub fn draw(ui: &mut egui::Ui, app: &mut CascadeApp) {
    let busy = app.worker_busy() || app.state.busy;

    ui.heading("Prepare assets");
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(
            "Copy assets from a detected installation into the destination folder. \
             Nothing is downloaded; only files you already own are copied.",
        )
        .color(theme::MUTED),
    );
    ui.add_space(12.0);

    // --- Installation picker -------------------------------------------------
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(
            egui::RichText::new("Installation")
                .strong()
                .color(theme::INK),
        );
        ui.add_space(4.0);
        if app.state.installations.is_empty() {
            ui.label(
                egui::RichText::new(
                    "No installation found. Use the manual finder below to point \
                     Cascade at your Minecraft 1.8.9 client JAR or install folder.",
                )
                .color(theme::DANGER),
            );
        } else {
            let count = app.state.installations.len();
            for idx in 0..count {
                let (name, root, jar) = {
                    let inst = &app.state.installations[idx];
                    (
                        inst.display_name(),
                        inst.root.display().to_string(),
                        inst.client_jar.display().to_string(),
                    )
                };
                ui.radio_value(
                    &mut app.state.selected,
                    idx,
                    egui::RichText::new(name).color(theme::INK),
                );
                ui.indent(format!("installation-{idx}"), |ui| {
                    ui.label(
                        egui::RichText::new(format!("Root: {root}"))
                            .small()
                            .monospace()
                            .color(theme::MUTED),
                    );
                    ui.label(
                        egui::RichText::new(format!("JAR: {jar}"))
                            .small()
                            .monospace()
                            .color(theme::MUTED),
                    );
                });
                ui.add_space(2.0);
            }
        }
    });
    ui.add_space(12.0);

    // --- Manual finder -------------------------------------------------------
    let mut use_clicked = false;
    let mut auto_clicked = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(
            egui::RichText::new("Manual finder")
                .strong()
                .color(theme::INK),
        );
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(
                "If auto-detect found nothing, point Cascade at your client JAR \
                 (or its install folder) by hand.",
            )
            .color(theme::MUTED),
        );
        ui.add_space(6.0);
        ui.label("Minecraft client JAR file path");
        ui.add_enabled(
            !busy,
            egui::TextEdit::singleline(&mut app.state.manual_jar_text)
                .hint_text(".../minecraft-1.8.9-client.jar or .../1.8.9.jar")
                .desired_width(ui.available_width()),
        );
        ui.add_space(6.0);
        ui.label("Install folder path (optional)");
        ui.add_enabled(
            !busy,
            egui::TextEdit::singleline(&mut app.state.manual_root_text)
                .hint_text("Optional, e.g. /home/you/.minecraft")
                .desired_width(ui.available_width()),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!busy, egui::Button::new("Use these paths"))
                .clicked()
            {
                use_clicked = true;
            }
            if ui
                .add_enabled(!busy, egui::Button::new("Auto-detect again"))
                .clicked()
            {
                auto_clicked = true;
            }
        });
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(
                "The JAR path wins when both are set; the install folder is used \
                 to locate assets/indexes/1.8.json.",
            )
            .small()
            .color(theme::MUTED),
        );
    });
    if use_clicked {
        let jar_opt = non_empty_path(&app.state.manual_jar_text);
        let root_opt = non_empty_path(&app.state.manual_root_text);
        refresh_installations(app, root_opt, jar_opt, "Manual finder");
    } else if auto_clicked {
        app.state.manual_jar_text.clear();
        app.state.manual_root_text.clear();
        refresh_installations(app, None, None, "Auto-detect");
    }
    ui.add_space(12.0);

    // --- Destination, dry-run, Prepare/Cancel --------------------------------
    let mut prepare_clicked = false;
    let mut cancel_clicked = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(
            egui::RichText::new("Destination")
                .strong()
                .color(theme::INK),
        );
        ui.add_space(4.0);
        ui.label("Destination folder");
        // Temp String each frame: the text edit owns this copy, edits are
        // committed back into state.dest (and settings.dest) on change.
        let mut dest_text = app.state.dest.to_string_lossy().into_owned();
        let dest_response = ui.add_enabled(
            !busy,
            egui::TextEdit::singleline(&mut dest_text)
                .hint_text("local-assets/vanilla-1.8.9")
                .desired_width(ui.available_width()),
        );
        if dest_response.changed() {
            let trimmed = dest_text.trim();
            if !trimmed.is_empty() {
                app.state.dest = PathBuf::from(trimmed);
                app.state.settings.dest = app.state.dest.clone();
            }
        }
        ui.add_space(4.0);
        ui.add_enabled(
            !busy,
            egui::Checkbox::new(
                &mut app.state.dry_run,
                "Dry run (report only, copy nothing)",
            ),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let has_installation = app.state.selected_installation().is_some();
            let prepare_button =
                egui::Button::new(theme::primary_text("Prepare assets")).fill(theme::ACCENT);
            if ui
                .add_enabled(!busy && has_installation, prepare_button)
                .clicked()
            {
                prepare_clicked = true;
            }
            if busy
                && ui
                    .button(egui::RichText::new("Cancel").color(theme::DANGER))
                    .clicked()
            {
                cancel_clicked = true;
            }
        });
    });
    if prepare_clicked {
        if let Some(inst) = app.state.selected_installation().cloned() {
            let opts = PrepareOptions {
                dest: app.state.dest.clone(),
                dry_run: app.state.dry_run,
                verify_hashes: true,
            };
            app.state.report = None;
            app.state.progress = 0.0;
            app.state.progress_text = String::new();
            app.state.push_log(format!(
                "Preparing from {} -> {}{}",
                inst.display_name(),
                opts.dest.display(),
                if opts.dry_run { " (dry run)" } else { "" }
            ));
            let handle = crate::worker::spawn_prepare(inst, opts);
            app.set_worker(handle);
        }
    }
    if cancel_clicked {
        app.cancel_worker();
    }

    // --- Progress ------------------------------------------------------------
    if busy {
        ui.add_space(10.0);
        ui.add(
            egui::ProgressBar::new(app.state.progress.clamp(0.0, 1.0))
                .fill(theme::ACCENT)
                .animate(true)
                .desired_width(ui.available_width()),
        );
        if !app.state.progress_text.is_empty() {
            ui.label(egui::RichText::new(app.state.progress_text.as_str()).color(theme::MUTED));
        }
    }

    // --- Report summary ------------------------------------------------------
    let report_summary = app.state.report.as_ref().map(|r| {
        (
            r.files_copied,
            r.total_bytes,
            r.missing.len(),
            r.hash_mismatches.len(),
            r.manifest_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "none".to_string()),
            r.dry_run,
        )
    });
    if let Some((files, bytes, missing, mismatches, manifest, dry_run)) = report_summary {
        ui.add_space(12.0);
        let mut open_clicked = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(
                egui::RichText::new("Last prepare")
                    .strong()
                    .color(theme::INK),
            );
            ui.add_space(4.0);
            ui.label(format!("Files: {files}"));
            ui.label(format!("Bytes: {bytes}"));
            ui.label(format!("Missing: {missing}"));
            ui.label(format!("Hash mismatches: {mismatches}"));
            ui.label(format!("Manifest: {manifest}"));
            if dry_run {
                ui.label(egui::RichText::new("Dry run: nothing was copied.").color(theme::MUTED));
            }
            ui.add_space(4.0);
            if ui.button("Open destination folder").clicked() {
                open_clicked = true;
            }
        });
        if open_clicked {
            if let Err(e) = crate::platform::open_folder(&app.state.dest) {
                app.state.push_log(format!(
                    "Could not open destination folder {}: {e}",
                    app.state.dest.display()
                ));
            }
        }
    }

    // --- Log -----------------------------------------------------------------
    ui.add_space(12.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(egui::RichText::new("Log").strong().color(theme::INK));
        ui.add_space(4.0);
        // Plain layout for every line (cap 500 in push_log): log lines
        // routinely wrap (long paths, hash-mismatch entries), and
        // ScrollArea::show_rows' fixed row height would misplace/clip
        // wrapped rows and misreport scroll height (R11 review: revert).
        egui::ScrollArea::vertical()
            .max_height(160.0)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                if app.state.log.is_empty() {
                    ui.label(egui::RichText::new("No log yet.").color(theme::MUTED));
                } else {
                    for line in &app.state.log {
                        ui.label(
                            egui::RichText::new(line.as_str())
                                .monospace()
                                .color(log_color(line)),
                        );
                    }
                }
            });
    });
}
