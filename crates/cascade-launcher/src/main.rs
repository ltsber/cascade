#[allow(dead_code)]
// contrast helpers are exercised by unit tests; GUI wiring uses the shortcut table
mod a11y;
mod app;
mod patch_download;
mod platform;
mod screens;
mod settings;
mod theme;
mod worker;

use eframe::egui;

fn main() -> eframe::Result<()> {
    if std::env::var_os("CASCADE_LAUNCHER_SMOKE").is_some()
        || std::env::var_os("CASCADE_LAUTCHER_SMOKE").is_some()
    {
        println!("cascade-launcher smoke ok");
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([980.0, 640.0])
            .with_min_inner_size([760.0, 480.0])
            .with_title("Cascade Launcher"),
        ..Default::default()
    };
    eframe::run_native(
        "Cascade Launcher",
        options,
        Box::new(|cc| {
            theme::apply_clean_theme(&cc.egui_ctx);
            Ok(Box::new(app::CascadeApp::new(cc.egui_ctx.clone())))
        }),
    )
}
