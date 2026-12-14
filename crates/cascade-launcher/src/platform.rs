//! OS integration helpers.
//!
//! v1 deliberately has no native file dialogs (no `rfd` or other new
//! dependencies): finding a folder or file manually is done by typing or
//! pasting a path into a text entry, and these helpers only open/reveal
//! the resulting path in the platform file manager.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Pure builder for the command that opens `path` as a folder/file.
///
/// Returns `(program, args)` per `cfg!(target_os)`: `xdg-open` on Linux,
/// `open` on macOS, and `explorer` on Windows. On unsupported platforms
/// the program is empty, which [`open_folder`] reports as an error.
/// Split out from execution so the command selection is unit-testable
/// without spawning a process.
pub fn folder_command(path: &Path) -> (String, Vec<String>) {
    let path = path.to_string_lossy().into_owned();
    if cfg!(target_os = "linux") {
        ("xdg-open".to_string(), vec![path])
    } else if cfg!(target_os = "macos") {
        ("open".to_string(), vec![path])
    } else if cfg!(target_os = "windows") {
        ("explorer".to_string(), vec![path])
    } else {
        (String::new(), Vec::new())
    }
}

/// Pure builder for the command that reveals `path` in the file manager.
///
/// - Linux: `xdg-open` on the parent folder (no select/highlight support).
/// - macOS: `open -R <path>` (reveals and highlights the item).
/// - Windows: `explorer /select,<path>` (single argument, comma-attached).
///
/// On unsupported platforms the program is empty, which
/// [`reveal_in_file_manager`] reports as an error.
pub fn reveal_command(path: &Path) -> (String, Vec<String>) {
    if cfg!(target_os = "macos") {
        (
            "open".to_string(),
            vec!["-R".to_string(), path.to_string_lossy().into_owned()],
        )
    } else if cfg!(target_os = "windows") {
        (
            "explorer".to_string(),
            vec![format!("/select,{}", path.display())],
        )
    } else if cfg!(target_os = "linux") {
        // `xdg-open` cannot highlight an item, so open its parent folder.
        // A bare relative name has an empty parent -> open "."; a path
        // with no parent at all (e.g. "/") opens itself.
        let target = match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_string_lossy().into_owned(),
            Some(_) => ".".to_string(),
            None => path.to_string_lossy().into_owned(),
        };
        ("xdg-open".to_string(), vec![target])
    } else {
        (String::new(), Vec::new())
    }
}

/// Spawn a `(program, args)` command built by [`folder_command`] /
/// [`reveal_command`], mapping launch failures to a message.
fn spawn_command(command: (String, Vec<String>)) -> Result<(), String> {
    let (program, args) = command;
    if program.is_empty() {
        return Err("unsupported platform".to_string());
    }
    std::process::Command::new(&program)
        .args(&args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to launch {program}: {e}"))
}

/// Open `path` in the platform file manager (see [`folder_command`]).
pub fn open_folder(path: &Path) -> Result<(), String> {
    spawn_command(folder_command(path))
}

/// Reveal `path` in the platform file manager, opening its parent folder
/// where the platform has no select-in-parent support (see
/// [`reveal_command`]).
pub fn reveal_in_file_manager(path: &Path) -> Result<(), String> {
    spawn_command(reveal_command(path))
}

/// The user's home directory, from the `HOME` environment variable,
/// falling back to `USERPROFILE`, then to `"."`.
///
/// Uses the environment directly instead of `std::env::home_dir`, which
/// is deprecated in newer rustc releases.
pub fn home() -> PathBuf {
    let home = std::env::var_os("HOME").filter(|v| !v.is_empty());
    // Only consult USERPROFILE when HOME is unset/empty. Function arguments
    // are evaluated eagerly, so avoid paying the second env lookup (and
    // possible allocation) on the common path where HOME is set.
    let userprofile = if home.is_none() {
        std::env::var_os("USERPROFILE").filter(|v| !v.is_empty())
    } else {
        None
    };
    home_from(home, userprofile)
}

/// [`home`] as a lossy string (convenience for text-entry defaults).
pub fn home_dir_string() -> String {
    home().to_string_lossy().into_owned()
}

fn home_from(home: Option<OsString>, userprofile: Option<OsString>) -> PathBuf {
    match home.or(userprofile) {
        Some(value) => PathBuf::from(value),
        None => PathBuf::from("."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn folder_command_linux_uses_xdg_open() {
        assert_eq!(
            folder_command(Path::new("/home/user/minecraft")),
            (
                "xdg-open".to_string(),
                vec!["/home/user/minecraft".to_string()]
            )
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn folder_command_macos_uses_open() {
        assert_eq!(
            folder_command(Path::new("/Users/user/minecraft")),
            (
                "open".to_string(),
                vec!["/Users/user/minecraft".to_string()]
            )
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn folder_command_windows_uses_explorer() {
        assert_eq!(
            folder_command(Path::new(r"C:\Users\user\minecraft")),
            (
                "explorer".to_string(),
                vec![r"C:\Users\user\minecraft".to_string()]
            )
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reveal_command_linux_opens_parent_folder() {
        assert_eq!(
            reveal_command(Path::new("/home/user/minecraft/launcher.toml")),
            (
                "xdg-open".to_string(),
                vec!["/home/user/minecraft".to_string()]
            )
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reveal_command_linux_bare_relative_name_opens_current_dir() {
        assert_eq!(
            reveal_command(Path::new("launcher.toml")),
            ("xdg-open".to_string(), vec![".".to_string()])
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn reveal_command_macos_uses_open_dash_r() {
        assert_eq!(
            reveal_command(Path::new("/Users/user/minecraft/launcher.toml")),
            (
                "open".to_string(),
                vec![
                    "-R".to_string(),
                    "/Users/user/minecraft/launcher.toml".to_string()
                ]
            )
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn reveal_command_windows_uses_explorer_select() {
        assert_eq!(
            reveal_command(Path::new(r"C:\Users\user\minecraft\launcher.toml")),
            (
                "explorer".to_string(),
                vec![r"/select,C:\Users\user\minecraft\launcher.toml".to_string()]
            )
        );
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    #[test]
    fn command_builders_name_a_program_on_supported_platforms() {
        let dir = Path::new("some-dir");
        assert!(!folder_command(dir).0.is_empty());
        assert!(!reveal_command(dir).0.is_empty());
    }

    #[test]
    fn home_from_prefers_home_over_userprofile() {
        assert_eq!(
            home_from(
                Some(OsString::from("/home/user")),
                Some(OsString::from(r"C:\Users\user"))
            ),
            PathBuf::from("/home/user")
        );
    }

    #[test]
    fn home_from_falls_back_to_userprofile() {
        assert_eq!(
            home_from(None, Some(OsString::from(r"C:\Users\user"))),
            PathBuf::from(r"C:\Users\user")
        );
    }

    #[test]
    fn home_from_falls_back_to_dot() {
        assert_eq!(home_from(None, None), PathBuf::from("."));
    }

    #[test]
    fn home_and_home_dir_string_agree_and_are_non_empty() {
        let home = home();
        assert!(!home.as_os_str().is_empty());
        assert_eq!(home_dir_string(), home.to_string_lossy().into_owned());
    }
}
