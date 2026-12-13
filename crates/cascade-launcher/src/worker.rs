//! Background prepare worker (Agent 8 owns full implementation).
use mc189_assets::{Installation, PrepareOptions, PrepareProgress, PrepareReport};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

#[derive(Debug)]
pub enum WorkerEvent {
    Progress(PrepareProgress),
    Done(Result<PrepareReport, String>),
}

pub struct PrepareHandle {
    pub rx: Receiver<WorkerEvent>,
    pub cancel: Arc<AtomicBool>,
}

/// Spawn prepare on a thread. Agent 8: wire cancellation into the
/// progress closure (check AtomicBool, abort via AssetError::Io("cancelled")
/// style path agreed with Agent 1) and channel draining in app update.
pub fn spawn_prepare(install: Installation, opts: PrepareOptions) -> PrepareHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx): (Sender<WorkerEvent>, Receiver<WorkerEvent>) = channel();
    let cancel_thread = Arc::clone(&cancel);
    std::thread::spawn(move || {
        let tx_progress = tx.clone();
        let result = mc189_assets::prepare_assets(&install, &opts, &move |p| {
            if cancel_thread.load(Ordering::Relaxed) {
                return false; // prepare aborts with a "cancelled" io error
            }
            let _ = tx_progress.send(WorkerEvent::Progress(p));
            true
        });
        let _ = tx.send(WorkerEvent::Done(result.map_err(|e| e.to_string())));
    });
    PrepareHandle { rx, cancel }
}
