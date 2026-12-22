//! World dropped-item entities: per-frame meshes for the shared
//! `DropStore` (block-break drops, laid eggs, container overflow).
//!
//! Every dropped entity renders as one of two shapes:
//!
//! - a **mini block cube** (0.25 scale) textured with the block's
//!   per-face sprites at the stack's metadata (the same
//!   [`texture_name_for`] table the chunk mesher and the HUD iso icon
//!   use), spun around Y by the entity's age;
//! - a **flat item billboard**: one camera-facing quad carrying the
//!   item sprite (`items/<stem>`, resolved like the HUD flat icon:
//!   known renames first, then the registry short name).
//!
//! Both bob vertically with age (vanilla's sine hover). Meshes are
//! built in world space and drawn by `play.rs` as a single batched
//! `CutoutMipped` submission per frame (the block atlas holds both
//! `blocks/` and `items/` sprites), so the per-frame cost is one mesh
//! per visible entity plus one draw call. Visibility is bounded:
//! entities within [`DROP_RENDER_DISTANCE`] blocks are sorted
//! nearest-first (id as the deterministic tie-break) and at most
//! [`DROP_VISIBLE_CAP`] are meshed.

use mc189_core::{BlockId, BlockState, ItemId};
use mc189_registry::VanillaRegistry;
use mc189_render::atlas::AtlasIndex;
use mc189_render::mesher::{texture_name_for, FaceDir};
use mc189_render::{Mesh, Vertex};
use mc189_sim::drop_store::{DropEntity, DROP_DESPAWN_TICKS};

/// Side length of a dropped item in blocks (vanilla's 0.25 item
/// render scale).
pub const DROP_ITEM_SIZE: f32 = 0.25;
/// Half extent shared by the mini block cube and the flat billboard.
const DROP_HALF: f32 = DROP_ITEM_SIZE * 0.5;
/// Entities farther than this (3D distance, blocks) from the camera
/// are not meshed. Same 64-block cull the animal renderer uses.
pub const DROP_RENDER_DISTANCE: f64 = 64.0;
/// Upper bound on item-entity meshes per frame, nearest first. Each
/// mesh is at most 24 vertices (block cube) so the frame's item
/// geometry stays bounded at 128 * 24 = 3072 vertices.
pub const DROP_VISIBLE_CAP: usize = 128;
/// Degrees of Y spin per tick (2 deg/tick = 40 deg/s at 20 Hz).
pub const DROP_SPIN_DEG_PER_TICK: f32 = 2.0;

/// Camera basis in world space: `(right, up, forward)`, matching
/// [`crate::hand::camera_basis`]. The flat item quad is built from
/// `right`/`up` so it always faces the camera.
pub type CameraBasis = ([f32; 3], [f32; 3], [f32; 3]);

/// Ticks since the entity spawned. [`DropEntity`] carries no explicit
/// age: the store spawns every entity with [`DROP_DESPAWN_TICKS`] and
/// counts that field down each tick, so age is the countdown's
/// complement (saturating for externally shortened fuses).
pub fn drop_age_ticks(despawn_ticks_left: u32) -> u32 {
    DROP_DESPAWN_TICKS.saturating_sub(despawn_ticks_left)
}

/// Vertical bob offset in blocks at `age_ticks`: vanilla's
/// `sin(age / 10) * 0.1 + 0.1` hover, applied to the entity centre.
pub fn bob_offset(age_ticks: u32) -> f32 {
    0.1 + 0.1 * (age_ticks as f32 / 10.0).sin()
}

/// Y spin angle in degrees at `age_ticks` (wraps every 180 ticks).
pub fn spin_degrees(age_ticks: u32) -> f32 {
    (age_ticks as f32 * DROP_SPIN_DEG_PER_TICK) % 360.0
}

/// Atlas sprite key (`items/<stem>`, no extension) for a flat item,
/// or `None` for block items (they render as cubes) and unknown ids.
pub fn item_sprite_name(item: u16) -> Option<String> {
    if u8::try_from(item).is_ok() {
        return None;
    }
    match item_sprite_stem_override(item) {
        Some(stem) => Some(format!("items/{stem}")),
        None => VanillaRegistry::item(ItemId::new(item)).map(|def| format!("items/{}", def.name)),
    }
}

/// Registry items whose sprite file stem differs from the registry
/// short name (the same rename table the HUD flat icon uses).
fn item_sprite_stem_override(item: u16) -> Option<&'static str> {
    Some(match item {
        325 => "bucket_empty",
        326 => "bucket_water",
        327 => "bucket_lava",
        335 => "bucket_milk",
        386 => "book_writable",
        387 => "book_written",
        403 => "book_enchanted",
        395 => "map_empty",
        358 => "map_filled",
        340 => "book_normal",
        _ => return None,
    })
}

/// Indices into `entities` of the entities to mesh this frame:
/// those within `max_dist` of `cam`, nearest first, at most `cap`.
/// Ties reduce by entity id then store index, so the selection is
/// deterministic for a given store order.
pub fn select_visible(
    entities: &[DropEntity],
    cam: [f64; 3],
    max_dist: f64,
    cap: usize,
) -> Vec<usize> {
    if cap == 0 {
        return Vec::new();
    }
    let max_sq = max_dist * max_dist;
    let mut candidates: Vec<(f64, u32, usize)> = entities
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let dx = e.pos[0] - cam[0];
            let dy = e.pos[1] - cam[1];
            let dz = e.pos[2] - cam[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            (dist_sq.is_finite() && dist_sq <= max_sq).then_some((dist_sq, e.id, i))
        })
        .collect();
    candidates.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    candidates.truncate(cap);
    candidates.into_iter().map(|(_, _, i)| i).collect()
}

/// Build the world-space mesh for one dropped entity at `age_ticks`:
/// mini block cube for block items, camera-facing sprite quad for flat
/// items. `light` is the `[block, sky]` nibble pair of the entity's
/// cell. Block faces and the item sprite resolve against `atlas`
/// (missing sprites fall back to `missingno`).
pub fn build_drop_mesh(
    entity: &DropEntity,
    age_ticks: u32,
    basis: CameraBasis,
    light: [u8; 2],
    atlas: &AtlasIndex,
) -> Mesh {
    let bob = bob_offset(age_ticks);
    let center = [
        entity.pos[0] as f32,
        entity.pos[1] as f32 + bob,
        entity.pos[2] as f32,
    ];
    match u8::try_from(entity.item) {
        Ok(block_id) => build_block_cube(
            block_id,
            (entity.damage & 0xF) as u8,
            center,
            spin_degrees(age_ticks).to_radians(),
            light,
            atlas,
        ),
        Err(_) => {
            let sprite = item_sprite_name(entity.item);
            let rect = resolve_rect(atlas, sprite.as_deref().unwrap_or("missingno"));
            build_item_billboard(rect, center, basis, light, atlas.width, atlas.height)
        }
    }
}

fn resolve_rect(index: &AtlasIndex, name: &str) -> [u16; 4] {
    index
        .get(name)
        .or_else(|| index.get("missingno"))
        .unwrap_or([0, 0, 1, 1])
}

fn shade_color(shade: f32) -> [u8; 4] {
    let v = (shade.clamp(0.0, 1.0) * 255.0).round() as u8;
    [v, v, v, 255]
}

fn normal_i8(n: [f32; 3]) -> [i8; 3] {
    [
        (n[0].clamp(-1.0, 1.0) * 127.0).round() as i8,
        (n[1].clamp(-1.0, 1.0) * 127.0).round() as i8,
        (n[2].clamp(-1.0, 1.0) * 127.0).round() as i8,
    ]
}

/// Rotate around world Y (Minecraft yaw sense: +Z turns toward -X for
/// a positive angle, matching `forward = (-sin yaw, 0, cos yaw)`).
fn rotate_y(v: [f32; 3], sin: f32, cos: f32) -> [f32; 3] {
    [v[0] * cos - v[2] * sin, v[1], v[0] * sin + v[2] * cos]
}

/// Face order shared with the hand cube: `[+X, -X, +Y, -Y, +Z, -Z]`,
/// matching [`FaceDir`] `[East, West, Up, Down, South, North]`.
const FACE_DIRS: [FaceDir; 6] = [
    FaceDir::East,
    FaceDir::West,
    FaceDir::Up,
    FaceDir::Down,
    FaceDir::South,
    FaceDir::North,
];

/// Local cube corners per face (signs for local x/y/z), wound CCW seen
/// from outside; same table as the first-person held-item cube.
const FACE_CORNERS: [[[f32; 3]; 4]; 6] = [
    // +X
    [
        [1.0, -1.0, 1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
        [1.0, 1.0, 1.0],
    ],
    // -X
    [
        [-1.0, -1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [-1.0, 1.0, 1.0],
        [-1.0, 1.0, -1.0],
    ],
    // +Y
    [
        [-1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, -1.0],
    ],
    // -Y
    [
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, -1.0, 1.0],
        [-1.0, -1.0, 1.0],
    ],
    // +Z
    [
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
        [-1.0, 1.0, 1.0],
    ],
    // -Z
    [
        [1.0, -1.0, -1.0],
        [-1.0, -1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [1.0, 1.0, -1.0],
    ],
];

/// Outward normal per face in local coords (same order as
/// [`FACE_CORNERS`]).
const FACE_NORMALS: [[f32; 3]; 6] = [
    [1.0, 0.0, 0.0],
    [-1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, -1.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.0, 0.0, -1.0],
];

/// Unit UV per face corner (`[0,0]` bottom-left .. `[1,1]` top-right,
/// cv = 0 at the sprite bottom).
const FACE_UVS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

fn build_block_cube(
    block_id: u8,
    meta: u8,
    center: [f32; 3],
    spin_rad: f32,
    light: [u8; 2],
    atlas: &AtlasIndex,
) -> Mesh {
    let state = BlockState::new(BlockId(block_id), meta);
    let (sin, cos) = spin_rad.sin_cos();
    let mut mesh = Mesh::empty();
    for (fi, dir) in FACE_DIRS.iter().enumerate() {
        let rect = resolve_rect(atlas, texture_name_for(state, *dir));
        let color = shade_color(dir.shade());
        let normal = normal_i8(rotate_y(FACE_NORMALS[fi], sin, cos));
        let base = mesh.vertices.len() as u32;
        for (ci, corner) in FACE_CORNERS[fi].iter().enumerate() {
            let local = rotate_y(
                [
                    corner[0] * DROP_HALF,
                    corner[1] * DROP_HALF,
                    corner[2] * DROP_HALF,
                ],
                sin,
                cos,
            );
            let world = [
                center[0] + local[0],
                center[1] + local[1],
                center[2] + local[2],
            ];
            let [cu, cv] = FACE_UVS[ci];
            mesh.vertices.push(Vertex::new(
                world,
                color,
                crate::hand::uv_in_rect(rect, atlas.width, atlas.height, cu, cv),
                light,
                normal,
            ));
        }
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    mesh
}

fn build_item_billboard(
    rect: [u16; 4],
    center: [f32; 3],
    (right, up, forward): CameraBasis,
    light: [u8; 2],
    atlas_w: u32,
    atlas_h: u32,
) -> Mesh {
    // The quad's normal points back along the view direction, toward
    // the camera (right x up = -forward in the camera basis).
    let normal = normal_i8([-forward[0], -forward[1], -forward[2]]);
    // (right, up, u, v) -- bottom-left .. top-left, CCW from camera.
    let corners: [(f32, f32, f32, f32); 4] = [
        (-1.0, -1.0, 0.0, 0.0),
        (1.0, -1.0, 1.0, 0.0),
        (1.0, 1.0, 1.0, 1.0),
        (-1.0, 1.0, 0.0, 1.0),
    ];
    let mut mesh = Mesh::empty();
    for (rx, ry, cu, cv) in corners {
        let world = [
            center[0] + right[0] * rx * DROP_HALF + up[0] * ry * DROP_HALF,
            center[1] + right[1] * rx * DROP_HALF + up[1] * ry * DROP_HALF,
            center[2] + right[2] * rx * DROP_HALF + up[2] * ry * DROP_HALF,
        ];
        mesh.vertices.push(Vertex::new(
            world,
            [255, 255, 255, 255],
            crate::hand::uv_in_rect(rect, atlas_w, atlas_h, cu, cv),
            light,
            normal,
        ));
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_sim::drop_store::DROP_DESPAWN_TICKS;
    use std::collections::BTreeMap;

    fn entity(id: u32, item: u16, pos: [f64; 3]) -> DropEntity {
        DropEntity {
            id,
            pos,
            vel: [0.0; 3],
            item,
            damage: 0,
            count: 1,
            max_stack: 64,
            pickup_delay_ticks: 0,
            despawn_ticks_left: DROP_DESPAWN_TICKS,
        }
    }

    fn test_atlas() -> AtlasIndex {
        let mut rects = BTreeMap::new();
        for (i, name) in [
            "blocks/stone",
            "blocks/dirt",
            "items/egg",
            "items/apple",
            "missingno",
        ]
        .iter()
        .enumerate()
        {
            rects.insert(
                (*name).to_string(),
                [((i % 4) * 16) as u16, ((i / 4) * 16) as u16, 16, 16],
            );
        }
        AtlasIndex {
            rects,
            width: 64,
            height: 64,
            skipped: Vec::new(),
        }
    }

    fn basis_yaw0() -> CameraBasis {
        // hand::camera_basis(0, 0): forward +Z, right -X, up +Y.
        ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0])
    }

    fn assert_near(a: f32, b: f32, what: &str) {
        assert!((a - b).abs() < 1e-5, "{what}: {a} vs {b}");
    }

    #[test]
    fn bob_and_spin_follow_age() {
        // Vanilla hover: sin(age/10)*0.1 + 0.1.
        assert_near(bob_offset(0), 0.1, "bob at 0");
        assert_near(bob_offset(10), 0.1 + 0.1 * 1.0f32.sin(), "bob at 10");
        assert_near(bob_offset(20), 0.1 + 0.1 * 2.0f32.sin(), "bob at 20");
        assert!(bob_offset(0) <= 0.2 + 1e-6 && bob_offset(0) >= -1e-6);
        // Bounded to [0, 0.2] over a full phase sweep.
        for age in 0..200 {
            let b = bob_offset(age);
            assert!((0.0..=0.2 + 1e-5).contains(&b), "bob range at {age}: {b}");
        }

        // 2 deg/tick = 40 deg/s, wrapping at 360.
        assert_near(spin_degrees(0), 0.0, "spin at 0");
        assert_near(spin_degrees(20), 40.0, "one second");
        assert_near(spin_degrees(90), 180.0, "half turn");
        assert_near(spin_degrees(180), 0.0, "wrapped");
        assert_near(spin_degrees(185), 10.0, "wrapped past");

        // Age is the despawn countdown's complement.
        assert_eq!(drop_age_ticks(DROP_DESPAWN_TICKS), 0);
        assert_eq!(drop_age_ticks(DROP_DESPAWN_TICKS - 25), 25);
        assert_eq!(drop_age_ticks(DROP_DESPAWN_TICKS + 5), 0);
    }

    #[test]
    fn block_cube_has_six_quads_around_center() {
        let atlas = test_atlas();
        let e = entity(1, 1, [2.0, 64.0, -3.0]);
        let light = [11, 15];
        // Age 0: no spin, so every vertex stays inside the axis-aligned
        // 0.25 cube around the (bobbed) entity centre.
        let mesh = build_drop_mesh(&e, 0, basis_yaw0(), light, &atlas);
        assert_eq!(mesh.vertices.len(), 24, "six faces x four corners");
        assert_eq!(mesh.indices.len(), 36, "six faces x two triangles");
        assert!(mesh
            .indices
            .iter()
            .all(|&i| (i as usize) < mesh.vertices.len()));
        let center = [2.0, 64.0 + bob_offset(0), -3.0];
        for v in &mesh.vertices {
            for (axis, c) in center.iter().enumerate() {
                assert!(
                    (v.pos[axis] - c).abs() <= DROP_HALF + 1e-6,
                    "vertex {axis} outside the 0.25 cube"
                );
            }
            assert_eq!(v.light, light, "cell light carried");
        }
        // Up face keeps its +Y normal at rest.
        assert!(mesh.vertices.iter().any(|v| v.normal == [0, 127, 0]));

        // Spun: the cube rotates rigidly, so every corner keeps its
        // distance to the centre (half-diagonal) and the up normal.
        let age = 7;
        let spun = build_drop_mesh(&e, age, basis_yaw0(), light, &atlas);
        assert_eq!(spun.vertices.len(), 24);
        let center = [2.0, 64.0 + bob_offset(age), -3.0];
        let corner_radius = DROP_HALF * 3.0f32.sqrt();
        for v in &spun.vertices {
            let dx = v.pos[0] - center[0];
            let dy = v.pos[1] - center[1];
            let dz = v.pos[2] - center[2];
            assert_near(
                (dx * dx + dy * dy + dz * dz).sqrt(),
                corner_radius,
                "rigid corner radius",
            );
        }
        assert!(spun.vertices.iter().any(|v| v.normal == [0, 127, 0]));
    }

    #[test]
    fn flat_item_billboard_faces_camera() {
        let atlas = test_atlas();
        let e = entity(2, 344, [0.0, 70.0, 0.0]);
        let mesh = build_drop_mesh(&e, 0, basis_yaw0(), [3, 9], &atlas);
        assert_eq!(mesh.vertices.len(), 4);
        assert_eq!(mesh.indices, vec![0, 1, 2, 0, 2, 3]);
        let center_y = 70.0 + bob_offset(0);
        for v in &mesh.vertices {
            // right/up span X/Y: the quad stays in the z = 0 plane.
            assert_near(v.pos[2], 0.0, "plane z");
            assert!((v.pos[0] - 0.0).abs() <= DROP_HALF + 1e-6);
            assert!((v.pos[1] - center_y).abs() <= DROP_HALF + 1e-6);
            assert_eq!(v.normal, [0, 0, -127], "normal toward the camera");
            assert_eq!(v.light, [3, 9]);
        }
        // Corners span the full 0.25 quad.
        let xs: Vec<f32> = mesh.vertices.iter().map(|v| v.pos[0]).collect();
        assert_near(
            xs.iter().cloned().fold(f32::MIN, f32::max),
            DROP_HALF,
            "max x",
        );
        assert_near(
            xs.iter().cloned().fold(f32::MAX, f32::min),
            -DROP_HALF,
            "min x",
        );
    }

    #[test]
    fn select_visible_nearest_first_capped_and_range_limited() {
        let entities = vec![
            entity(1, 1, [5.0, 0.0, 0.0]),
            entity(2, 1, [1.0, 0.0, 0.0]),
            entity(3, 1, [3.0, 0.0, 0.0]),
            entity(4, 1, [2.0, 0.0, 0.0]),
            entity(5, 1, [4.0, 0.0, 0.0]),
            entity(9, 1, [100.0, 0.0, 0.0]),
        ];
        assert_eq!(
            select_visible(&entities, [0.0; 3], 64.0, 3),
            vec![1, 3, 2],
            "nearest first, capped"
        );
        assert_eq!(
            select_visible(&entities, [0.0; 3], 64.0, 128),
            vec![1, 3, 2, 4, 0],
            "out-of-range entity excluded"
        );
        assert!(select_visible(&entities, [0.0; 3], 64.0, 0).is_empty());

        // Distance ties reduce by id (then store index).
        let tied = vec![
            entity(7, 1, [0.0, 0.0, 2.0]),
            entity(3, 1, [2.0, 0.0, 0.0]),
            entity(5, 1, [0.0, 2.0, 0.0]),
        ];
        assert_eq!(select_visible(&tied, [0.0; 3], 64.0, 3), vec![1, 2, 0]);
    }

    #[test]
    fn item_sprite_names_follow_hud_flat_icon() {
        assert_eq!(item_sprite_name(1), None, "block items are cubes");
        assert_eq!(item_sprite_name(344).as_deref(), Some("items/egg"));
        assert_eq!(item_sprite_name(260).as_deref(), Some("items/apple"));
        assert_eq!(item_sprite_name(297).as_deref(), Some("items/bread"));
        assert_eq!(
            item_sprite_name(325).as_deref(),
            Some("items/bucket_empty"),
            "registry 'bucket' renamed to its sprite file"
        );
        assert_eq!(item_sprite_name(263).as_deref(), Some("items/coal"));
    }
}
