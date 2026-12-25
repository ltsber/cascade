//! Stub playback backend (feature-gated, compiles but produces no audio).
//!
//! This module exists behind `#[cfg(feature = "playback")]` so the
//! decode/output design has a place to land once `symphonia`
//! (ogg/vorbis decode) and `cpal` (device output) are vendored. Today
//! it is a deliberate no-op: enabling `playback` changes nothing and no
//! external crates are added, so the crate still builds fully offline.
//!
//! ## Offline blocker (why this is a stub, not a real backend)
//
//! * `symphonia` is NOT present anywhere offline:
//!   - not in `~/.cargo/registry/cache/*/` (no `symphonia-*.crate`)
//!   - not extracted in `~/.cargo/registry/src/*/`
//!   - not listed in the registry index
//!   => it cannot be added without network access.
//! * `cpal-0.16.0` IS cached, but it is useless without a decoder, and
//!   its full Linux dependency tree (alsa, jack, audio_thread_priority,
//!   libc, ...) has not been verified offline either.
//!
//! ## To unblock (decision needed first)
//
//! 1. Vendor `symphonia` + `cpal` (and every transitive dependency) from
//!    crates.io into `~/.cargo/registry` (or a `vendor/` dir with
//!    `[source.crates-io]` + `[network] offline = true`).
//! 2. MSRV/lockfile decision: workspace `rust-version = "1.74"`;
//!    symphonia 0.6 needs Rust 1.77+, cpal 0.16 needs 1.70. Decide
//!    whether to raise the workspace MSRV or pin older crates, then
//!    regenerate/commit Cargo.lock.
//! 3. Change Cargo.toml to:
//!        playback = ["dep:symphonia", "dep:cpal"]
//!      with `[dependencies.symphonia]` / `[dependencies.cpal]` marked
//!      `optional = true`.
//! 4. Replace the stub types below with real decode/output modules:
//!      - `stream: true` voices: chunk-decoded via symphonia, never
//!        whole-file decoded.
//!      - other voices: decode to memory on spawn.
//!      - output mixer sums `mixer::VoiceManager` voices into a ring
//!        buffer for cpal.
//!
//! Nothing in this module decodes or plays sound.

#![allow(dead_code)]

/// Error returned by the stub playback backend because the real
/// dependencies are not available in this offline build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackError {
    /// The `playback` feature is enabled but `symphonia`/`cpal` are not
    /// vendored, so no decode/output backend exists.
    BackendNotAvailable,
}

/// Placeholder output device. Opening it always fails: the real cpal
/// default device + output stream do not exist in this build.
pub struct OutputDevice;

impl OutputDevice {
    /// Attempt to open the default audio output device.
    ///
    /// Always returns [`PlaybackError::BackendNotAvailable`] in the stub.
    pub fn open_default() -> Result<Self, PlaybackError> {
        Err(PlaybackError::BackendNotAvailable)
    }
}

/// Placeholder for a decoded PCM voice. A real backend would hold either
/// a symphonia packet/Decode stream (for `stream: true` voices) or an
/// in-memory PCM buffer (for whole-file decoded voices) here.
pub struct Voice {
    _private: (),
}

/// No-op output mixer. It accepts voices but never produces audio
/// output; it is distinct from [`crate::mixer::VoiceManager`], which is
/// the pure voice-pool bookkeeping in this crate.
pub struct OutputMixer;

impl OutputMixer {
    /// Create an empty output mixer. Never fails (there is no device).
    pub fn new() -> Self {
        Self
    }

    /// Submit a decoded voice for output. No-op in the stub.
    pub fn submit(&mut self, _voice: Voice) {}

    /// Advance the output by one buffer (mix summed voices to cpal).
    /// No-op in the stub.
    pub fn tick(&mut self) {}
}

/// Initialize the stub playback backend.
///
/// Always returns [`PlaybackError::BackendNotAvailable`] documenting
/// the missing `symphonia`/`cpal` dependencies.
pub fn init() -> Result<(), PlaybackError> {
    Err(PlaybackError::BackendNotAvailable)
}
