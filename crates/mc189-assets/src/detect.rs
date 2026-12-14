use super::{InstallKind, Installation};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[inline]
fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// Try known layouts under one root.
/// ElyPrism: `<root>/libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar`
///   plus `<root>/assets/indexes/1.8.json`.
/// Vanilla: `<root>/versions/1.8.9/1.8.9.jar` plus the same assets index.
fn try_root(root: &Path, kind: InstallKind) -> Option<Installation> {
    // Index gate first: one stat rejects a miss (the common case), and
    // `assets_dir` is only built on a hit. Jar variants are statted
    // only after the index hits, ElyPrism before vanilla.
    let asset_index = root.join("assets/indexes/1.8.json");
    if !asset_index.is_file() {
        return None;
    }
    let assets_dir = root.join("assets");
    let ely = root.join("libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar");
    let vanilla = root.join("versions/1.8.9/1.8.9.jar");
    let client_jar = if ely.is_file() {
        ely
    } else if vanilla.is_file() {
        vanilla
    } else {
        return None;
    };
    Some(Installation {
        kind,
        root: root.to_path_buf(),
        client_jar,
        asset_index,
        assets_dir,
    })
}

/// Record `root` in `seen` and, unless already attempted, `try_root`
/// it and push on hit. Recording attempts (not only hits) is sound:
/// `try_root`'s outcome does not depend on `kind`, so a root that just
/// failed cannot succeed on an identical retry. Repeat candidates
/// then cost zero filesystem stats instead of a repeated `try_root`
/// whose result would be discarded by root. Call order is unchanged,
/// so results and precedence are identical to the linear dedup.
#[inline]
fn push_candidate(
    root: &Path,
    kind: InstallKind,
    seen: &mut HashSet<PathBuf>,
    out: &mut Vec<Installation>,
) {
    if seen.insert(root.to_path_buf()) {
        if let Some(inst) = try_root(root, kind) {
            out.push(inst);
        }
    }
}

/// Build an Installation from a manually chosen client JAR: walk up from
/// the JAR's folder to the first ancestor containing
/// `assets/indexes/1.8.json` (covers ElyPrism `libraries/.../1.8.9/*.jar`
/// and vanilla `versions/1.8.9/*.jar` manual picks). None if no such root.
pub fn from_jar_path(jar: &Path) -> Option<Installation> {
    from_jar_path_seen(jar, None)
}

/// `from_jar_path` walk that also records every attempted ancestor in
/// `seen`, so a later candidate equal to one of them (the resolved
/// root, or a failed ancestor) is not re-statted in `detect_into`.
fn from_jar_path_seen(jar: &Path, mut seen: Option<&mut HashSet<PathBuf>>) -> Option<Installation> {
    if !jar.is_file() {
        return None;
    }
    let mut dir = jar.parent();
    for _ in 0..8 {
        let root = dir?;
        if let Some(seen) = seen.as_deref_mut() {
            seen.insert(root.to_path_buf());
        }
        if let Some(mut inst) = try_root(root, InstallKind::Custom) {
            inst.client_jar = jar.to_path_buf();
            return Some(inst);
        }
        dir = root.parent();
    }
    None
}

/// Auto-detect, honoring manual overrides first: an explicit JAR wins,
/// then an explicit install folder, then the built-in candidates.
pub(crate) fn detect_with_overrides(
    override_root: Option<&Path>,
    jar_override: Option<&Path>,
) -> Vec<Installation> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    if let Some(jar) = jar_override {
        if let Some(inst) = from_jar_path_seen(jar, Some(&mut seen)) {
            out.push(inst);
        }
    }
    if let Some(root) = override_root {
        push_candidate(root, InstallKind::Custom, &mut seen, &mut out);
    }
    detect_into(&mut seen, &mut out);
    out
}

pub(crate) fn detect_installations() -> Vec<Installation> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    detect_into(&mut seen, &mut out);
    out
}

fn detect_into(seen: &mut HashSet<PathBuf>, out: &mut Vec<Installation>) {
    let h = home();
    let flatpak =
        h.join(".var/app/io.github.elyprismlauncher.ElyPrismLauncher/data/ElyPrismLauncher");
    push_candidate(&flatpak, InstallKind::Flatpak, seen, out);
    let native = h.join(".local/share/ElyPrismLauncher");
    push_candidate(&native, InstallKind::Native, seen, out);
    if let Ok(custom) = std::env::var("MC189_GAME_DIR") {
        if !custom.is_empty() {
            push_candidate(Path::new(&custom), InstallKind::Custom, seen, out);
        }
    }
    let vanilla_dir = h.join(".minecraft");
    push_candidate(&vanilla_dir, InstallKind::Custom, seen, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_jar_path_resolves_install_root() {
        let base = std::env::temp_dir().join(format!("mc189-detect-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        // ElyPrism layout
        let jar = base.join("libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar");
        std::fs::create_dir_all(jar.parent().unwrap()).unwrap();
        std::fs::write(&jar, b"fake").unwrap();
        std::fs::create_dir_all(base.join("assets/indexes")).unwrap();
        std::fs::write(base.join("assets/indexes/1.8.json"), b"{}").unwrap();

        let inst = from_jar_path(&jar).expect("manual jar should resolve");
        assert_eq!(inst.root, base);
        assert_eq!(inst.client_jar, jar);
        assert_eq!(inst.kind, InstallKind::Custom);

        // Vanilla layout
        let jar2 = base.join("versions/1.8.9/1.8.9.jar");
        std::fs::create_dir_all(jar2.parent().unwrap()).unwrap();
        std::fs::write(&jar2, b"fake").unwrap();
        let inst2 = from_jar_path(&jar2).expect("vanilla jar should resolve");
        assert_eq!(inst2.root, base);

        // Overrides: explicit jar wins position 0.
        let all = detect_with_overrides(None, Some(&jar));
        assert_eq!(all.first().map(|i| i.client_jar.clone()), Some(jar));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn dir_as_jar_rejected() {
        let base =
            std::env::temp_dir().join(format!("mc189-detect-dirjar-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        // Valid index, but the ElyPrism jar path is a directory.
        let ely = base.join("libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar");
        std::fs::create_dir_all(&ely).unwrap();
        std::fs::create_dir_all(base.join("assets/indexes")).unwrap();
        std::fs::write(base.join("assets/indexes/1.8.json"), b"{}").unwrap();

        assert!(try_root(&base, InstallKind::Custom).is_none());
        assert!(from_jar_path(&ely).is_none());

        // A real vanilla jar is still found (Ely dir does not block fallback).
        let vanilla = base.join("versions/1.8.9/1.8.9.jar");
        std::fs::create_dir_all(vanilla.parent().unwrap()).unwrap();
        std::fs::write(&vanilla, b"fake").unwrap();
        let inst = try_root(&base, InstallKind::Custom).expect("vanilla jar should resolve");
        assert_eq!(inst.client_jar, vanilla);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn dir_as_index_rejected() {
        let base =
            std::env::temp_dir().join(format!("mc189-detect-dirindex-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        // Real jar, but the asset index path is a directory.
        let jar = base.join("libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar");
        std::fs::create_dir_all(jar.parent().unwrap()).unwrap();
        std::fs::write(&jar, b"fake").unwrap();
        std::fs::create_dir_all(base.join("assets/indexes/1.8.json")).unwrap();

        assert!(try_root(&base, InstallKind::Custom).is_none());
        assert!(from_jar_path(&jar).is_none());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn empty_game_dir_env_ignored() {
        let prev = std::env::var_os("MC189_GAME_DIR");
        std::env::set_var("MC189_GAME_DIR", "");
        let results = detect_installations();
        // Restore before asserting so a failure cannot pollute other tests.
        match prev {
            Some(v) => std::env::set_var("MC189_GAME_DIR", v),
            None => std::env::remove_var("MC189_GAME_DIR"),
        }
        assert!(
            results.iter().all(|i| !i.root.as_os_str().is_empty()),
            "empty MC189_GAME_DIR must not produce an installation with an empty root: {results:?}"
        );
    }
}
