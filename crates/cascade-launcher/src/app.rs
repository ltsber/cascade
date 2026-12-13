//! Cascade Launcher app shell (Agent 3 owns navigation wiring).
use crate::settings::LauncherSettings;
use crate::theme;
use crate::worker::{PrepareHandle, WorkerEvent};
use eframe::egui;
use mc189_assets::{Installation, PrepareReport};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Prepare,
    Patches,
    Settings,
}

pub struct LauncherState {
    pub installations: Vec<Installation>,
    pub selected: usize,
    pub dest: PathBuf,
    pub dry_run: bool,
    pub busy: bool,
    pub progress: f32,
    pub progress_text: String,
    pub log: Vec<String>,
    pub report: Option<PrepareReport>,
    pub patch_status: String,
    pub patch_dir: Option<PathBuf>,
    pub settings: LauncherSettings,
    /// Manual-finder text fields (jar path / install-folder path).
    pub manual_jar_text: String,
    pub manual_root_text: String,
}

impl LauncherState {
    pub fn selected_installation(&self) -> Option<&Installation> {
        self.installations.get(self.selected)
    }
    pub fn push_log(&mut self, line: impl Into<String>) {
        let line = line.into();
        if self.log.len() > 500 {
            self.log.remove(0);
        }
        self.log.push(line);
    }
}

pub struct CascadeApp {
    pub state: LauncherState,
    pub tab: Tab,
    worker: Option<PrepareHandle>,
}

impl CascadeApp {
    pub fn new(_ctx: egui::Context) -> Self {
        let settings = crate::settings::load_settings();
        let installations = mc189_assets::detect_with_overrides(
            settings.install_override.as_deref(),
            settings.jar_override.as_deref(),
        );
        let dest = settings.dest.clone();
        Self {
            state: LauncherState {
                installations,
                selected: 0,
                dest,
                dry_run: false,
                busy: false,
                progress: 0.0,
                progress_text: String::new(),
                log: Vec::new(),
                report: None,
                patch_status: "No patch checked yet.".into(),
                patch_dir: None,
                manual_jar_text: settings
                    .jar_override
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                manual_root_text: settings
                    .install_override
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                settings,
            },
            tab: Tab::Overview,
            worker: None,
        }
    }

    pub fn set_worker(&mut self, h: PrepareHandle) {
        self.worker = Some(h);
        self.state.busy = true;
    }

    pub fn cancel_worker(&mut self) {
        if let Some(h) = &self.worker {
            h.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            self.state.progress_text = "Cancelling…".into();
        }
    }

    pub fn worker_busy(&self) -> bool {
        self.worker.is_some()
    }

    fn poll_worker(&mut self) {
        let Some(h) = &self.worker else { return };
        match h.rx.try_recv() {
            Ok(WorkerEvent::Progress(p)) => {
                if p.total > 0 {
                    self.state.progress = p.done as f32 / p.total as f32;
                }
                self.state.progress_text = format!("[{}] {}", p.phase, p.message);
            }
            Ok(WorkerEvent::Done(Ok(report))) => {
                self.state.push_log(format!(
                    "Prepared {} files ({} bytes) -> {}",
                    report.files_copied,
                    report.total_bytes,
                    report.dest.display()
                ));
                self.state.report = Some(report);
                self.state.busy = false;
                self.worker = None;
            }
            Ok(WorkerEvent::Done(Err(e))) => {
                self.state.push_log(format!("Failed: {e}"));
                self.state.busy = false;
                self.worker = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.state.busy = false;
                self.worker = None;
            }
        }
    }
}

impl eframe::App for CascadeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Cascade");
                ui.label(egui::RichText::new("Launcher").color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (tab, label) in [
                        (Tab::Overview, "Overview"),
                        (Tab::Prepare, "Prepare assets"),
                        (Tab::Patches, "Patches"),
                        (Tab::Settings, "Settings"),
                    ] {
                        let selected = self.tab == tab;
                        let text = if selected {
                            egui::RichText::new(label).strong().color(theme::ACCENT)
                        } else {
                            egui::RichText::new(label).color(theme::INK)
                        };
                        if ui.button(text).clicked() {
                            self.tab = tab;
                        }
                    }
                });
            });
        });
        egui::TopBottomPanel::bottom("statusbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let status = if self.state.busy {
                    &self.state.progress_text
                } else if let Some(inst) = self.state.selected_installation() {
                    // leak-free enough for a label: format into owned text below
                    let _ = inst;
                    "Ready"
                } else {
                    "No installation found"
                };
                ui.label(status);
                if self.state.busy {
                    ui.add(egui::ProgressBar::new(self.state.progress).desired_width(220.0));
                }
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Overview => crate::screens::overview::draw(ui, &mut self.state),
            Tab::Prepare => crate::screens::prepare::draw(ui, self),
            Tab::Patches => crate::screens::patches::draw(ui, &mut self.state),
            Tab::Settings => crate::screens::settings::draw(ui, &mut self.state),
        });
        if self.state.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}
