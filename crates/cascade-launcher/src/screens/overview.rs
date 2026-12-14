use crate::app::LauncherState;
use crate::theme;
use eframe::egui;

pub fn draw(ui: &mut egui::Ui, state: &mut LauncherState) {
    ui.heading("Overview");
    ui.add_space(6.0);
    ui.label(
        "Cascade prepares a local copy of your own Minecraft 1.8.9 files \
         and keeps it patched. Nothing is downloaded from Mojang by this app; \
         no game files are bundled with it.",
    );
    ui.add_space(12.0);

    // `Frame` is `Copy` in egui 0.29; build once, show for both cards.
    let card = theme::card_frame();
    card.show(ui, |ui| {
        theme::section_heading(ui, "Detected installations");
        if state.installations.is_empty() {
            ui.label(
                egui::RichText::new(
                    "No 1.8.9 installation found. Open Prepare assets or Settings to point Cascade at one manually.",
                )
                .color(theme::DANGER),
            );
        } else {
            for inst in &state.installations {
                ui.label(format!("• {} — {}", inst.display_name(), inst.root.display()));
                ui.label(theme::muted_text(format!("JAR: {}", inst.client_jar.display())));
            }
        }
    });

    ui.add_space(8.0);
    let mut open_clicked = false;
    let mut reveal_clicked = false;
    card.show(ui, |ui| {
        theme::section_heading(ui, "Prepared assets");
        ui.label(theme::muted_text(format!(
            "Destination: {}",
            state.dest.display()
        )));
        match &state.report {
            Some(r) => {
                ui.label(format!(
                    "Last prepare: {} files, {} bytes.",
                    r.files_copied, r.total_bytes
                ));
                if let Some(manifest) = &r.manifest_path {
                    ui.label(theme::muted_text(format!(
                        "Manifest: {}",
                        manifest.display()
                    )));
                }
            }
            None => {
                ui.label("Not prepared in this session yet — open “Prepare assets”.");
            }
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Open prepared folder").clicked() {
                open_clicked = true;
            }
            if ui.button("Reveal in file manager").clicked() {
                reveal_clicked = true;
            }
        });
    });
    if open_clicked {
        if let Err(e) = crate::platform::open_folder(&state.dest) {
            state.push_log(format!("Could not open folder: {e}"));
        }
    }
    if reveal_clicked {
        if let Err(e) = crate::platform::reveal_in_file_manager(&state.dest) {
            state.push_log(format!("Could not reveal folder: {e}"));
        }
    }
}
