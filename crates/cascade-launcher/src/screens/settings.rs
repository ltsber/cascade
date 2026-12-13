//! Settings screen (Agent 6 owns full implementation).
use crate::app::LauncherState;
use eframe::egui;

pub fn draw(ui: &mut egui::Ui, state: &mut LauncherState) {
    ui.heading("Settings");
    ui.add_space(6.0);
    ui.label("Agent 6: installation override, destination, patch source, save/load.");
    let _ = state;
}
