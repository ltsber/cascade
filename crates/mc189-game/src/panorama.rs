//! 1.8.9 main-menu panorama: pure math (cube + slow yaw) plus
//! loading the six face PNGs. No glow/eframe deps; the GL upload
//! lives in `panorama_gl`, driven by the title screen.
//!
//! # Verified on-disk layout
//!
//! `local-assets/vanilla-1.8.9/assets/minecraft/textures/gui/title/background/`
//! holds exactly `panorama_0.png` … `panorama_5.png` (no
//! `background.png`, no named faces), each 256x256 8-bit RGB
//! (colour type 2, non-interlaced) — inside the subset
//! [`mc189_render::atlas::decode_png`] accepts. `panorama_4.png` is
//! ~2.5 KiB (near-uniform sky) vs ~50-71 KiB for the rest.
//!
//! # Texture index -> cube face ([`FACE_ORDER`])
//!
//! 0:`panorama_0`→+Z (front/south) · 1:`panorama_1`→-X (west) ·
//! 2:`panorama_2`→-Z (back/north) · 3:`panorama_3`→+X (east) ·
//! 4:`panorama_4`→+Y (top/sky) · 5:`panorama_5`→-Y (bottom/ground)
//!
//! Confidence **high for the relative arrangement**, measured on the
//! real PNGs: edge-line continuity (mean abs. channel diff, 0 =
//! identical) yields one consistent side cycle 0-1-2-3 at cost
//! 4.3-8.8 (next-best wrong pairing >= 26.9), side bottoms matching
//! face 5 (10-17 vs ~40-50 wrong), and face 4 corners matching side
//! top corners *exactly* at all four top vertices — including cloud
//! pixel (171,176,196) shared by faces 1/2/4 at (-X,+Y,-Z). The
//! in-plane rotations of faces 4/5 in [`panorama_quads`] follow from
//! those adjacencies. Face 0 = +Z is a yaw convention (invisible);
//! vanilla's tilt is reproduced as camera pitch ([`pitch_at`]),
//! its mouse parallax and per-tile ghost offsets are not.
//!
//! # Conventions
//!
//! Quads are centred on the origin; corners are TL, BL, BR, TR *as
//! seen from inside* (CCW from the centre, so triangles (0,1,2) and
//! (0,2,3) are GL front faces from inside). UVs are
//! [(0,1),(0,0),(1,0),(1,1)] in that order — `v=1` is the image top
//! row, matching mc189-render's flip-on-upload convention. Textures
//! are RGBA8, row-major, first row = top (`decode_png` output).

use std::path::{Path, PathBuf};

use mc189_render::atlas::decode_png;

/// Cube-face direction (Minecraft axes: X east, Y up, Z south).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

impl Face {
    /// Unit outward normal.
    pub const fn normal(self) -> [f32; 3] {
        match self {
            Face::PosX => [1.0, 0.0, 0.0],
            Face::NegX => [-1.0, 0.0, 0.0],
            Face::PosY => [0.0, 1.0, 0.0],
            Face::NegY => [0.0, -1.0, 0.0],
            Face::PosZ => [0.0, 0.0, 1.0],
            Face::NegZ => [0.0, 0.0, -1.0],
        }
    }
}

/// Texture index -> direction. See module docs for the evidence.
pub const FACE_ORDER: [Face; 6] = [
    Face::PosZ,
    Face::NegX,
    Face::NegZ,
    Face::PosX,
    Face::PosY,
    Face::NegY,
];

/// [`FACE_ORDER`] as a function, for callers that prefer it.
pub fn face_order() -> [Face; 6] {
    FACE_ORDER
}

/// Seconds per full turn. Vanilla 1.8.9 rotates the panorama by
/// `-(panoramaTimer + partialTicks) * 0.1` degrees about Y, with
/// the timer advancing 1 per client tick (20 ticks/s): 0.1° per
/// tick is 2°/s, a 180 s period. The wall-clock form below
/// matches that rate.
pub const PANORAMA_TURN_PERIOD_SECS: f64 = 180.0;

/// Vanilla 1.8.9 panorama tilt about X, in degrees:
/// `sin(ticks / 400) * 25 + 20`, oscillating over -5..45 degrees
/// with a period of `400 * 2pi` ticks (~125.7 s). The returned
/// value is the camera pitch in this crate's convention
/// (positive looks down): at tick 0 it is 20 degrees.
pub fn pitch_at(elapsed_secs: f64) -> f32 {
    if !elapsed_secs.is_finite() {
        return 0.0;
    }
    let ticks = elapsed_secs * 20.0;
    (ticks / 400.0).sin() as f32 * 25.0 + 20.0
}

/// Yaw (radians in `[0, 2π)`) at `elapsed_secs`:
/// `elapsed * 2π / PANORAMA_TURN_PERIOD_SECS`. Negative input wraps
/// forward; non-finite input yields 0.
pub fn yaw_at(elapsed_secs: f64) -> f32 {
    if !elapsed_secs.is_finite() {
        return 0.0;
    }
    let a = (elapsed_secs / PANORAMA_TURN_PERIOD_SECS * std::f64::consts::TAU)
        .rem_euclid(std::f64::consts::TAU);
    if a.is_finite() {
        a as f32
    } else {
        0.0
    }
}

/// Six decoded faces (RGBA8, row-major, top first), indexed like
/// [`FACE_ORDER`]; all share the square `size` (256 in vanilla).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanoramaFaces {
    pub textures: [Vec<u8>; 6],
    pub size: u32,
}

/// File stems per scheme, in texture-index order. Named schemes are
/// from the centre facing index 0 (front/south): right hand = -X
/// (index 1), left = +X (index 3).
const SCHEMES: [[&str; 6]; 3] = [
    [
        "panorama_0",
        "panorama_1",
        "panorama_2",
        "panorama_3",
        "panorama_4",
        "panorama_5",
    ],
    ["front", "right", "back", "left", "top", "bottom"],
    ["south", "west", "north", "east", "up", "down"],
];

/// Search dirs under `root`, in order (last: `root` itself is the
/// background directory).
fn candidate_dirs(root: &Path) -> Vec<PathBuf> {
    vec![
        root.join("assets/minecraft/textures/gui/title/background"),
        root.join("minecraft/textures/gui/title/background"),
        root.join("textures/gui/title/background"),
        root.join("gui/title/background"),
        root.to_path_buf(),
    ]
}

impl PanoramaFaces {
    /// Load from an assets root (prepared tree or any parent of the
    /// background dir). First dir + scheme whose six files all exist
    /// wins; errors name the missing files.
    pub fn load_from_assets(root: &Path) -> Result<Self, String> {
        let dirs = candidate_dirs(root);
        for dir in &dirs {
            for scheme in &SCHEMES {
                let paths: Vec<PathBuf> = scheme
                    .iter()
                    .map(|s| dir.join(format!("{s}.png")))
                    .collect();
                if paths.iter().all(|p| p.is_file()) {
                    return Self::decode_all(&paths);
                }
            }
        }
        let missing = dirs
            .iter()
            .find(|d| d.is_dir())
            .map(|d| {
                SCHEMES[0]
                    .iter()
                    .filter(|s| !d.join(format!("{s}.png")).is_file())
                    .map(|s| format!("{s}.png"))
                    .collect::<Vec<_>>()
            })
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| SCHEMES[0].iter().map(|s| format!("{s}.png")).collect());
        let looked: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
        Err(format!(
            "panorama faces not found under {}: missing {} (looked in [{}]; \
             expected panorama_0.png..panorama_5.png or a named-face scheme)",
            root.display(),
            missing.join(", "),
            looked.join(", ")
        ))
    }

    fn decode_all(paths: &[PathBuf]) -> Result<Self, String> {
        let mut textures: [Vec<u8>; 6] = Default::default();
        let mut size = 0u32;
        for (i, path) in paths.iter().enumerate() {
            let bytes =
                std::fs::read(path).map_err(|e| format!("{}: read failed: {e}", path.display()))?;
            let png = decode_png(&bytes)
                .map_err(|e| format!("{}: decode failed: {e}", path.display()))?;
            if png.width != png.height {
                return Err(format!(
                    "{}: face must be square, got {}x{}",
                    path.display(),
                    png.width,
                    png.height
                ));
            }
            if i == 0 {
                size = png.width;
            } else if png.width != size {
                return Err(format!(
                    "{}: face is {}px, expected {size}px",
                    path.display(),
                    png.width
                ));
            }
            textures[i] = png.pixels;
        }
        Ok(Self { textures, size })
    }
}

/// One textured face: corners TL, BL, BR, TR as seen from inside
/// (see module docs), matching `uv`; `face` indexes
/// [`PanoramaFaces::textures`] / [`FACE_ORDER`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    pub corners: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
    pub face: usize,
}

impl Quad {
    /// Winding normal `(c1-c0) × (c2-c1)`, unnormalised (magnitude
    /// `(2·half_extent)²`); points to the centre for panorama quads.
    pub fn normal(&self) -> [f32; 3] {
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let (a, b) = (
            sub(self.corners[1], self.corners[0]),
            sub(self.corners[2], self.corners[1]),
        );
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }
}

/// UVs for TL, BL, BR, TR (v=1 at the image top).
const QUAD_UV: [[f32; 2]; 4] = [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];

fn quad(face: usize, corners: [[f32; 3]; 4]) -> Quad {
    Quad {
        corners,
        uv: QUAD_UV,
        face,
    }
}

/// Six inward-facing quads (texture-index order) for a cube centred
/// on the origin with `half_extent`; non-positive/non-finite → 1.0.
pub fn panorama_quads(half_extent: f32) -> [Quad; 6] {
    let h = if half_extent.is_finite() && half_extent > 0.0 {
        half_extent
    } else {
        1.0
    };
    [
        quad(0, [[h, h, h], [h, -h, h], [-h, -h, h], [-h, h, h]]), // +Z front
        quad(1, [[-h, h, h], [-h, -h, h], [-h, -h, -h], [-h, h, -h]]), // -X west
        quad(2, [[-h, h, -h], [-h, -h, -h], [h, -h, -h], [h, h, -h]]), // -Z back
        quad(3, [[h, h, -h], [h, -h, -h], [h, -h, h], [h, h, h]]), // +X east
        // +Y top: image u east→west, v south→north (module docs).
        quad(4, [[h, h, -h], [h, h, h], [-h, h, h], [-h, h, -h]]),
        // -Y bottom: image u east→west, v north→south.
        quad(5, [[h, -h, h], [h, -h, -h], [-h, -h, -h], [-h, -h, h]]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    #[test]
    fn face_order_covers_all_directions_once() {
        assert_eq!(face_order(), FACE_ORDER);
        let mut rest = FACE_ORDER.to_vec();
        for f in [
            Face::PosX,
            Face::NegX,
            Face::PosY,
            Face::NegY,
            Face::PosZ,
            Face::NegZ,
        ] {
            let at = rest
                .iter()
                .position(|&x| x == f)
                .expect("each direction once");
            rest.remove(at);
        }
        assert!(rest.is_empty());
    }

    #[test]
    fn quads_point_inward_and_lie_on_cube() {
        let mut verts: BTreeMap<[u32; 3], usize> = BTreeMap::new();
        for (i, q) in panorama_quads(2.0).iter().enumerate() {
            assert_eq!(q.face, i);
            let outward = FACE_ORDER[q.face].normal();
            assert!(
                dot(q.normal(), outward) < 0.0,
                "face {} normal not inward",
                q.face
            );
            assert!(
                q.uv.iter().flatten().all(|v| (0.0..=1.0).contains(v)),
                "uv range"
            );
            let mut uvs = q.uv.to_vec();
            uvs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            assert_eq!(uvs, [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);
            for c in &q.corners {
                assert!(c.iter().all(|x| x.abs() == 2.0), "corner {c:?} off cube");
                let key = [
                    u32::from(c[0] > 0.0),
                    u32::from(c[1] > 0.0),
                    u32::from(c[2] > 0.0),
                ];
                *verts.entry(key).or_insert(0) += 1;
            }
        }
        assert_eq!(verts.len(), 8);
        assert!(
            verts.values().all(|&n| n == 3),
            "each vertex shared by 3 faces: {verts:?}"
        );
    }

    #[test]
    fn yaw_zero_monotonic_and_periodic() {
        let tau = std::f32::consts::TAU;
        assert_eq!(yaw_at(0.0), 0.0);
        assert!(
            (yaw_at(PANORAMA_TURN_PERIOD_SECS / 4.0) - std::f32::consts::FRAC_PI_2).abs() < 1e-5
        );
        let mut prev = 0.0;
        for s in [1.0, 60.0, 120.0, 179.0] {
            let y = yaw_at(s);
            assert!(y > prev && y < tau, "not monotonic at {s}s");
            prev = y;
        }
        assert!(
            yaw_at(PANORAMA_TURN_PERIOD_SECS).abs() < 1e-5,
            "period wraps to 0"
        );
        assert!(
            (0.0..tau).contains(&yaw_at(-1.0)),
            "negative wraps into [0, 2pi)"
        );
        assert_eq!(yaw_at(f64::NAN), 0.0);
        assert_eq!(yaw_at(f64::INFINITY), 0.0);
    }

    #[test]
    fn pitch_tilt_vanilla_formula() {
        // Tick 0: sin(0)*25 + 20 = 20 degrees.
        assert!((pitch_at(0.0) - 20.0).abs() < 1e-5);
        // Quarter period: ticks = 400 * pi/2 -> 200*pi ticks = 10*pi s.
        let quarter = 10.0 * std::f64::consts::PI;
        assert!((pitch_at(quarter) - 45.0).abs() < 1e-4);
        // Half period: sin(pi) ~ 0 -> back to 20.
        assert!((pitch_at(2.0 * quarter) - 20.0).abs() < 1e-4);
        // Three-quarter period: sin(3pi/2) = -1 -> -5 degrees.
        assert!((pitch_at(3.0 * quarter) - (-5.0)).abs() < 1e-4);
        assert_eq!(pitch_at(f64::NAN), 0.0);
        assert_eq!(pitch_at(f64::INFINITY), 0.0);
    }

    fn temp_root(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "mc189-panorama-{label}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn load_missing_dir_errors_naming_files() {
        let root = temp_root("missing");
        assert!(!root.exists());
        for setup in [false, true] {
            if setup {
                std::fs::create_dir_all(&root).unwrap(); // existing-but-empty tree
            }
            let err = PanoramaFaces::load_from_assets(&root).unwrap_err();
            assert!(
                err.contains("panorama_0.png") && err.contains("panorama_5.png"),
                "{err}"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Repo vanilla assets (`../../local-assets/vanilla-1.8.9` from
    /// this crate), if prepared; tests using it skip gracefully.
    fn vanilla_root() -> Option<PathBuf> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/vanilla-1.8.9");
        let probe = root.join("assets/minecraft/textures/gui/title/background/panorama_0.png");
        probe.is_file().then_some(root)
    }

    #[test]
    fn load_vanilla_faces_from_repo_assets() {
        let Some(root) = vanilla_root() else { return };
        let faces = PanoramaFaces::load_from_assets(&root).unwrap();
        assert_eq!(faces.size, 256);
        assert!(faces.textures.iter().all(|t| t.len() == 256 * 256 * 4));
        assert!(
            faces.textures.windows(2).all(|w| w[0] != w[1]),
            "six distinct photos"
        );
        let bg = root.join("assets/minecraft/textures/gui/title/background");
        assert_eq!(PanoramaFaces::load_from_assets(&bg).unwrap(), faces);
    }

    #[test]
    fn load_named_face_scheme() {
        let Some(root) = vanilla_root() else { return };
        let faces = PanoramaFaces::load_from_assets(&root).unwrap();
        let src = root.join("assets/minecraft/textures/gui/title/background");
        let tmp = temp_root("named");
        let dst = tmp.join("assets/minecraft/textures/gui/title/background");
        std::fs::create_dir_all(&dst).unwrap();
        for (i, stem) in ["front", "right", "back", "left", "top", "bottom"]
            .iter()
            .enumerate()
        {
            std::fs::copy(
                src.join(format!("panorama_{i}.png")),
                dst.join(format!("{stem}.png")),
            )
            .unwrap();
        }
        let loaded = PanoramaFaces::load_from_assets(&tmp);
        let _ = std::fs::remove_dir_all(&tmp);
        assert_eq!(loaded.unwrap(), faces);
    }
}
