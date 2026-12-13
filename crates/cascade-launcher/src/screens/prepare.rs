//! Prepare-assets screen (Agent 4 owns full implementation).
use crate::app::CascadeApp;
use eframe::egui;

pub fn draw(ui: &mut egui::Ui, app: &mut CascadeApp) {
    ui.heading("Prepare assets");
    ui.add_space(6.0);
    ui.label(
        "Agent 4: install picker, destination, dry-run toggle, Prepare/Cancel, progress + log.",
    );
    let _ = app;
}
