//! GL adapter for `super::panorama`: pack the six faces into the
//! renderer's single atlas and build `mc189_render::Mesh` quads for
//! `draw_mesh` at the title screen.
//!
//! Grid (pixel space): 3 cols x 2 rows, canvas `3*size` x `2*size`
//! (768x512 at 256px). Face `i` (`FACE_ORDER` order) is at column
//! `i % 3`, pixel row `i / 3` (row 0 = top): faces 0-2 top, 3-5 below.
//!
//! Flip/v (verified): `AtlasImage` pixels are first-row-top
//! (`lib.rs:29-32`); `GlowRenderer::set_atlas` flips on upload
//! (`glow_renderer.rs:688` -> `flip_vertical:135-143`, out row `y` =
//! src `height-1-y`; doc `:133-134`: GL row 0 is v=0/the bottom), so
//! `v_gl = 1 - v_pixel` (mesher `sprite_uv`, `mesher.rs:612-620`).
//! `Quad` uv already uses that GL convention (`v=1` = top) and
//! `tiles` store GL `[u0,v0,u1,v1]`, `v0 < v1`, so `quad_to_mesh`
//! lerps directly (no flip here — that would double-flip): pixel
//! row 0 occupies GL v `[0.5,1]`, row 1 `[0,0.5]`; quad `(0,1)` ->
//! tile `(u0,v1)`. Tiles are exact cells (no half-texel inset).

use super::panorama::{panorama_quads, pitch_at, yaw_at, PanoramaFaces, Quad};
use mc189_render::{AtlasImage, Mesh, Vertex};

/// Faces packed into one [`AtlasImage`] + per-face GL uv rects
/// (`tiles[i] = [u0,v0,u1,v1]`, `v=1` top, `v0 < v1`).
/// Feed `image` to `Renderer::set_atlas`; draw [`panorama_meshes`].
#[derive(Debug, Clone, PartialEq)]
pub struct PackedPanorama {
    pub image: AtlasImage,
    pub tiles: [[f32; 4]; 6],
}

/// Pack `faces` into the 3x2 atlas above. `size` 0 is treated as 1;
/// short texture bytes stay transparent black (well-formed input is
/// `size*size*4` RGBA per face, top row first).
pub fn pack(faces: &PanoramaFaces) -> PackedPanorama {
    let size = faces.size.max(1);
    let (width, height) = (3 * size, 2 * size);
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let mut tiles = [[0.0f32; 4]; 6];
    for (i, tex) in faces.textures.iter().enumerate() {
        let (col, row) = (i as u32 % 3, i as u32 / 3);
        let (u, v) = (col as f32 / 3.0, 0.5 - row as f32 * 0.5);
        tiles[i] = [u, v, u + 1.0 / 3.0, v + 0.5];
        for y in 0..size {
            let src = (y * size * 4) as usize;
            let dst = (((row * size + y) * width + col * size) * 4) as usize;
            if let Some(r) = tex.get(src..src + (size * 4) as usize) {
                pixels[dst..dst + r.len()].copy_from_slice(r);
            }
        }
    }
    PackedPanorama {
        image: AtlasImage {
            width,
            height,
            pixels,
        },
        tiles,
    }
}

fn norm_u16(x: f32) -> u16 {
    let x = if x.is_finite() { x } else { 0.0 };
    (x.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// `Quad::normal` (inward, unnormalised) scaled to i8 (±127);
/// degenerate/non-finite -> `[0; 3]`. Unused by the v1 shader.
fn inward_normal(quad: &Quad) -> [i8; 3] {
    let n = quad.normal();
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if !len.is_finite() || len == 0.0 {
        return [0; 3];
    }
    let c = |x: f32| ((x / len) * 127.0).round().clamp(-127.0, 127.0) as i8;
    [c(n[0]), c(n[1]), c(n[2])]
}

/// One quad -> mesh: corners as-is, indices `[0,1,2,0,2,3]`, light
/// `[15,15]`, inward i8 normal, uv = tile-remap of `quad.uv`
/// (`*65535` rounded). Vertex colour carries the vanilla vertical
/// shading by cube height: corners below the equator (cube y < 0)
/// at 64, corners above at white (side faces get the gradient;
/// the top face stays white, the bottom face stays 64).
/// `face > 5` clamps to tile 5.
pub fn quad_to_mesh(quad: &Quad, packed: &PackedPanorama) -> Mesh {
    let [u0, v0, u1, v1] = packed.tiles[quad.face.min(5)];
    let normal = inward_normal(quad);
    let vertices = quad
        .corners
        .iter()
        .zip(quad.uv.iter())
        .map(|(pos, uv)| {
            let uv = [
                norm_u16(u0 + uv[0] * (u1 - u0)),
                norm_u16(v0 + uv[1] * (v1 - v0)),
            ];
            let shade = if pos[1] < 0.0 { 64 } else { 255 };
            Vertex::new(*pos, [shade, shade, shade, 255], uv, [15, 15], normal)
        })
        .collect();
    Mesh::new(vertices, vec![0, 1, 2, 0, 2, 3])
}

/// Six meshes for a cube centred at the origin (camera at centre);
/// `half_extent` follows `panorama_quads` (bad -> 1.0).
pub fn panorama_meshes(packed: &PackedPanorama, half_extent: f32) -> [Mesh; 6] {
    let quads = panorama_quads(half_extent);
    std::array::from_fn(|i| quad_to_mesh(&quads[i], packed))
}

/// `Camera` yaw (degrees) matching `panorama::yaw_at`: in
/// `[0,360)`, increasing, wrapping each turn period (non-finite -> 0).
/// Sign: yaw 0 faces +Z (face 0), 90 -X (1), 180 -Z (2), 270 +X (3),
/// so elapsed time walks faces 0->1->2->3; negate for reverse turn.
pub fn camera_yaw_degrees(elapsed_secs: f64) -> f32 {
    yaw_at(elapsed_secs).to_degrees()
}

/// `Camera` pitch (degrees) matching `panorama::pitch_at`:
/// the vanilla tilt `sin(ticks/400)*25 + 20` (tick = 1/20 s),
/// positive looking down in this crate's convention.
pub fn camera_pitch_degrees(elapsed_secs: f64) -> f32 {
    pitch_at(elapsed_secs)
}

/// Vertical FOV (degrees) reproducing vanilla's 256x256 panorama
/// viewport crop. Vanilla renders the cube at 120 degrees FOV
/// (square aspect) into a 256x256 texture, then stretches the
/// centred crop `f = 120 / max(scaled_w, scaled_h)` (texture
/// half-span `120 * min(scaled_w, scaled_h) / (256 * max(...))`
/// on the short axis) over the screen. The short-axis half-span
/// fraction `h` of the square frustum becomes the screen's
/// short-axis half-angle: vertical when landscape
/// (`120 * scaled_h / (256 * scaled_w)`), giving
/// `2*atan(2*h*tan(60deg))`; portrait is the constant
/// `2*atan(2*(120/256)*tan(60deg))` (~116.7 degrees), and square
/// uses the same formula.
pub fn panorama_fov_degrees(scaled_w: u32, scaled_h: u32) -> f32 {
    let (w, h) = (scaled_w.max(1) as f64, scaled_h.max(1) as f64);
    let half_span = if w >= h {
        120.0 * h / (256.0 * w)
    } else {
        120.0 / 256.0
    };
    (2.0 * (2.0 * half_span * 60f64.to_radians().tan()).atan()).to_degrees() as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panorama::{pitch_at, yaw_at, FACE_ORDER, PANORAMA_TURN_PERIOD_SECS};
    use mc189_render::Camera;

    fn synthetic_faces(size: u32) -> PanoramaFaces {
        let mut textures: [Vec<u8>; 6] = Default::default();
        for (i, tex) in textures.iter_mut().enumerate() {
            for p in 0..size * size {
                tex.push((i as u32 * 41 + p * 7) as u8);
                tex.push((i as u32 * 29 + p * 13 + 3) as u8);
                tex.push(200u32.wrapping_sub(i as u32 * 17 + p) as u8);
                tex.push(255);
            }
        }
        PanoramaFaces { textures, size }
    }

    fn px(img: &AtlasImage, x: u32, y: u32) -> [u8; 4] {
        let at = (((y * img.width) + x) * 4) as usize;
        img.pixels[at..at + 4].try_into().unwrap()
    }

    #[test]
    fn pack_dims_tiles_pixels() {
        let big = pack(&synthetic_faces(256));
        assert_eq!((big.image.width, big.image.height), (768, 512));
        assert_eq!(big.image.pixels.len(), 768 * 512 * 4);
        assert!(big.image.validate().is_ok());
        let faces = synthetic_faces(2);
        let packed = pack(&faces);
        assert_eq!((packed.image.width, packed.image.height), (6, 4));
        assert_eq!(packed.tiles[0], [0.0, 0.5, 1.0 / 3.0, 1.0]);
        assert_eq!(packed.tiles[5], [2.0 / 3.0, 0.0, 1.0, 0.5]);
        for (i, t) in packed.tiles.iter().enumerate() {
            let inside = (0.0..=1.0).contains(&t[0]) && t[0] < t[2] && t[2] <= 1.0;
            assert!(
                inside && (0.0..=1.0).contains(&t[1]) && t[1] < t[3] && t[3] <= 1.0,
                "tile {i}"
            );
            for b in &packed.tiles[i + 1..] {
                let disjoint = t[0] >= b[2] || b[0] >= t[2] || t[1] >= b[3] || b[1] >= t[3];
                assert!(disjoint, "overlap {t:?} {b:?}");
            }
            let (ox, oy) = ((i as u32 % 3) * 2, (i as u32 / 3) * 2);
            assert_eq!(
                px(&packed.image, ox, oy),
                faces.textures[i][0..4],
                "face {i}"
            );
            assert_eq!(px(&packed.image, ox + 1, oy + 1), faces.textures[i][12..16]);
        }
    }

    fn near_u16(got: u16, expect: f32) {
        let e = (expect * 65535.0).round() as i32;
        assert!((got as i32 - e).abs() <= 1, "uv {got} vs {e}");
    }

    #[test]
    fn quad_mesh_uv_endpoints_and_inward_normal() {
        let packed = pack(&synthetic_faces(2));
        let meshes = panorama_meshes(&packed, 3.0);
        for (i, (quad, mesh)) in panorama_quads(3.0).iter().zip(meshes.iter()).enumerate() {
            assert_eq!(mesh, &quad_to_mesh(quad, &packed), "face {i}");
            assert_eq!(mesh.indices, [0, 1, 2, 0, 2, 3]);
            let attrs_ok = mesh.vertices.iter().zip(quad.corners.iter()).all(|(v, p)| {
                // Vanilla vertical shading by cube height.
                let shade = if p[1] < 0.0 { 64 } else { 255 };
                &v.pos == p && v.color == [shade, shade, shade, 255] && v.light == [15, 15]
            });
            assert!(attrs_ok, "face {i} attrs");
            let t = packed.tiles[i];
            near_u16(mesh.vertices[0].uv[0], t[0]); // quad (0,1) -> (u0,v1)
            near_u16(mesh.vertices[0].uv[1], t[3]);
            near_u16(mesh.vertices[2].uv[0], t[2]); // quad (1,0) -> (u1,v0)
            near_u16(mesh.vertices[2].uv[1], t[1]);
            let n = mesh.vertices[0].normal;
            let dot: i32 = n
                .iter()
                .zip(FACE_ORDER[i].normal())
                .map(|(a, b)| *a as i32 * b as i32)
                .sum();
            assert!(dot < 0, "face {i} normal {n:?} not inward");
            assert_eq!(n.iter().map(|x| x.unsigned_abs()).max(), Some(127));
            assert!(mesh.vertices.iter().all(|v| v.normal == n));
        }
    }

    #[test]
    fn camera_pitch_matches_vanilla_tilt() {
        assert_eq!(camera_pitch_degrees(0.0), 20.0);
        let quarter = 10.0 * std::f64::consts::PI;
        assert!((camera_pitch_degrees(quarter) - 45.0).abs() < 1e-3);
        assert!((camera_pitch_degrees(3.0 * quarter) + 5.0).abs() < 1e-3);
        assert_eq!(camera_pitch_degrees(f64::NAN), 0.0);
        for t in [0.0, 1.0, 33.0, 100.0] {
            assert_eq!(camera_pitch_degrees(t), pitch_at(t), "t={t}");
        }
    }

    #[test]
    fn panorama_fov_matches_vanilla_crop() {
        // 427x240 (1280x720 at GUI scale 3): half-span 120*240/(256*427).
        let fov = panorama_fov_degrees(427, 240);
        assert!((fov - 84.8).abs() < 0.2, "fov {fov}");
        // Square and portrait take the constant branch: 116.7 degrees.
        for (w, h) in [(320, 320), (240, 427), (1, 1)] {
            let fov = panorama_fov_degrees(w, h);
            assert!((fov - 116.7).abs() < 0.2, "{w}x{h} fov {fov}");
        }
        // Wider window -> narrower vertical FOV (crop heuristic).
        assert!(panorama_fov_degrees(854, 240) < panorama_fov_degrees(427, 240));
    }

    #[test]
    fn camera_yaw_matches_yaw_at_monotonic_wraps() {
        let period = PANORAMA_TURN_PERIOD_SECS;
        assert_eq!(camera_yaw_degrees(0.0), 0.0);
        for t in [0.0, 1.0, 60.0, 150.0, 179.0, -1.0, 12345.0] {
            assert_eq!(camera_yaw_degrees(t), yaw_at(t).to_degrees(), "t={t}");
            assert!((0.0..360.0).contains(&camera_yaw_degrees(t)), "range t={t}");
        }
        let mut prev = 0.0;
        for t in [1.0, 15.0, 30.0, period / 4.0 - 1.0] {
            let y = camera_yaw_degrees(t);
            assert!(y > prev, "monotonic t={t}");
            prev = y;
        }
        assert!((camera_yaw_degrees(period / 4.0) - 90.0).abs() < 1e-3);
        assert!(camera_yaw_degrees(period).abs() < 1e-3, "wraps");
        assert!((camera_yaw_degrees(period + period / 4.0) - 90.0).abs() < 1e-3);
        assert_eq!(camera_yaw_degrees(f64::NAN), 0.0);
        // Sign: quarter turns face FACE_ORDER[0..4] in order.
        for (q, face) in FACE_ORDER[..4].iter().enumerate() {
            let cam = Camera {
                yaw: camera_yaw_degrees(period * q as f64 / 4.0),
                ..Default::default()
            };
            let fwd = cam.forward();
            assert!(
                fwd.iter()
                    .zip(face.normal())
                    .all(|(a, b)| (a - b).abs() < 1e-4),
                "q{q}"
            );
        }
    }
}
