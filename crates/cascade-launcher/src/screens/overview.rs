use crate::app::LauncherState;
use crate::theme;
use eframe::egui;

pub fn draw(ui: &mut egui::Ui, state: &mut LauncherState) {
    ui.heading("Overview");
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(
            "Cascade prepares a local copy of your own Minecraft 1.8.9 files \
             and keeps it patched. Nothing is downloaded from Mojang by this app; \
             no game files are bundled with it.",
        )
        .color(theme::INK),
    );
    ui.add_space(12.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(egui::RichText::new("Detected installations").strong());
        if state.installations.is_empty() {
            ui.label(
                egui::RichText::new(
                    "No 1.8.9 installation found. Open Settings to point Cascade at one.",
                )
                .color(theme::DANGER),
            );
        } else {
            for inst in &state.installations {
                ui.label(format!(
                    "• {} — {}",
                    inst.display_name(),
                    inst.root.display()
                ));
            }
        }
    });
    ui.add_space(8.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(egui::RichText::new("Prepared assets").strong());
        ui.label(format!("Destination: {}", state.dest.display()));
        match &state.report {
            Some(r) => {
                ui.label(format!(
                    "Last prepare: {} files, {} bytes.",
                    r.files_copied, r.total_bytes
                ));
            }
            None => {
                ui.label("Not prepared in this session yet — open “Prepare assets”.");
            }
        }
    });
}
