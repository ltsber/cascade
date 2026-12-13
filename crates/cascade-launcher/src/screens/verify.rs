//! Verify-prepared-assets screen (Agent 11).
//!
//! Runs a synchronous dry scan via `mc189_assets::verify_prepared`
//! against the selected installation and the prepared destination.
//! Nothing is copied or changed by a verify run.

use crate::app::LauncherState;
use crate::theme;
use eframe::egui;

pub fn draw(ui: &mut egui::Ui, state: &mut LauncherState) {
    ui.heading("Verify prepared assets");
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(
            "Verify checks the prepared destination against your selected installation: \
             every client-JAR entry and asset-index object should be present on disk.",
        )
        .color(theme::MUTED),
    );
    ui.label(
        egui::RichText::new(
            "Where the index lists a hash, the file is re-hashed and compared; \
             missing files and hash mismatches are reported. Nothing is copied or changed.",
        )
        .color(theme::MUTED),
    );
    ui.add_space(12.0);

    let manifest_path = state.dest.join("MANIFEST.txt");
    let manifest_present = manifest_path.is_file();
    let has_installation = state.selected_installation().is_some();
    let can_verify = !state.busy && has_installation && manifest_present;

    ui.label(egui::RichText::new("Prepared destination").strong());
    ui.label(format!("Destination: {}", state.dest.display()));
    ui.label(
        egui::RichText::new(format!("Expected manifest: {}", manifest_path.display()))
            .color(theme::MUTED),
    );
    if manifest_present {
        ui.label(egui::RichText::new("MANIFEST.txt found.").color(theme::OK));
    } else {
        ui.label(
            egui::RichText::new("MANIFEST.txt not found — run Prepare assets first.")
                .color(theme::DANGER),
        );
    }
    ui.add_space(6.0);
    if ui.button("Open folder").clicked() {
        if let Err(e) = crate::platform::open_folder(&state.dest) {
            let msg = format!("Could not open folder {}: {e}", state.dest.display());
            state.patch_status = msg.clone();
            state.push_log(msg);
        }
    }
    ui.add_space(12.0);

    if ui
        .add_enabled(can_verify, egui::Button::new("Verify prepared assets"))
        .clicked()
    {
        if let Some(install) = state.selected_installation().cloned() {
            match mc189_assets::verify_prepared(&state.dest, &install) {
                Ok(report) => {
                    // verify_prepared reuses PrepareReport for the dry scan:
                    // files_copied counts the files found present in dest.
                    let present = report.files_copied;
                    let missing_count = report.missing.len();
                    let mismatch_count = report.hash_mismatches.len();
                    let total_bytes = report.total_bytes;
                    let dest_display = report.dest.display().to_string();

                    state.patch_status = if missing_count == 0 && mismatch_count == 0 {
                        format!(
                            "Verify OK: {present} files present, 0 missing, \
                             0 hash mismatches, {total_bytes} bytes."
                        )
                    } else {
                        format!(
                            "Verify found problems: {present} files present, \
                             {missing_count} missing, {mismatch_count} hash mismatches, \
                             {total_bytes} bytes."
                        )
                    };
                    state.push_log(format!(
                        "Verify: {present} files present, {total_bytes} bytes at {dest_display}"
                    ));
                    state.push_log(format!(
                        "Verify: {missing_count} missing, {mismatch_count} hash mismatches."
                    ));
                    for missing in report.missing.iter().take(10) {
                        state.push_log(format!("Verify missing: {missing}"));
                    }
                    if missing_count > 10 {
                        state.push_log(format!(
                            "Verify missing: ... and {} more",
                            missing_count - 10
                        ));
                    }
                    for mismatch in report.hash_mismatches.iter().take(10) {
                        state.push_log(format!("Verify hash mismatch: {mismatch}"));
                    }
                    if mismatch_count > 10 {
                        state.push_log(format!(
                            "Verify hash mismatch: ... and {} more",
                            mismatch_count - 10
                        ));
                    }
                    if missing_count == 0 && mismatch_count == 0 {
                        state.push_log("Verify: all prepared files present and hashes match.");
                    }
                    state.report = Some(report);
                }
                Err(e) => {
                    let msg = format!("Verify failed: {e}");
                    state.patch_status = msg.clone();
                    state.push_log(msg);
                }
            }
        }
    }
    if !can_verify {
        let reason = if state.busy {
            "Wait for the current operation to finish."
        } else if !has_installation {
            "No installation selected — detect or choose one in Settings."
        } else {
            "No MANIFEST.txt at the destination yet — run Prepare assets first."
        };
        ui.label(egui::RichText::new(reason).color(theme::MUTED));
    }

    let verified = state.patch_status.starts_with("Verify OK")
        || state.patch_status.starts_with("Verify found");
    if state.patch_status.starts_with("Verify") {
        ui.add_space(12.0);
        let color = if state.patch_status.starts_with("Verify OK") {
            theme::OK
        } else {
            theme::DANGER
        };
        ui.label(
            egui::RichText::new(&state.patch_status)
                .strong()
                .color(color),
        );

        // state.report holds the last verify outcome (set together with
        // patch_status above); the prefix gate keeps a plain prepare
        // report from being presented as a verify result.
        if verified {
            if let Some(report) = &state.report {
                if report.missing.is_empty() && report.hash_mismatches.is_empty() {
                    ui.label(
                        egui::RichText::new("All prepared files are present and hashes match.")
                            .color(theme::OK),
                    );
                }
                if !report.missing.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!("Missing ({}):", report.missing.len()))
                            .strong()
                            .color(theme::DANGER),
                    );
                    for missing in report.missing.iter().take(10) {
                        ui.label(egui::RichText::new(format!("• {missing}")).color(theme::DANGER));
                    }
                    if report.missing.len() > 10 {
                        ui.label(
                            egui::RichText::new(format!(
                                "... and {} more",
                                report.missing.len() - 10
                            ))
                            .color(theme::MUTED),
                        );
                    }
                }
                if !report.hash_mismatches.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "Hash mismatches ({}):",
                            report.hash_mismatches.len()
                        ))
                        .strong()
                        .color(theme::DANGER),
                    );
                    for mismatch in report.hash_mismatches.iter().take(10) {
                        ui.label(egui::RichText::new(format!("• {mismatch}")).color(theme::DANGER));
                    }
                    if report.hash_mismatches.len() > 10 {
                        ui.label(
                            egui::RichText::new(format!(
                                "... and {} more",
                                report.hash_mismatches.len() - 10
                            ))
                            .color(theme::MUTED),
                        );
                    }
                }
            }
        }
    }
}
