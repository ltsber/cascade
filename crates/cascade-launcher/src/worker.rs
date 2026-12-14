//! Background prepare worker.
//!
//! `spawn_prepare` runs `mc189_assets::prepare_assets` on a named
//! `cascade-prepare` thread and forwards progress/completion to the caller
//! over a bounded channel. Dropping progress events when the caller falls
//! behind is preferable to blocking preparation or growing an unbounded queue.
//!
//! Progress is additionally coalesced in this worker: at most one
//! `Progress` send is attempted per `PROGRESS_MIN_INTERVAL` (the first
//! progress event of a run is always sent immediately). Events arriving
//! inside the interval are not sent; only the latest is retained as
//! pending and superseded pendings are counted in the throttle's dropped
//! counter. This bounds channel traffic / receiver wakeups from a fast
//! prepare (which can emit per-file progress) without affecting the
//! prepare loop. Before the terminal `Done` is sent the pending event, if
//! any, is flushed with a best-effort `try_send`, so the final progress
//! is not lost merely because it fell inside a coalescing interval. That
//! flush is still subject to the original progress semantics: if the
//! channel is full or disconnected it is dropped, exactly as a `Full`
//! progress send was before coalescing existed. This cannot strand the
//! caller: `Done` follows unconditionally (blocking `send`, as before)
//! and carries the report/error, superseding any progress state, so a
//! dropped flushed progress changes no terminal outcome.
//!
//! Cancellation/disconnect bool semantics are unchanged in kind: the
//! cancel flag is checked before throttling on *every* progress callback
//! (so cancellation latency is no worse than before), a coalesced or
//! `Full` event returns `true` (keep preparing), and a `Disconnected`
//! attempted send returns `false` (abort). Note that with coalescing,
//! disconnect is necessarily only detected on the next attempted send
//! (at most one interval later) or at the final flush/`Done` send.
//!
//! Verify is a separate, simpler path (see [`spawn_verify`]): it has no
//! progress and its single terminal result is carried by a dedicated
//! [`VerifyHandle`] rather than by adding a variant to [`WorkerEvent`].
//! Adding a `WorkerEvent` variant would break the exhaustive match in
//! `app.rs::poll_worker`; the separate handle leaves prepare untouched
//! and lets app integration poll verify independently.

use mc189_assets::{AssetError, Installation, PrepareOptions, PrepareProgress, PrepareReport};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Minimum interval between attempted `Progress` sends in the worker.
const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(50);

/// Coalescing state for progress sends (worker thread only in practice;
/// the closure and the post-prepare flush run on that same thread, so
/// the mutex is uncontended).
#[derive(Debug, Default)]
struct ProgressThrottle {
    last_sent_at: Option<Instant>,
    pending: Option<PrepareProgress>,
    /// Events never sent: superseded pendings plus flushed pendings that
    /// hit `Full`/`Disconnected`. Internal accounting only; it is not
    /// surfaced in `WorkerEvent` (the event sequence is unchanged).
    dropped: u64,
}

impl ProgressThrottle {
    fn new() -> Self {
        Self::default()
    }

    /// Offer a progress event at `now`. Returns `Some(progress)` when it
    /// should be `try_send`-ed now (first event, or interval elapsed),
    /// otherwise retains it as pending (superseding any older pending)
    /// and returns `None`.
    fn offer(&mut self, now: Instant, progress: PrepareProgress) -> Option<PrepareProgress> {
        let due = match self.last_sent_at {
            None => true,
            Some(last) => now.saturating_duration_since(last) >= PROGRESS_MIN_INTERVAL,
        };
        if !due {
            self.stash_for_flush(progress);
            return None;
        }
        // Sending `progress` now supersedes any coalesced pending event.
        if self.pending.take().is_some() {
            self.dropped += 1;
        }
        self.last_sent_at = Some(now);
        Some(progress)
    }

    /// Retain `progress` as the latest pending event for the final
    /// flush, counting any superseded pending as dropped.
    fn stash_for_flush(&mut self, progress: PrepareProgress) {
        if self.pending.replace(progress).is_some() {
            self.dropped += 1;
        }
    }

    fn take_pending(&mut self) -> Option<PrepareProgress> {
        self.pending.take()
    }

    fn note_dropped(&mut self) {
        self.dropped += 1;
    }

    fn dropped(&self) -> u64 {
        self.dropped
    }
}

/// Lock without panicking on a poisoned mutex: a poisoned throttle must
/// not unwind through `prepare_assets` in place of its real result.
fn lock_throttle(throttle: &Mutex<ProgressThrottle>) -> MutexGuard<'_, ProgressThrottle> {
    throttle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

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
/// Channel: bounded (`sync_channel(64)`). Progress events use `try_send`,
/// coalesced to at most one attempted send per `PROGRESS_MIN_INTERVAL`
/// (see module docs): a coalesced or full event is dropped/retained as
/// pending and preparation continues (`true`); when disconnected the
/// *attempted* send is dropped and `false` aborts preparation because no
/// listener remains. The latest pending progress, if any, is flushed with
/// one best-effort `try_send` before the final event. The final `Done`
/// event always uses a blocking `send` (waiting for a free slot if the
/// channel is full of progress events), ignoring `Disconnected` if the
/// receiver was dropped meanwhile — so `Done` is always delivered first
/// try whenever a receiver remains, regardless of coalescing.
pub fn spawn_prepare(install: Installation, opts: PrepareOptions) -> PrepareHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx): (SyncSender<WorkerEvent>, Receiver<WorkerEvent>) = sync_channel(64);
    let cancel_thread = Arc::clone(&cancel);
    let tx_thread = tx.clone();
    let spawn_result = std::thread::Builder::new()
        .name("cascade-prepare".to_string())
        .spawn(move || {
            let tx_progress = tx_thread.clone();
            let throttle = Arc::new(Mutex::new(ProgressThrottle::new()));
            let throttle_progress = Arc::clone(&throttle);
            let result = mc189_assets::prepare_assets(&install, &opts, &move |p| {
                // Checked before throttling on every callback, exactly as
                // before, so cancellation latency is unchanged.
                if cancel_thread.load(Ordering::Relaxed) {
                    return false; // prepare aborts with Io("cancelled")
                }
                let to_send = lock_throttle(&throttle_progress).offer(Instant::now(), p);
                let Some(progress) = to_send else {
                    // Coalesced: latest progress retained as pending.
                    return true;
                };
                match tx_progress.try_send(WorkerEvent::Progress(progress)) {
                    Ok(()) => true,
                    // Caller is behind: retain as pending for the final
                    // flush attempt, keep preparing (unchanged).
                    Err(TrySendError::Full(event)) => {
                        if let WorkerEvent::Progress(pending) = event {
                            lock_throttle(&throttle_progress).stash_for_flush(pending);
                        }
                        true
                    }
                    // Receiver is gone: abort rather than copying files nobody
                    // will hear about. The resulting Done send below will also
                    // fail with Disconnected and be ignored.
                    Err(TrySendError::Disconnected(_)) => false,
                }
            });
            // Flush the latest coalesced progress (if any) before Done so
            // the final progress is not lost to the interval. Best-effort,
            // like every progress send: Full/Disconnected drops it, and the
            // blocking Done below still follows and supersedes it.
            let pending = lock_throttle(&throttle).take_pending();
            if let Some(progress) = pending {
                if tx_thread.try_send(WorkerEvent::Progress(progress)).is_err() {
                    lock_throttle(&throttle).note_dropped();
                }
            }
            // Read for internal accounting; deliberately not surfaced in
            // the event payload, whose sequence/types are unchanged.
            let _ = lock_throttle(&throttle).dropped();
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

/// Handle for a background verify run started by [`spawn_verify`].
///
/// Deliberately separate from [`PrepareHandle`]/[`WorkerEvent`]: verify
/// has exactly one terminal result and no progress, so it needs no enum.
/// (Adding a variant to `WorkerEvent` instead would break the exhaustive
/// match in `app.rs::poll_worker` and force an app change; central
/// integration can poll this handle independently — see `spawn_verify`.)
pub struct VerifyHandle {
    /// Receives the single terminal verify result: `Ok(report)` from
    /// `verify_prepared`, or `Err` carrying that error's display text
    /// (the same text the verify screen previously formatted inline).
    pub rx: Receiver<Result<PrepareReport, String>>,
    /// Advisory cancellation flag (see [`spawn_verify`]). Kept for
    /// symmetry with [`PrepareHandle::cancel`]; setting it does not stop
    /// the running thread.
    pub cancel: Arc<AtomicBool>,
}

/// Spawn a verify scan on a thread named `cascade-verify`.
///
/// Runs `mc189_assets::verify_prepared(&dest, &install)` off the caller's
/// thread and sends its single result on a bounded (`sync_channel(1)`)
/// channel. The error, if any, is mapped with `to_string()` so the
/// caller sees exactly the text it would have rendered from the
/// `AssetError` inline (unlike prepare's `cancelled` normalization:
/// verify has no cancellation error of its own to normalize).
///
/// Cancellation is advisory only: unlike `prepare_assets`,
/// `verify_prepared` takes no progress/cancel callback, so there is no
/// point at which the flag can be observed mid-scan. Setting
/// `handle.cancel` (and dropping the handle/receiver) abandons the
/// result — the detached thread still runs the read-only scan to
/// completion, after which its send simply fails and is ignored. Rust
/// threads cannot be killed safely, and none is attempted here. The
/// flag exists so the UI can record intent symmetrically with prepare
/// and so a future callback-taking verify can honour it without an API
/// change.
///
/// If thread creation itself fails, an `Err` result is still delivered
/// on the channel (mirroring [`spawn_prepare`]) so a poller waiting on
/// `rx` does not hang.
pub fn spawn_verify(dest: PathBuf, install: Installation) -> VerifyHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    // Element type is inferred from the sends below and from
    // `VerifyHandle::rx`; spelling it out here trips clippy's
    // `type_complexity` lint.
    let (tx, rx) = sync_channel(1);
    let tx_thread = tx.clone();
    let spawn_result = std::thread::Builder::new()
        .name("cascade-verify".to_string())
        .spawn(move || {
            let result =
                mc189_assets::verify_prepared(&dest, &install).map_err(|err| err.to_string());
            // Ignored if the receiver was dropped (advisory cancel): the
            // scan has already run to completion (read-only), so there
            // is nothing to roll back.
            let _ = tx_thread.send(result);
        });
    if let Err(e) = spawn_result {
        let _ = tx.send(Err(format!("failed to spawn cascade-verify thread: {e}")));
    }
    VerifyHandle { rx, cancel }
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

    /// Verify flow: spawn -> the single terminal result arrives within
    /// a timeout, never hangs. A nonexistent install/index must yield
    /// `Err` (verify fails loading the index), not `Ok` and not silence.
    #[test]
    fn spawn_verify_nonexistent_install_returns_err_quickly() {
        let root = std::env::temp_dir()
            .join(format!("cascade-verify-worker-test-{}", std::process::id()))
            .join("no-such-install-root");
        let install = Installation {
            kind: InstallKind::Custom,
            root: root.clone(),
            client_jar: root.join("client.jar"),
            asset_index: root.join("1.8.9.json"),
            assets_dir: root.join("assets"),
        };
        let handle = spawn_verify(root.join("dest"), install);
        assert!(!handle.cancel.load(Ordering::Relaxed));

        let result = handle
            .rx
            .recv_timeout(Duration::from_secs(10))
            .expect("verify channel stayed silent (worker hung or disconnected)");
        match result {
            Ok(report) => panic!("nonexistent install must not verify Ok: {report:?}"),
            Err(e) => assert!(!e.is_empty(), "verify error text must not be empty"),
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

    fn progress(done: usize) -> PrepareProgress {
        PrepareProgress {
            phase: "test".to_string(),
            done,
            total: 10,
            message: format!("m{done}"),
        }
    }

    #[test]
    fn progress_throttle_sends_first_then_coalesces_latest() {
        let t0 = Instant::now();
        let mut throttle = ProgressThrottle::new();

        // First event is always sent immediately.
        assert_eq!(throttle.offer(t0, progress(1)).map(|p| p.done), Some(1));
        // Inside the interval: coalesced, latest retained as pending,
        // the superseded pending is counted as dropped.
        assert!(throttle
            .offer(t0 + Duration::from_millis(10), progress(2))
            .is_none());
        assert!(throttle
            .offer(t0 + Duration::from_millis(20), progress(3))
            .is_none());
        assert_eq!(throttle.dropped(), 1);

        // The retained latest is exactly what the final flush delivers.
        assert_eq!(throttle.take_pending().map(|p| p.done), Some(3));
        assert!(throttle.take_pending().is_none());
    }

    #[test]
    fn progress_throttle_sends_again_after_interval() {
        let t0 = Instant::now();
        let mut throttle = ProgressThrottle::new();

        assert_eq!(throttle.offer(t0, progress(1)).map(|p| p.done), Some(1));
        assert!(throttle
            .offer(t0 + Duration::from_millis(10), progress(2))
            .is_none());
        // At the interval boundary the next event is sent and supersedes
        // the pending one (counted dropped, no longer flushable).
        assert_eq!(
            throttle
                .offer(t0 + PROGRESS_MIN_INTERVAL, progress(3))
                .map(|p| p.done),
            Some(3)
        );
        assert_eq!(throttle.dropped(), 1);
        assert!(throttle.take_pending().is_none());
        // A Full send is stashed for the flush rather than lost outright.
        throttle.stash_for_flush(progress(4));
        assert_eq!(throttle.take_pending().map(|p| p.done), Some(4));
    }
}
