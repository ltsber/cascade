//! Background prepare worker.
//!
//! `spawn_prepare` runs `mc189_assets::prepare_assets` on a named
//! `cascade-prepare` thread and forwards progress/completion to the caller
//! over a bounded channel. Dropping progress events when the caller falls
//! behind is preferable to blocking preparation or growing an unbounded queue.

use mc189_assets::{AssetError, Installation, PrepareOptions, PrepareProgress, PrepareReport};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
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

/// Whether cancellation has been requested for this handle.
pub fn is_cancelled(handle: &PrepareHandle) -> bool {
    handle.cancel.load(Ordering::Relaxed)
}

/// Map an assets error to the string sent in `WorkerEvent::Done(Err(..))`.
///
/// A cancellation (assets contract: `AssetError::Io("cancelled")`, raised
/// because the progress callback returned `false`) is normalized to exactly
/// `"cancelled"` so the app can log/recognize it; it is never swallowed or
/// turned into success. All other errors keep their display text.
fn map_done_error(err: AssetError) -> String {
    let msg = err.to_string();
    if msg.to_ascii_lowercase().contains("cancelled") {
        "cancelled".to_string()
    } else {
        msg
    }
}

/// Spawn prepare on a thread named `cascade-prepare`.
///
/// Cancellation: set `handle.cancel` and the progress closure will return
/// `false` on its next invocation, so `prepare_assets` aborts with
/// `Io("cancelled")`, which is delivered as `Done(Err("cancelled"))`.
///
/// Channel: bounded (`sync_channel(64)`). Progress events use `try_send`:
/// when full the event is dropped and preparation continues (`true`); when
/// disconnected the event is dropped and `false` aborts preparation because
/// no listener remains. The final `Done` event uses a blocking `send`
/// (waiting for a free slot if the channel is full of progress events),
/// ignoring `Disconnected` if the receiver was dropped meanwhile.
pub fn spawn_prepare(install: Installation, opts: PrepareOptions) -> PrepareHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx): (SyncSender<WorkerEvent>, Receiver<WorkerEvent>) = sync_channel(64);
    let cancel_thread = Arc::clone(&cancel);
    let tx_thread = tx.clone();
    let spawn_result = std::thread::Builder::new()
        .name("cascade-prepare".to_string())
        .spawn(move || {
            let tx_progress = tx_thread.clone();
            let result = mc189_assets::prepare_assets(&install, &opts, &move |p| {
                if cancel_thread.load(Ordering::Relaxed) {
                    return false; // prepare aborts with Io("cancelled")
                }
                match tx_progress.try_send(WorkerEvent::Progress(p)) {
                    Ok(()) => true,
                    // Caller is behind: drop this progress event, keep preparing.
                    Err(TrySendError::Full(_)) => true,
                    // Receiver is gone: abort rather than copying files nobody
                    // will hear about. The resulting Done send below will also
                    // fail with Disconnected and be ignored.
                    Err(TrySendError::Disconnected(_)) => false,
                }
            });
            let done = result.map_err(map_done_error);
            let _ = tx_thread.send(WorkerEvent::Done(done));
        });
    if let Err(e) = spawn_result {
        // Thread creation failed before the closure could run. Still deliver
        // Done so a caller waiting on `rx` does not hang forever; the failed
        // closure (and its cloned sender) was dropped by `spawn`.
        let _ = tx.send(WorkerEvent::Done(Err(format!(
            "failed to spawn cascade-prepare thread: {e}"
        ))));
    }
    PrepareHandle { rx, cancel }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_assets::InstallKind;
    use std::time::{Duration, Instant};

    /// Channel flow: spawn -> Done arrives within a timeout, never hangs and
    /// never disconnects without Done. Deliberately asserts nothing about
    /// the result payload beyond arrival, so the test does not depend on
    /// Agent 1's prepare implementation (stub error vs. real not-found
    /// error for these nonexistent paths both arrive as `Done`).
    #[test]
    fn done_arrives_for_nonexistent_install() {
        let root = std::env::temp_dir()
            .join(format!("cascade-worker-test-{}", std::process::id()))
            .join("no-such-install-root");
        let install = Installation {
            kind: InstallKind::Custom,
            root: root.clone(),
            client_jar: root.join("client.jar"),
            asset_index: root.join("1.8.9.json"),
            assets_dir: root.join("assets"),
        };
        let opts = PrepareOptions {
            dest: root.join("dest"),
            dry_run: false,
            verify_hashes: false,
        };
        let handle = spawn_prepare(install, opts);
        assert!(!is_cancelled(&handle));

        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(
                !remaining.is_zero(),
                "timed out waiting for WorkerEvent::Done"
            );
            match handle.rx.recv_timeout(remaining) {
                Ok(WorkerEvent::Done(_result)) => break,
                Ok(WorkerEvent::Progress(_progress)) => continue,
                Err(e) => panic!("worker channel ended before Done: {e}"),
            }
        }
    }

    #[test]
    fn is_cancelled_reflects_flag() {
        let (tx, rx) = sync_channel(1);
        let handle = PrepareHandle {
            rx,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        assert!(!is_cancelled(&handle));
        handle.cancel.store(true, Ordering::Relaxed);
        assert!(is_cancelled(&handle));
        drop(tx);
    }

    #[test]
    fn cancelled_errors_are_normalized_not_swallowed() {
        assert_eq!(
            map_done_error(AssetError::Io("cancelled".to_string())),
            "cancelled"
        );
        assert_eq!(
            map_done_error(AssetError::Io("io: Cancelled by user".to_string())),
            "cancelled"
        );
        assert_eq!(
            map_done_error(AssetError::NotFound("nope".to_string())),
            "not found: nope"
        );
    }
}
