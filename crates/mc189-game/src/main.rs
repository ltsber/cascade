//! `cascade` — mc189-game skeleton binary (Minecraft 1.8.9, protocol 47).
//!
//! Thin CLI over `mc189-protocol47`: server status ping and an
//! offline-mode login that polls incoming Play packets (echoing
//! KeepAlive) for a bounded time and prints a per-packet-id summary.
//! No game world yet — that arrives with later mc189-game work.

// Module-wiring notes:
// `panorama_gl` is called by `title.rs` and needs no allow. The
// `dead_code` allow on `panorama` covers only its direction API
// (`Face`/`FACE_ORDER`/`face_order`), which the binary build uses
// only through tests; drop it if that API gains a runtime caller.
// `voxel` needs no allow: it is live code since the `play.rs`
// dedupe onto `VoxelWorld`, and its former `manual_range_contains`
// allow was removed with the dedupe (clippy stays clean without it).
// `screens_ui` is live (called from `play.rs`), so it needs no
// `dead_code` allow for its wired surface; the scoped allows below
// cover only pre-existing lints owned by `screens_ui.rs` itself
// (unused pub helpers/accessors kept as its API, `pub` per-screen
// draw fns over the private `FrameInput`, one 8-arg slider helper,
// doc-list + `map_or` style) — drop each when that file's owner
// fixes it, rather than adding allows inside `screens_ui.rs`.
mod hand;
mod hud;
mod item_entity;
#[allow(dead_code)]
mod panorama;
mod panorama_gl;
mod play;
#[allow(dead_code)]
#[allow(private_interfaces)]
#[allow(
    clippy::doc_lazy_continuation,
    clippy::field_reassign_with_default,
    clippy::too_many_arguments,
    clippy::unnecessary_map_or
)]
mod screens_ui;
mod title;
mod voxel;
mod worlds;

use mc189_protocol47::offline::OfflineClient;
use mc189_protocol47::packets::{KeepAlive, SetCompression};
use mc189_protocol47::{ConnState, PacketReader, ProtoError};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::time::{Duration, Instant};

const DEFAULT_PORT: u16 = 25565;
const READ_TIMEOUT: Duration = Duration::from_secs(2);

const USAGE: &str = "\
Usage: cascade <command> [args]

Commands:
  (no args)                       Show the title (main menu) screen
  --title                         Show the title (main menu) screen
  --play [--seed <n>] [--gamemode <mode>]
                                  Launch the playable singleplayer window
                                  (default seed 3364116392406593341;
                                  mode: survival|creative|adventure|spectator,
                                  default creative / G toggles creative<->survival)
  --help, -h                      Show this help and exit 0
  --version, -V                   Print version and exit 0
  --status <host[:port]>          Status-ping a server (default port 25565)
  --offline-login <host[:port]> <username> [--seconds <n>]
        Offline-login, then poll Play packets for up to <n> seconds
        (default 5), echoing KeepAlive and printing a summary by packet id

Exit codes: 0 ok, 1 runtime/connection error, 2 usage/parse error
";

/// Parse `<host>`, `<host>:<port>`, `[<ipv6>]`, or `[<ipv6>]:<port>`.
/// The default port is 25565. Bare (unbracketed) IPv6 literals are NOT
/// supported: the non-bracket form splits on the last colon, so an
/// IPv6 host must use the bracketed form.
fn parse_host_port(input: &str) -> Result<(String, u16), String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("empty host".to_string());
    }
    if let Some(rest) = input.strip_prefix('[') {
        let close = rest
            .find(']')
            .ok_or_else(|| format!("unterminated '[' in host '{input}'"))?;
        let host = &rest[..close];
        if host.is_empty() {
            return Err(format!("empty host in '{input}'"));
        }
        let after = &rest[close + 1..];
        if after.is_empty() {
            return Ok((host.to_string(), DEFAULT_PORT));
        }
        match after.strip_prefix(':') {
            Some(port_str) => Ok((host.to_string(), parse_port(port_str, input)?)),
            None => Err(format!("unexpected '{after}' after ']' in host '{input}'")),
        }
    } else {
        match input.rsplit_once(':') {
            Some((host, port_str)) => {
                if host.is_empty() {
                    return Err(format!("empty host in '{input}'"));
                }
                Ok((host.to_string(), parse_port(port_str, input)?))
            }
            None => Ok((input.to_string(), DEFAULT_PORT)),
        }
    }
}

fn parse_port(port_str: &str, input: &str) -> Result<u16, String> {
    if port_str.is_empty() {
        return Err(format!("missing port in '{input}'"));
    }
    port_str
        .parse::<u16>()
        .map_err(|e| format!("invalid port '{port_str}' in '{input}': {e}"))
}

/// Print usage to stderr (with an optional error line) and return exit code 2.
fn usage_error(msg: Option<&str>) -> i32 {
    if let Some(m) = msg {
        eprintln!("error: {m}");
    }
    eprint!("{USAGE}");
    2
}

/// A socket read timeout surfaces through the framing layer only as
/// `ProtoError::Io(<os error string>)` (the io::ErrorKind is lost), so
/// recognise the usual Linux/macOS renderings of EAGAIN/ETIMEDOUT.
fn is_timeout_like(err: &ProtoError) -> bool {
    match err {
        ProtoError::Io(m) => {
            let m = m.to_ascii_lowercase();
            m.contains("timed out")
                || m.contains("timeout")
                || m.contains("temporarily unavailable")
                || m.contains("would block")
        }
        _ => false,
    }
}

fn print_summary(counts: &BTreeMap<i32, u64>, total: u64, elapsed: Duration) {
    println!("summary: {total} packets in {:.1}s", elapsed.as_secs_f64());
    if counts.is_empty() {
        println!("  (none)");
    } else {
        for (id, count) in counts {
            println!("  0x{id:02x}: {count}");
        }
    }
}

/// Parse `--offline-login` arguments: `<host[:port]> <username>` positionals
/// plus an optional `--seconds <n>` (or `--seconds=<n>`) anywhere after the
/// command flag. Returns (host_arg, username, budget).
fn parse_login_args(args: &[String]) -> Result<(String, String, Duration), String> {
    let mut host: Option<String> = None;
    let mut username: Option<String> = None;
    let mut seconds: u64 = 5;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--seconds" {
            let value = args
                .get(i + 1)
                .ok_or_else(|| "--seconds requires a value".to_string())?;
            seconds = value
                .parse::<u64>()
                .map_err(|e| format!("invalid --seconds value '{value}': {e}"))?;
            i += 2;
        } else if let Some(value) = arg.strip_prefix("--seconds=") {
            seconds = value
                .parse::<u64>()
                .map_err(|e| format!("invalid --seconds value '{value}': {e}"))?;
            i += 1;
        } else if arg.starts_with("--") {
            return Err(format!("unknown option '{arg}'"));
        } else if host.is_none() {
            host = Some(arg.clone());
            i += 1;
        } else if username.is_none() {
            username = Some(arg.clone());
            i += 1;
        } else {
            return Err(format!("unexpected argument '{arg}'"));
        }
    }
    let host = host.ok_or_else(|| "missing <host[:port]> argument".to_string())?;
    let username = username.ok_or_else(|| "missing <username> argument".to_string())?;
    Ok((host, username, Duration::from_secs(seconds)))
}

fn run_status(args: &[String]) -> i32 {
    if args.len() != 1 {
        return usage_error(Some("--status expects exactly one <host[:port]> argument"));
    }
    let (host, port) = match parse_host_port(&args[0]) {
        Ok(v) => v,
        Err(e) => return usage_error(Some(&e)),
    };
    match mc189_protocol47::offline::status_ping(&host, port) {
        Ok((json, ping_ms)) => {
            println!("{json}");
            println!("ping: {ping_ms} ms");
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

fn run_offline_login(args: &[String]) -> i32 {
    let (host_arg, username, budget) = match parse_login_args(args) {
        Ok(v) => v,
        Err(e) => return usage_error(Some(&e)),
    };
    let (host, port) = match parse_host_port(&host_arg) {
        Ok(v) => v,
        Err(e) => return usage_error(Some(&e)),
    };

    let mut client = match OfflineClient::connect_offline(&host, port, &username) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let uuid = client.uuid_string.clone().unwrap_or_default();
    println!("Logged in as {} uuid={uuid}", client.username);
    println!("state: {:?}", client.conn.state);
    debug_assert_eq!(client.conn.state, ConnState::Play);

    // Shorten the 30s socket timeouts set at connect time so the poll loop
    // wakes periodically to check the --seconds budget.
    if let Err(e) = client.set_timeouts(READ_TIMEOUT, READ_TIMEOUT) {
        eprintln!("error: {e}");
        return 1;
    }

    let started = Instant::now();
    let mut counts: BTreeMap<i32, u64> = BTreeMap::new();
    let mut total: u64 = 0;
    loop {
        if started.elapsed() >= budget {
            break;
        }
        match client.conn.poll() {
            Ok(Some((id, payload))) => {
                *counts.entry(id).or_insert(0) += 1;
                total += 1;
                println!("packet 0x{id:02x}");
                if id == KeepAlive::ID {
                    // Play 0x00 is KeepAlive: echo the exact value back or
                    // the server drops us.
                    match KeepAlive::decode(&mut PacketReader::new(&payload)) {
                        Ok(ka) => {
                            if let Err(e) = client.conn.send_packet(KeepAlive::ID, &ka.encode()) {
                                eprintln!("error: {e}");
                                print_summary(&counts, total, started.elapsed());
                                return 1;
                            }
                        }
                        Err(e) => {
                            eprintln!("error: decoding KeepAlive: {e}");
                            print_summary(&counts, total, started.elapsed());
                            return 1;
                        }
                    }
                } else if id == SetCompression::PLAY_ID {
                    // Play Set Compression: apply the threshold so later
                    // compressed frames decode correctly.
                    match SetCompression::decode(&mut PacketReader::new(&payload)) {
                        Ok(sc) => client.conn.codec.set_threshold(sc.threshold),
                        Err(e) => {
                            eprintln!("error: decoding Set Compression: {e}");
                            print_summary(&counts, total, started.elapsed());
                            return 1;
                        }
                    }
                }
            }
            Ok(None) => {
                println!("connection closed");
                break;
            }
            Err(e) if is_timeout_like(&e) => {
                // Read timeout at (or before) a frame boundary: loop back
                // and let the budget check at the top stop us.
                if started.elapsed() >= budget {
                    break;
                }
            }
            Err(e) => {
                eprintln!("error: {e}");
                print_summary(&counts, total, started.elapsed());
                return 1;
            }
        }
    }
    print_summary(&counts, total, started.elapsed());
    0
}

/// Default world seed for the playable window (the user's
/// `fps test cr` Creative world seed from their Flatpak saves).
const DEFAULT_PLAY_SEED: i64 = 3364116392406593341;

/// Parse a `--gamemode` value (`survival|creative|adventure|spectator`,
/// case-insensitive) via `mc189_sim::gamemode::GameMode::from_id`.
fn parse_gamemode_arg(value: &str) -> Result<mc189_sim::gamemode::GameMode, String> {
    use mc189_sim::gamemode::GameMode;
    match value.trim().to_ascii_lowercase().as_str() {
        "survival" => Ok(GameMode::from_id(0)),
        "creative" => Ok(GameMode::from_id(1)),
        "adventure" => Ok(GameMode::from_id(2)),
        "spectator" => Ok(GameMode::from_id(3)),
        other => Err(format!(
            "invalid --gamemode value '{other}' (expected survival|creative|adventure|spectator)"
        )),
    }
}

/// Parse `--play` arguments: optional `--seed <n>` / `--seed=<n>` and
/// `--gamemode <mode>` / `--gamemode=<mode>` (seconds form mirrors
/// `--seed`). Returns `(seed, gamemode)`; `gamemode` is `None` when
/// the flag is absent (play falls back to the persisted mode, then
/// Creative).
fn parse_play_args(
    args: &[String],
) -> Result<(i64, Option<mc189_sim::gamemode::GameMode>), String> {
    let mut seed = DEFAULT_PLAY_SEED;
    let mut gamemode = None;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--seed" {
            let value = args
                .get(i + 1)
                .ok_or_else(|| "--seed requires a value".to_string())?;
            seed = value
                .parse::<i64>()
                .map_err(|e| format!("invalid --seed value '{value}': {e}"))?;
            i += 2;
        } else if let Some(value) = arg.strip_prefix("--seed=") {
            seed = value
                .parse::<i64>()
                .map_err(|e| format!("invalid --seed value '{value}': {e}"))?;
            i += 1;
        } else if arg == "--gamemode" {
            let value = args
                .get(i + 1)
                .ok_or_else(|| "--gamemode requires a value".to_string())?;
            gamemode = Some(parse_gamemode_arg(value)?);
            i += 2;
        } else if let Some(value) = arg.strip_prefix("--gamemode=") {
            gamemode = Some(parse_gamemode_arg(value)?);
            i += 1;
        } else {
            return Err(format!("unexpected argument '{arg}'"));
        }
    }
    Ok((seed, gamemode))
}

fn run_play(args: &[String]) -> i32 {
    match parse_play_args(args) {
        Ok((seed, gamemode)) => play::run(seed, gamemode),
        Err(e) => usage_error(Some(&e)),
    }
}

/// Route selected by the first CLI argument (pure; tested).
/// No argument at all selects the title screen, like `--title`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartupCommand {
    Title,
    Play,
    Help,
    Version,
    Status,
    OfflineLogin,
    Unknown,
}

fn startup_command(first_arg: Option<&str>) -> StartupCommand {
    match first_arg {
        None | Some("--title") => StartupCommand::Title,
        Some("--play") => StartupCommand::Play,
        Some(cmd) if is_help_flag(cmd) => StartupCommand::Help,
        Some(cmd) if is_version_flag(cmd) => StartupCommand::Version,
        Some("--status") => StartupCommand::Status,
        Some("--offline-login") => StartupCommand::OfflineLogin,
        Some(_) => StartupCommand::Unknown,
    }
}

/// Show the title screen in the single-window root app;
/// Singleplayer swaps to the playable state in the same window,
/// Quit exits 0.
fn run_title() -> i32 {
    play::run_title_root()
}

/// `--help` and its `-h` alias (exact spellings only).
fn is_help_flag(arg: &str) -> bool {
    arg == "--help" || arg == "-h"
}

/// `--version` and its `-V` alias (exact spellings only).
fn is_version_flag(arg: &str) -> bool {
    arg == "--version" || arg == "-V"
}

/// Lossy `OsString` → `String`: valid UTF-8 passes through unchanged,
/// invalid bytes become `U+FFFD` so non-UTF8 argv never panics.
fn arg_string(a: OsString) -> String {
    a.to_string_lossy().into_owned()
}

fn real_main() -> i32 {
    let args: Vec<String> = std::env::args_os().map(arg_string).collect();
    match startup_command(args.get(1).map(String::as_str)) {
        StartupCommand::Title => {
            if args.len() > 2 {
                return usage_error(Some("--title takes no arguments"));
            }
            run_title()
        }
        StartupCommand::Help => {
            print!("{USAGE}");
            0
        }
        StartupCommand::Version => {
            println!("Cascade 0.1.0 (mc189-game skeleton)");
            0
        }
        StartupCommand::Play => run_play(&args[2..]),
        StartupCommand::Status => run_status(&args[2..]),
        StartupCommand::OfflineLogin => run_offline_login(&args[2..]),
        StartupCommand::Unknown => {
            let other = args.get(1).map(String::as_str).unwrap_or_default();
            usage_error(Some(&format!("unknown command '{other}'")))
        }
    }
}

fn main() {
    std::process::exit(real_main());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_port_when_omitted() {
        assert_eq!(
            parse_host_port("localhost").unwrap(),
            ("localhost".to_string(), 25565)
        );
        assert_eq!(
            parse_host_port("127.0.0.1").unwrap(),
            ("127.0.0.1".to_string(), 25565)
        );
    }

    #[test]
    fn explicit_port() {
        assert_eq!(
            parse_host_port("example.com:25566").unwrap(),
            ("example.com".to_string(), 25566)
        );
        assert_eq!(
            parse_host_port("127.0.0.1:1234").unwrap(),
            ("127.0.0.1".to_string(), 1234)
        );
    }

    #[test]
    fn splits_on_last_colon() {
        assert_eq!(
            parse_host_port("a:b:25566").unwrap(),
            ("a:b".to_string(), 25566)
        );
    }

    #[test]
    fn invalid_port_rejected() {
        for bad in ["host:abc", "host:99999", "host:", "host:-1", "host:12x"] {
            assert!(parse_host_port(bad).is_err(), "expected Err for {bad:?}");
        }
    }

    #[test]
    fn empty_host_rejected() {
        for bad in ["", "   ", ":25565"] {
            assert!(parse_host_port(bad).is_err(), "expected Err for {bad:?}");
        }
    }

    #[test]
    fn bracketed_ipv6() {
        assert_eq!(
            parse_host_port("[::1]:25566").unwrap(),
            ("::1".to_string(), 25566)
        );
        assert_eq!(
            parse_host_port("[2001:db8::1]").unwrap(),
            ("2001:db8::1".to_string(), 25565)
        );
        assert_eq!(
            parse_host_port("[::1]").unwrap(),
            ("::1".to_string(), 25565)
        );
    }

    #[test]
    fn bracketed_ipv6_errors() {
        for bad in ["[::1", "[]:25565", "[::1]foo", "[::1]:abc", "[::1]:"] {
            assert!(parse_host_port(bad).is_err(), "expected Err for {bad:?}");
        }
    }

    #[test]
    fn timeout_like_detection() {
        assert!(is_timeout_like(&ProtoError::Io(
            "Resource temporarily unavailable (os error 11)".into()
        )));
        assert!(is_timeout_like(&ProtoError::Io(
            "Connection timed out (os error 110)".into()
        )));
        assert!(!is_timeout_like(&ProtoError::Io(
            "Broken pipe (os error 32)".into()
        )));
        assert!(!is_timeout_like(&ProtoError::InvalidVarint));
    }

    #[test]
    fn login_args_seconds_parsing() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_login_args(&a(&["host", "Steve"])).unwrap(),
            (
                "host".to_string(),
                "Steve".to_string(),
                Duration::from_secs(5)
            )
        );
        assert_eq!(
            parse_login_args(&a(&["host:1", "Steve", "--seconds", "9"])).unwrap(),
            (
                "host:1".to_string(),
                "Steve".to_string(),
                Duration::from_secs(9)
            )
        );
        assert_eq!(
            parse_login_args(&a(&["--seconds=3", "host", "Steve"])).unwrap(),
            (
                "host".to_string(),
                "Steve".to_string(),
                Duration::from_secs(3)
            )
        );
        assert!(parse_login_args(&a(&["host"])).is_err());
        assert!(parse_login_args(&a(&["host", "Steve", "--seconds"])).is_err());
        assert!(parse_login_args(&a(&["host", "Steve", "--seconds", "x"])).is_err());
        assert!(parse_login_args(&a(&["host", "Steve", "--bogus"])).is_err());
    }

    #[test]
    fn help_version_flag_aliases() {
        assert!(is_help_flag("--help"));
        assert!(is_help_flag("-h"));
        assert!(is_version_flag("--version"));
        assert!(is_version_flag("-V"));
        // Exact spellings only: near-misses are neither flag.
        for bad in ["-help", "--HELP", "", "-v", "--h", "help", "--Version"] {
            assert!(!is_help_flag(bad), "is_help_flag({bad:?})");
            assert!(!is_version_flag(bad), "is_version_flag({bad:?})");
        }
        assert!(!is_help_flag("-V"));
        assert!(!is_help_flag("--version"));
        assert!(!is_version_flag("-h"));
        assert!(!is_version_flag("--help"));
    }

    #[test]
    fn play_args_seed_and_gamemode_parsing() {
        use mc189_sim::gamemode::GameMode;
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_play_args(&a(&[])).unwrap(), (DEFAULT_PLAY_SEED, None));
        assert_eq!(
            parse_play_args(&a(&["--seed", "42", "--gamemode", "survival"])).unwrap(),
            (42, Some(GameMode::Survival))
        );
        assert_eq!(
            parse_play_args(&a(&["--gamemode=Creative"])).unwrap(),
            (DEFAULT_PLAY_SEED, Some(GameMode::Creative))
        );
        assert_eq!(
            parse_play_args(&a(&["--seed=-7", "--gamemode", "ADVENTURE"])).unwrap(),
            (-7, Some(GameMode::Adventure))
        );
        assert_eq!(
            parse_play_args(&a(&["--gamemode", "spectator"])).unwrap().1,
            Some(GameMode::Spectator)
        );
        assert!(parse_play_args(&a(&["--gamemode"])).is_err());
        assert!(parse_play_args(&a(&["--gamemode", "hardcore"])).is_err());
        assert!(parse_play_args(&a(&["--gamemode="])).is_err());
        assert!(parse_play_args(&a(&["--bogus"])).is_err());
    }

    #[test]
    fn startup_routing_title_default_play_skips() {
        // No args and --title show the menu; --play skips straight
        // to the game window.
        assert_eq!(startup_command(None), StartupCommand::Title);
        assert_eq!(startup_command(Some("--title")), StartupCommand::Title);
        assert_eq!(startup_command(Some("--play")), StartupCommand::Play);
        // Unchanged routes.
        assert_eq!(startup_command(Some("--help")), StartupCommand::Help);
        assert_eq!(startup_command(Some("-h")), StartupCommand::Help);
        assert_eq!(startup_command(Some("--version")), StartupCommand::Version);
        assert_eq!(startup_command(Some("-V")), StartupCommand::Version);
        assert_eq!(startup_command(Some("--status")), StartupCommand::Status);
        assert_eq!(
            startup_command(Some("--offline-login")),
            StartupCommand::OfflineLogin
        );
        assert_eq!(startup_command(Some("--bogus")), StartupCommand::Unknown);
        assert!(USAGE.contains("--title"));
    }

    #[test]
    fn usage_shows_both_alias_spellings() {
        assert!(USAGE.contains("--help, -h"));
        assert!(USAGE.contains("--version, -V"));
    }

    #[test]
    fn arg_string_lossy_non_utf8_no_panic() {
        // Valid UTF-8 passes through unchanged.
        assert_eq!(arg_string(OsString::from("hello")), "hello");
        assert_eq!(arg_string(OsString::from("--version")), "--version");
        // Invalid bytes become U+FFFD (no panic).
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let bytes: Vec<u8> = vec![0x48, 0xC3, 0x28, 0x69]; // "H" + invalid + "i"
            let os = std::ffi::OsStr::from_bytes(&bytes);
            let out = arg_string(os.to_os_string());
            assert!(out.contains('\u{FFFD}'), "expected replacement char, got {out:?}");
            assert!(!out.contains('\0'), "no NUL bytes");
        }
    }
}
