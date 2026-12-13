use super::{InstallKind, Installation};
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// Try known layouts under one root.
/// ElyPrism: `<root>/libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar`
///   plus `<root>/assets/indexes/1.8.json`.
/// Vanilla: `<root>/versions/1.8.9/1.8.9.jar` plus the same assets index.
fn try_root(root: &Path, kind: InstallKind) -> Option<Installation> {
    let assets_dir = root.join("assets");
    let asset_index = assets_dir.join("indexes/1.8.json");
    if !asset_index.exists() {
        return None;
    }
    let ely = root.join("libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar");
    let vanilla = root.join("versions/1.8.9/1.8.9.jar");
    let client_jar = if ely.exists() {
        ely
    } else if vanilla.exists() {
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

/// Build an Installation from a manually chosen client JAR: walk up from
/// the JAR's folder to the first ancestor containing
/// `assets/indexes/1.8.json` (covers ElyPrism `libraries/.../1.8.9/*.jar`
/// and vanilla `versions/1.8.9/*.jar` manual picks). None if no such root.
pub fn from_jar_path(jar: &Path) -> Option<Installation> {
    if !jar.exists() {
        return None;
    }
    let mut dir = jar.parent();
    for _ in 0..8 {
        let root = dir?;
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
    let mut out = Vec::new();
    if let Some(jar) = jar_override {
        if let Some(inst) = from_jar_path(jar) {
            out.push(inst);
        }
    }
    if let Some(root) = override_root {
        if let Some(inst) = try_root(root, InstallKind::Custom) {
            if !out.iter().any(|x: &Installation| x.root == inst.root) {
                out.push(inst);
            }
        }
    }
    for inst in detect_installations() {
        if !out.iter().any(|x| x.root == inst.root) {
            out.push(inst);
        }
    }
    out
}

pub(crate) fn detect_installations() -> Vec<Installation> {
    let h = home();
    let mut out = Vec::new();
    let flatpak =
        h.join(".var/app/io.github.elyprismlauncher.ElyPrismLauncher/data/ElyPrismLauncher");
    if let Some(i) = try_root(&flatpak, InstallKind::Flatpak) {
        out.push(i);
    }
    let native = h.join(".local/share/ElyPrismLauncher");
    if let Some(i) = try_root(&native, InstallKind::Native) {
        out.push(i);
    }
    if let Ok(custom) = std::env::var("MC189_GAME_DIR") {
        if let Some(i) = try_root(Path::new(&custom), InstallKind::Custom) {
            if !out.iter().any(|x: &Installation| x.root == i.root) {
                out.push(i);
            }
        }
    }
    let vanilla_dir = h.join(".minecraft");
    if let Some(i) = try_root(&vanilla_dir, InstallKind::Custom) {
        if !out.iter().any(|x: &Installation| x.root == i.root) {
            out.push(i);
        }
    }
    out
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
}
