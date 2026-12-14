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
    Verify,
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
    /// In-flight background verify (worker::VerifyHandle), polled every
    /// frame from `update()` regardless of the visible tab.
    pub verify_worker: Option<crate::worker::VerifyHandle>,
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
    /// Cache for the status-bar report summary, so `update` does not
    /// `format!` (allocate) it on every frame. Keyed by the only two
    /// report fields the summary depends on, `(files_copied,
    /// total_bytes)` (`None` when there is no report): any assignment
    /// to `state.report` — worker `Done` here, the verify screen, or
    /// the prepare screen clearing it to `None` — changes the key and
    /// refreshes the cache, with no setter needed in those files.
    cached_report_key: Option<(usize, u64)>,
    cached_report_summary: Option<String>,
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
                verify_worker: None,
                settings,
            },
            tab: Tab::Overview,
            worker: None,
            cached_report_key: None,
            cached_report_summary: None,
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
        // Drain every pending event this frame, in queue order, instead
        // of one event per frame: while busy the UI only repaints every
        // 100 ms, so a fast worker can queue many Progress events (and
        // the final Done behind them) between frames, and handling one
        // per frame would lag the progress display and Done handling by
        // a frame per queued event. Intermediate Progress values are
        // overwritten, so progress/progress_text end at the latest
        // queued event — the same state successive frames would show.
        // `Disconnected` is only reported once the queue is empty, so
        // no queued event is skipped by draining.
        loop {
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
                    return;
                }
                Ok(WorkerEvent::Done(Err(e))) => {
                    self.state.push_log(format!("Failed: {e}"));
                    self.state.busy = false;
                    self.worker = None;
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if crate::worker::is_cancelled(h) {
                        self.state.push_log("Prepare cancelled");
                    }
                    self.state.busy = false;
                    self.worker = None;
                    return;
                }
            }
        }
    }

    /// Poll the background verify handle (if any) once per frame,
    /// regardless of the visible tab, so a finished result lands even
    /// while the user is on another screen.
    fn poll_verify_worker(&mut self) {
        let Some(handle) = self.state.verify_worker.take() else {
            return;
        };
        match handle.rx.try_recv() {
            Ok(result) => {
                crate::screens::verify::apply_verify_result(&mut self.state, result);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.state.verify_worker = Some(handle);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                crate::screens::verify::apply_verify_result(
                    &mut self.state,
                    Err("verify worker exited without result".to_string()),
                );
            }
        }
    }

    /// Switch tabs with keys 1-5 / cancel with Escape, via the shared
    /// a11y shortcut table (suppressed while text is focused or Ctrl held).
    fn handle_tab_shortcuts(&mut self, ctx: &egui::Context) {
        let text_focused = ctx.memory(|m| m.focused().is_some());
        let action = ctx.input(|input| {
            let ctrl = input.modifiers.ctrl;
            for (key, name) in [
                (egui::Key::Num1, "1"),
                (egui::Key::Num2, "2"),
                (egui::Key::Num3, "3"),
                (egui::Key::Num4, "4"),
                (egui::Key::Num5, "5"),
                (egui::Key::Escape, "Escape"),
            ] {
                if input.key_pressed(key) {
                    return crate::a11y::action_for_key(name, ctrl, text_focused);
                }
            }
            crate::a11y::UiAction::None
        });
        match action {
            crate::a11y::UiAction::TabOverview => self.tab = Tab::Overview,
            crate::a11y::UiAction::TabPrepare => self.tab = Tab::Prepare,
            crate::a11y::UiAction::TabVerify => self.tab = Tab::Verify,
            crate::a11y::UiAction::TabPatches => self.tab = Tab::Patches,
            crate::a11y::UiAction::TabSettings => self.tab = Tab::Settings,
            crate::a11y::UiAction::Cancel => self.cancel_worker(),
            crate::a11y::UiAction::None => {}
        }
    }
}

impl eframe::App for CascadeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
        self.poll_verify_worker();
        self.handle_tab_shortcuts(ctx);

        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Cascade");
                ui.label(
                    egui::RichText::new(format!("{} skeleton", env!("CARGO_PKG_VERSION")))
                        .color(theme::MUTED),
                );
                ui.separator();
                for (tab, label) in [
                    (Tab::Overview, "Overview"),
                    (Tab::Prepare, "Prepare assets"),
                    (Tab::Verify, "Verify"),
                    (Tab::Patches, "Patches"),
                    (Tab::Settings, "Settings"),
                ] {
                    let selected = self.tab == tab;
                    let text = if selected {
                        egui::RichText::new(label).strong().color(theme::ACCENT)
                    } else {
                        egui::RichText::new(label).color(theme::INK)
                    };
                    let response = ui.button(text);
                    if selected {
                        // Flat accent underline along the inside bottom
                        // edge of the selected tab button.
                        let rect = response.rect;
                        let y = rect.bottom() - 2.0;
                        ui.painter().line_segment(
                            [
                                egui::pos2(rect.left() + 2.0, y),
                                egui::pos2(rect.right() - 2.0, y),
                            ],
                            egui::Stroke::new(2.0_f32, theme::ACCENT),
                        );
                    }
                    if response.clicked() {
                        self.tab = tab;
                    }
                }
            });
        });

        // Snapshot the status-bar values up front; a Cancel click is
        // applied via `cancel_requested` after the panel closes so the
        // panel closure never needs `&mut self`.
        let busy = self.state.busy;
        let has_selected = self.state.selected_installation().is_some();
        let found_count = self.state.installations.len();
        let progress = self.state.progress.clamp(0.0, 1.0);
        // Borrowed snapshots: the panel closure only reads these, and
        // the Cancel click is applied after the panel closes (below),
        // so no clone of the progress text is needed per frame.
        let progress_text = self.state.progress_text.as_str();
        // Re-format the summary only when the report's
        // (files_copied, total_bytes) key changes; otherwise reuse
        // the cached string instead of allocating a fresh one
        // every frame.
        let current_report_key = self
            .state
            .report
            .as_ref()
            .map(|report| (report.files_copied, report.total_bytes));
        if current_report_key != self.cached_report_key {
            self.cached_report_key = current_report_key;
            self.cached_report_summary = current_report_key.map(|(files_copied, total_bytes)| {
                format!("Prepared assets: {files_copied} files, {total_bytes} bytes")
            });
        }
        let report_summary = self.cached_report_summary.as_deref();
        let mut cancel_requested = false;

        egui::TopBottomPanel::bottom("statusbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let (status, status_color) = if busy {
                    ("Installing", theme::ACCENT)
                } else if has_selected {
                    ("Ready", theme::OK)
                } else {
                    ("No installation found", theme::DANGER)
                };
                ui.label(egui::RichText::new(status).strong().color(status_color));
                if found_count > 0 {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} installation{} found",
                            found_count,
                            if found_count == 1 { "" } else { "s" }
                        ))
                        .color(theme::MUTED),
                    );
                }
                if busy {
                    ui.add(egui::ProgressBar::new(progress).desired_width(220.0));
                    if !progress_text.is_empty() {
                        ui.label(progress_text);
                    }
                    if ui
                        .button(egui::RichText::new("Cancel").color(theme::DANGER))
                        .clicked()
                    {
                        cancel_requested = true;
                    }
                }
                if let Some(summary) = report_summary {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(summary).color(theme::MUTED));
                    });
                }
            });
        });
        if cancel_requested {
            self.cancel_worker();
        }
        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Overview => crate::screens::overview::draw(ui, &mut self.state),
            Tab::Prepare => crate::screens::prepare::draw(ui, self),
            Tab::Verify => crate::screens::verify::draw(ui, &mut self.state),
            Tab::Patches => crate::screens::patches::draw(ui, &mut self.state),
            Tab::Settings => crate::screens::settings::draw(ui, &mut self.state),
        });
        if self.state.busy || self.state.verify_worker.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}
