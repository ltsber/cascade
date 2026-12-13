//! Patches screen (Agent 5 owns full implementation).
use crate::app::LauncherState;
use eframe::egui;

pub fn draw(ui: &mut egui::Ui, state: &mut LauncherState) {
    ui.heading("Patches");
    ui.add_space(6.0);
    ui.label("Agent 5: patch source, check, plan summary, apply with backup/rollback.");
    let _ = state;
}
