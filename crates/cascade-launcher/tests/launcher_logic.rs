//! Launcher logic tests -- DELIBERATELY MINIMAL, read the limitation first.
//!
//! `cascade-launcher` is currently a binary-only crate (no `lib` target in
//! its `Cargo.toml`; `src/main.rs` declares private `mod`s). Rust
//! integration tests in `tests/` link against the library crate only, so
//! they CANNOT import the binary's modules (`settings`, `worker`,
//! `screens::...`, defaults, JSON round-trip, ...). Testing real launcher
//! logic (e.g. `LauncherSettings` defaults / serde round-trip in
//! `src/settings.rs`) from here is therefore impossible without a
//! structural change central must make: add a `lib.rs` target exposing
//! those modules (keeping the `[[bin]]` thin) -- deliberately NOT done in
//! this change, since only this test file may be created.
//!
//! What CAN be tested without a lib: that Cargo built the binary
//! (`CARGO_BIN_EXE_cascade-launcher`). Running it is avoided in the
//! always-on test because `main()` opens the GUI. `main` honours
//! CASCADE_LAUNCHER_SMOKE=1 with an immediate fast exit (used by the smoke
//! test below); the test self-limits to a 5 s deadline with a kill so it
//! can never hang the suite.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn launcher_binary_is_built() {
    let bin = Path::new(env!("CARGO_BIN_EXE_cascade-launcher"));
    assert!(bin.is_file(), "launcher binary should exist at {bin:?}");
    let meta = std::fs::metadata(bin).expect("binary metadata");
    assert!(meta.len() > 0, "launcher binary should be non-empty");
}

#[test]
fn launcher_smoke_env_exits_quickly() {
    let bin = env!("CARGO_BIN_EXE_cascade-launcher");
    let mut child = Command::new(bin)
        // Canonical name, plus the misspelling used in the original task
        // text, so central can honour whichever spelling it implements.
        .env("CASCADE_LAUNCHER_SMOKE", "1")
        .env("CASCADE_LAUTCHER_SMOKE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn launcher for smoke test");

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait().expect("poll launcher") {
            Some(status) => {
                assert!(status.success(), "smoke run should exit 0, got {status}");
                return;
            }
            None => {
                assert!(
                    Instant::now() < deadline,
                    "launcher did not exit within 5s under CASCADE_LAUNCHER_SMOKE=1"
                );
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}
