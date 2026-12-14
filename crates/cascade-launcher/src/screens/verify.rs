//! Verify-prepared-assets screen (Agent 11).
//!
//! Starts a dry scan via `crate::worker::spawn_verify` (which runs
//! `mc189_assets::verify_prepared` on the `cascade-verify` thread)
//! against the selected installation and the prepared destination,
//! then polls the handle once per frame. Nothing is copied or changed
//! by a verify run, and the UI thread no longer blocks on hashing the
//! prepared tree.
//!
//! The in-flight handle lives in `LauncherState::verify_worker` and is
//! polled from `app.rs::update` every frame (regardless of tab), so a
//! finished result lands even while another screen is shown.
//!
//! Cancellation is advisory: `verify_prepared` has no progress/cancel
//! callback, so Cancel sets the handle's flag and drops the handle;
//! the detached read-only scan runs to completion but its result is
//! discarded (see `worker::spawn_verify`).
//!
//! The per-frame `MANIFEST.txt` stat and the <=20 result-line
//! `format!`s are retained: caching them would need a state field,
//! and egui re-lays-out the same text every frame regardless.

use crate::app::LauncherState;
use crate::theme;
use crate::worker::spawn_verify;
use eframe::egui;
use mc189_assets::PrepareReport;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Apply a finished verify result to state, exactly as the old
/// synchronous call did: `Ok` sets `patch_status` ("Verify OK: …" /
/// "Verify found problems: …"), logs the summary/detail lines, and is
/// the only path that sets `state.report`; `Err` sets
/// `patch_status = "Verify failed: …"` and logs it, leaving any
/// previous report untouched (the `Verify`-prefix gate at the bottom
/// of `draw` keeps a stale report from being shown for a failure).
pub(crate) fn apply_verify_result(
    state: &mut LauncherState,
    result: Result<PrepareReport, String>,
) {
    match result {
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

/// Advisory cancel: set the flag and drop the handle/receiver. The
/// detached verify thread runs its read-only scan to completion and
/// its send then fails silently (see `worker::spawn_verify`); there
/// is no result to roll back. `patch_status` is set so the stale
/// previous result is not presented as this run's outcome — the
/// `Verify`-prefix gate below shows the label but, unlike
/// "Verify OK"/"Verify found", does not redisplay `state.report`.
fn cancel_verify(state: &mut LauncherState) {
    let cancelled = match state.verify_worker.take() {
        Some(handle) => {
            handle.cancel.store(true, Ordering::Relaxed);
            true
        }
        None => false,
    };
    if cancelled {
        state.patch_status = "Verify cancelled".to_string();
        state.push_log(
            "Verify cancelled: background scan detached and will run to \
             completion without updating the UI.",
        );
    }
}

pub fn draw(ui: &mut egui::Ui, state: &mut LauncherState) {
    // A finished verify is applied by app.rs::poll_verify_worker before
    // this frame renders, regardless of the visible tab.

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
    let verify_running = state.verify_worker.is_some();
    if verify_running {
        // `app.rs` only auto-repaints while prepare is busy; keep
        // polling the verify handle at the same cadence while this
        // screen is shown (and the run is still in flight).
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
    let can_verify = !state.busy && !verify_running && has_installation && manifest_present;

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
        if let Some(install) = state.selected_installation() {
            let handle = spawn_verify(state.dest.clone(), install.clone());
            state.verify_worker = Some(handle);
            // Poll on the next frame even if egui would otherwise idle.
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
    if verify_running {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(egui::RichText::new("Verifying prepared assets…").color(theme::MUTED));
            if ui.button("Cancel").clicked() {
                cancel_verify(state);
            }
        });
    }
    if !can_verify && !verify_running {
        let reason = if state.busy {
            "Wait for the current operation to finish."
        } else if !has_installation {
            "No installation selected — detect or choose one in Settings."
        } else {
            "No MANIFEST.txt at the destination yet — run Prepare assets first."
        };
        ui.label(egui::RichText::new(reason).color(theme::MUTED));
    }

    let patch_status = &state.patch_status;
    if patch_status.starts_with("Verify") {
        ui.add_space(12.0);
        let is_ok = patch_status.starts_with("Verify OK");
        let verified = is_ok || patch_status.starts_with("Verify found");
        let color = if is_ok { theme::OK } else { theme::DANGER };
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
                let missing_count = report.missing.len();
                let mismatch_count = report.hash_mismatches.len();
                if missing_count == 0 && mismatch_count == 0 {
                    ui.label(
                        egui::RichText::new("All prepared files are present and hashes match.")
                            .color(theme::OK),
                    );
                }
                if missing_count > 0 {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!("Missing ({missing_count}):"))
                            .strong()
                            .color(theme::DANGER),
                    );
                    for missing in report.missing.iter().take(10) {
                        ui.label(egui::RichText::new(format!("• {missing}")).color(theme::DANGER));
                    }
                    if missing_count > 10 {
                        ui.label(
                            egui::RichText::new(format!("... and {} more", missing_count - 10))
                                .color(theme::MUTED),
                        );
                    }
                }
                if mismatch_count > 0 {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!("Hash mismatches ({mismatch_count}):"))
                            .strong()
                            .color(theme::DANGER),
                    );
                    for mismatch in report.hash_mismatches.iter().take(10) {
                        ui.label(egui::RichText::new(format!("• {mismatch}")).color(theme::DANGER));
                    }
                    if mismatch_count > 10 {
                        ui.label(
                            egui::RichText::new(format!("... and {} more", mismatch_count - 10))
                                .color(theme::MUTED),
                        );
                    }
                }
            }
        }
    }
}
