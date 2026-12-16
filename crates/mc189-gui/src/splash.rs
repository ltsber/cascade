//! Vanilla 1.8.9 splash text: loading `splashes.txt` and picking one
//! splash per home-screen (main menu) visit.
//!
//! Source asset (runtime only, never bundled):
//! `assets/minecraft/texts/splashes.txt` in the user's prepared
//! tree — 359 CRLF lines, no trailing newline, first `As seen on TV!`,
//! last `GNU Terry Pratchett`. Vanilla loads it line by line at startup
//! and picks one line uniformly at random each time the main menu is
//! created (`new Random().nextInt(size)` per `GuiMainMenu`); [`SplashPicker`]
//! mirrors that with exact Java `Random.nextInt(bound)` semantics.
//! Callers construct a fresh `JavaRandom` per menu visit (seeded from
//! the clock, as vanilla's no-arg `Random` is), or use the `*_seeded`
//! helpers for deterministic tests.
//!
//! This module is wired in via `pub mod splash;` in `lib.rs`, and
//! `mc189-java-math` is a dependency of `mc189-gui` (see its
//! `Cargo.toml`); [`SplashPicker`] uses its `JavaRandom`.

use std::fs;
use std::path::{Path, PathBuf};

use mc189_java_math::JavaRandom;

/// Canonical path of the splash file under a prepared-tree root.
pub const SPLASHES_RELATIVE_PATH: &str = "assets/minecraft/texts/splashes.txt";

/// Probe order for [`find_splashes_file`]: prepared-tree root, `assets/`
/// dir, domain root (`assets/minecraft`), and the `texts/` dir itself.
const CANDIDATES: [&str; 4] = [
    SPLASHES_RELATIVE_PATH,
    "minecraft/texts/splashes.txt",
    "texts/splashes.txt",
    "splashes.txt",
];

/// Find `splashes.txt` under `assets_root`, probing [`CANDIDATES`] in
/// order and returning the first that exists as a file.
pub fn find_splashes_file(assets_root: &Path) -> Option<PathBuf> {
    CANDIDATES
        .iter()
        .map(|rel| assets_root.join(rel))
        .find(|p| p.is_file())
}

/// Load splash lines from `path` (UTF-8, as vanilla's reader).
///
/// CRLF and LF endings are both stripped (`str::lines`, plus a final
/// `\r` strip for a bare-CR last line); a missing trailing newline
/// still yields the last line, and a trailing terminator does not
/// invent an extra entry — matching `BufferedReader.readLine`
/// termination (null at EOF). Lines are kept verbatim (no trimming).
/// Empty lines are skipped rather than kept as blank entries: raw
/// `readLine` would return `""` for one, but a blank splash is never
/// intended and the shipped file has none (0 empty lines), so this is
/// unobservable on real assets.
pub fn load_splashes(path: &Path) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read splashes file {}: {e}", path.display()))?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            (!line.is_empty()).then(|| line.to_owned())
        })
        .collect())
}

/// Java `String.hashCode` of the one splash vanilla redraws past:
/// `"This message will never appear on the splash screen, isn't
/// that weird?"` (the 1.8.9 constructor re-picks while the drawn
/// splash hashes to this value).
pub const NEVER_APPEAR_HASH: i32 = 125_780_783;

/// Java `String.hashCode`: `h = 31*h + c` over UTF-16 code units,
/// wrapping in `i32`.
fn java_hash(text: &str) -> i32 {
    let mut h: i32 = 0;
    for unit in text.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(i32::from(unit));
    }
    h
}

/// Stateless splash picker (vanilla keeps no picker state between menu
/// creations; each visit draws from a fresh `Random`).
pub struct SplashPicker;

impl SplashPicker {
    /// Index of one uniformly drawn splash, or `None` if `splashes` is empty.
    ///
    /// Bound handling is exactly Java `Random.nextInt(bound)` via
    /// `JavaRandom::next_int_bound` (crates/mc189-java-math/src/random.rs):
    /// power-of-two bounds use `(bound * next(31)) >> 31`; other bounds use
    /// `next(31) % bound`, redrawing while
    /// `u - (u % bound) + (bound - 1) < 0` in wrapping `i32` arithmetic.
    /// `bound == 0` would panic there (Java `IllegalArgumentException`), so
    /// empty lists return `None` without drawing; lengths above `i32::MAX`
    /// likewise return `None` (unreachable for a text file).
    /// Every-visit rotation: call once per menu creation with a fresh
    /// `JavaRandom` (vanilla's fresh `new Random()`), or reuse one RNG
    /// to advance through a sequence of visits.
    pub fn pick_index(random: &mut JavaRandom, splashes: &[String]) -> Option<usize> {
        let bound = i32::try_from(splashes.len()).ok()?;
        if bound <= 0 {
            return None;
        }
        // Vanilla redraws with the same `Random` while the drawn
        // splash is the never-appear line. If every line is that
        // line, vanilla would loop forever; return the draw instead.
        let any_pickable = splashes
            .iter()
            .any(|s| java_hash(s.trim()) != NEVER_APPEAR_HASH);
        loop {
            let idx = random.next_int_bound(bound) as usize;
            if !any_pickable || java_hash(splashes[idx].trim()) != NEVER_APPEAR_HASH {
                return Some(idx);
            }
        }
    }

    /// One splash drawn with `random` (see [`Self::pick_index`]), or `None` if empty.
    pub fn pick<'a>(random: &mut JavaRandom, splashes: &'a [String]) -> Option<&'a str> {
        splashes
            .get(Self::pick_index(random, splashes)?)
            .map(String::as_str)
    }

    /// [`Self::pick_index`] with a fresh `JavaRandom::new(seed)` — the
    /// deterministic form of vanilla's fresh-`Random`-per-visit pick.
    pub fn pick_index_seeded(splashes: &[String], seed: i64) -> Option<usize> {
        Self::pick_index(&mut JavaRandom::new(seed), splashes)
    }

    /// [`Self::pick`] with a fresh `JavaRandom::new(seed)`; see [`Self::pick_index_seeded`].
    pub fn pick_seeded(splashes: &[String], seed: i64) -> Option<&str> {
        Self::pick(&mut JavaRandom::new(seed), splashes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(n: usize) -> Vec<String> {
        (0..n).map(|i| i.to_string()).collect()
    }

    #[test]
    fn loads_real_splashes_file_if_present() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/vanilla-1.8.9");
        let Some(path) = find_splashes_file(&root) else {
            return; // soft-skip: prepared assets not on this machine
        };
        // Root itself being the texts/ dir also resolves.
        let texts_dir = path.parent().expect("splashes.txt has a parent");
        assert_eq!(find_splashes_file(texts_dir), Some(path.clone()));
        let splashes = load_splashes(&path).expect("real splashes.txt loads");
        assert_eq!(splashes.len(), 359);
        assert_eq!(splashes[0], "As seen on TV!");
        assert_eq!(splashes[358], "GNU Terry Pratchett");
        assert!(splashes.iter().all(|s| !s.is_empty() && !s.contains('\r')));
    }

    #[test]
    fn crlf_no_trailing_newline_and_empty_line_skip() {
        let path = std::env::temp_dir().join(format!("mc189-splash-{}.txt", std::process::id()));
        std::fs::write(&path, "Alpha\r\n\r\nBeta\r\nGamma").expect("write temp splashes");
        let loaded = load_splashes(&path).expect("temp splashes load");
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded, ["Alpha", "Beta", "Gamma"]);
    }

    #[test]
    fn seeded_pick_is_java_random_deterministic() {
        // JavaRandom(42): first next(31) is 1_562_431_130; bound 359 is
        // not a power of two, so nextInt(359) = 1_562_431_130 % 359 = 305
        // (acceptance u - 305 + 358 >= 0 passes, no redraw). Successive
        // draws from one RNG: 305, 122, 147 (same 48-bit LCG simulation).
        let list = numbered(359);
        assert_eq!(SplashPicker::pick_index_seeded(&list, 42), Some(305));
        assert_eq!(SplashPicker::pick_seeded(&list, 42), Some("305"));
        assert_eq!(
            SplashPicker::pick(&mut JavaRandom::new(42), &list),
            Some("305")
        );
        let mut rng = JavaRandom::new(42);
        let seq: Vec<usize> = (0..3)
            .map(|_| SplashPicker::pick_index(&mut rng, &list).unwrap())
            .collect();
        assert_eq!(seq, [305, 122, 147]);
    }

    #[test]
    fn never_appear_splash_is_redrawn_past() {
        // Java hash of the never-appear line is the redraw trigger.
        let never = "This message will never appear on the splash screen, isn't that weird?";
        assert_eq!(java_hash(never), NEVER_APPEAR_HASH);
        // A list containing it must never yield it (many seeds), and
        // an all-never list still returns a draw instead of hanging.
        let list = vec![never.to_string(), "other".to_string()];
        for seed in 0..64 {
            let picked = SplashPicker::pick_seeded(&list, seed).expect("pick");
            assert_eq!(picked, "other", "seed {seed}");
        }
        let only_never = vec![never.to_string()];
        assert_eq!(SplashPicker::pick_seeded(&only_never, 42), Some(never));
    }

    #[test]
    fn empty_single_and_missing_file() {
        let mut rng = JavaRandom::new(42);
        assert_eq!(SplashPicker::pick(&mut rng, &[]), None);
        assert_eq!(SplashPicker::pick_seeded(&[], 42), None);
        assert_eq!(SplashPicker::pick_index(&mut rng, &[]), None);
        let one = ["only".to_string()];
        for seed in [0, 42, -1] {
            assert_eq!(SplashPicker::pick_seeded(&one, seed), Some("only"));
            assert_eq!(SplashPicker::pick_index_seeded(&one, seed), Some(0));
        }
        let missing = Path::new("/nonexistent-mc189/splashes.txt");
        assert_eq!(find_splashes_file(Path::new("/nonexistent-mc189")), None);
        assert!(load_splashes(missing).is_err());
    }
}
