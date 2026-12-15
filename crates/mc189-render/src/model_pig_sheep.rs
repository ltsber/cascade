//! Wave-4 I5 — pig + sheep model tables and pose helper (spec §7).
//!
//! Spec ownership note: §7 places the pig/sheep part tables in this file
//! (`pig_model()`, `sheep_model(sheared)`, `pig_sheep_pose`). The I2 core
//! builder in [`crate::model`] landed first and carries the same tables
//! there; this file defines the §7 tables locally and a test
//! (`tables_match_model_rs`) pins them value-equal to `model::`'s copies
//! so the duplication cannot drift silently. The builder itself
//! ([`crate::model::build_part_mesh`], `PartBox`/`PartPose`, face table,
//! `layer=1` growth rule, painted-front `Ry(pi)` rule) is reused, not
//! forked — see `model.rs` module docs for those conventions.
//!
//! # Derivation evidence (own python/PIL decode, 2026-12-15)
//!
//! Method: alpha occupancy per row + per-face-rect occupancy + dominant
//! colours / exact marker pixels, decoding `entity/pig/pig.png`,
//! `entity/sheep/sheep.png`, `entity/sheep/sheep_fur.png` (all 64x32).
//! Face rects use the spec §4 unfold (size `(dx,dy,dz)`, origin `(u,v)`).
//! "Occ" = opaque share of the face rect.
//!
//! | Part | Size (dx,dy,dz) | Tex off | Conf | Pixel evidence (measured) |
//! |---|---|---|---|---|
//! | Pig head | 8,8,8 | (0,0) pig | **HIGH** (spec MED-HIGH confirmed) | unfold 32x16 cols0-31 rows0-15, all 6 faces occ 100%; eyes near-black `(2,0,1)` at (8,11),(15,11) on north rect (8,8,8,8) = painted front |
//! | Pig snout | 4,3,1 | (16,16) pig | **HIGH** (spec LOW upgraded) | unfold 10x4 cols16-25 rows16-19; every face occ 100% except south 0% (back against head); nostrils dark pink `(145,75,74)`@(17,18), `(156,81,80)`@(20,18) on north rect (17,17,4,3); surrounding pink ~(237-242,186-197,188-197) |
//! | Pig ears | — none — | — | **HIGH (absence)** | 0 opaque pixels outside head+snout+legs+body unfolds (full-image scan). There is no separate ear box in the texture; ear-like painting, if any, is on the head box. No ear `PartBox` emitted (prompt's "ears" resolved against pixels) |
//! | Pig body | 10,16,8 | (28,8) pig | **HIGH** (spec LOW-conflict resolved) | Spec candidate (10,10,16): unfold 52x26 cols28-79 rows8-33 **overflows** 64x32, faces partial (bottom 60%, west 80%, east clips) => rejected. Resolved (10,16,8): unfold 36x24 cols28-63 rows8-31, all faces occ 100%, pink dominant. Axis-swap hypothesis in spec confirmed: dy=16 is the length, dz=8 the height. Base `Rx(-90deg)` => world 10 wide x 8 tall x 16 long, y 6..14 |
//! | Pig legs x4 | 4,6,4 | (0,16) shared | **HIGH** | unfold 16x10 cols0-15 rows16-25; top cols4-11 rows16-19, sides rows20-25, all faces occ 100%; bottom dark `(137,71,70)` hoof shade in (8,16,4,4) |
//! | Pig saddle overlay (Wave-5 §8.4) | 10,16,8 (= body tex dims) | (28,8) on pig_saddle, layer=2 | **HIGH (mapping)** | `pig_saddle.png` 64x32, 106 opaque px all inside the body unfold (28,8,36,24): south rect 48% (= world top under `Rx(-90deg)`, the saddle seat cols53-63 rows20-28), west 12%, east 12% (side straps), top/bottom/north 0%. Unfold-mapped, so the overlay is emitted (not omitted); transparent texels are discarded by the entity alpha test |
//! | Sheep head | 6,6,8 | (0,0) sheep | **HIGH** (spec MED confirmed) | unfold 28x14 cols0-27 rows0-13, all faces occ 100%; eyes `(8,8,8)`@(8,10), `(0,0,0)`@(13,10) on north rect (8,8,6,6); greys ~(215,215,215), north tan `(142,114,94)` face paint |
//! | Sheep body core | 8,16,6 | (28,8) sheep | **MED-HIGH** | Spec candidate (10,16,20): unfold 60x36 cols28-87 rows8-43 overflows, faces <=68% => rejected. Resolved: side strip cols28-55 rows14-29 (28x16 => 2dx+2dz=28, dy=16), top strip rows8-13 => dz=6, dx=8; all faces occ 100%, tan `(193,168,149)`/`(186,157,135)` dominant. Alternative (9,17,5) misplaces every strip boundary by 1px (its west face row 13 is transparent) => rejected. **Unresolved LOW remnant:** extra opaque 2x6 strip cols50-51 rows8-13 in both sheep textures (tan in core, white in fur), outside the (8,16,6) top/bottom rects (cols34-49). Fits a (1,6,1)-ish ear box only with most faces unpainted and no recalled part; ears **omitted, LOW**, Wave-6 screenshot arbiter |
//! | Sheep legs x4 | 4,12,4 | (0,16) shared | **HIGH** | unfold 16x16 cols0-15 rows16-31; top rows16-19, sides rows20-31 (dy=12), all faces occ 100%; bottom/hoof dark `(84,72,63)` |
//! | Sheep wool body | 8,16,6 (= core tex dims) | (28,8) sheep_fur, layer=1 | **HIGH (texture)** | fur alpha rect cols28-55 rows8-29 identical to core, all faces occ 100%, white greys (231-253). Stored size = texture dims; builder `layer=1` growth (+1px/side) makes geometry exactly +2px/axis vs core (the spec "+2/axis (+1/side)" margin) |
//! | Sheep wool head | 6,6,6 | (0,0) sheep_fur, layer=1 | **HIGH (texture)** | fur head: top cols6-17 rows0-5, sides cols0-23 rows6-11 => (6,6,6), all faces occ 100%. Core dims (6,6,8) on fur fail (bottom 75%, west/north/east 66.7%, south 22%) => rejected. Layer=1 growth => 8x8x8 geometry vs core head 6 wide x 6 tall x 8 long |
//! | Sheep wool legs | — none — | — | HIGH (absence by spec) | fur leg rect (0,16) is painted white, but spec §7 wool overlay is body+head only; no wool leg parts emitted |
//!
//! Placement pivots/offsets (px, ground-up) are the recalled vanilla-style
//! values constrained by the measured dims and AABB heights (already
//! carried by `model::pig_model`/`sheep_model`, which this file mirrors
//! and pins by test): pig top 14px (~0.9 blocks), sheep head top 20px
//! (~1.25; wool head top 21px ~1.31 vs 1.3 AABB). Model-overhang vs AABB
//! is vanilla-like, KD-noted per spec §7. Wave 6 screenshot-compare is
//! the arbiter for every LOW row above (sheep 2x6 strip / ears).

use crate::model::{
    quadruped_pose, PartBox, PartPose, PART_BODY, PART_HEAD, PART_LEG_BL, PART_LEG_BR, PART_LEG_FL,
    PART_LEG_FR, PART_SNOUT, PART_WOOL_BODY, PART_WOOL_HEAD, TEX_PIG, TEX_SHEEP, TEX_SHEEP_FUR,
};

#[allow(clippy::too_many_arguments)] // table-row constructor, mirrors PartBox fields
fn pb(
    id: u8,
    offset: [f32; 3],
    size: [f32; 3],
    tex_offset: [u16; 2],
    pivot: [f32; 3],
    rotation: [f32; 3],
    mirror: bool,
    layer: u8,
    texture: &'static str,
) -> PartBox {
    PartBox {
        id,
        offset,
        size,
        tex_offset,
        pivot,
        rotation,
        mirror,
        layer,
        texture,
    }
}

const NO_ROT: [f32; 3] = [0.0, 0.0, 0.0];
const FRONT_PI: [f32; 3] = [0.0, core::f32::consts::PI, 0.0];
const BODY_ROT: [f32; 3] = [-core::f32::consts::FRAC_PI_2, 0.0, 0.0];

/// Pig part table (adult): head, snout, body, 4 legs = 7 boxes, all on
/// `entity/pig/pig`, layer 0. No ear boxes (pixel evidence above).
pub fn pig_model() -> Vec<PartBox> {
    vec![
        pb(
            PART_HEAD,
            [-4.0, 6.0, 6.0],
            [8.0, 8.0, 8.0],
            [0, 0],
            [0.0, 10.0, 8.0],
            FRONT_PI,
            false,
            0,
            TEX_PIG,
        ),
        pb(
            PART_SNOUT,
            [-2.0, 8.0, 14.0],
            [4.0, 3.0, 1.0],
            [16, 16],
            [0.0, 9.5, 14.5],
            FRONT_PI,
            false,
            0,
            TEX_PIG,
        ),
        // Local box centred on the pivot; Rx(-90deg) lays dy(16) along
        // world z and dz(8) along world y => world y 6..14, z -8..8.
        pb(
            PART_BODY,
            [-5.0, 2.0, -4.0],
            [10.0, 16.0, 8.0],
            [28, 8],
            [0.0, 10.0, 0.0],
            BODY_ROT,
            false,
            0,
            TEX_PIG,
        ),
        pb(
            PART_LEG_FL,
            [1.0, 0.0, 3.0],
            [4.0, 6.0, 4.0],
            [0, 16],
            [3.0, 6.0, 5.0],
            NO_ROT,
            false,
            0,
            TEX_PIG,
        ),
        pb(
            PART_LEG_FR,
            [-5.0, 0.0, 3.0],
            [4.0, 6.0, 4.0],
            [0, 16],
            [-3.0, 6.0, 5.0],
            NO_ROT,
            false,
            0,
            TEX_PIG,
        ),
        pb(
            PART_LEG_BL,
            [1.0, 0.0, -7.0],
            [4.0, 6.0, 4.0],
            [0, 16],
            [3.0, 6.0, -5.0],
            NO_ROT,
            false,
            0,
            TEX_PIG,
        ),
        pb(
            PART_LEG_BR,
            [-5.0, 0.0, -7.0],
            [4.0, 6.0, 4.0],
            [0, 16],
            [-3.0, 6.0, -5.0],
            NO_ROT,
            false,
            0,
            TEX_PIG,
        ),
    ]
}

/// Sheep part table (adult): head, body, 4 legs on `entity/sheep/sheep`,
/// plus — unless `sheared` — wool body + wool head overlays (`layer=1`,
/// `entity/sheep/sheep_fur`). Sheep ears omitted (LOW, module docs).
pub fn sheep_model(sheared: bool) -> Vec<PartBox> {
    let mut parts = vec![
        pb(
            PART_HEAD,
            [-3.0, 14.0, 6.0],
            [6.0, 6.0, 8.0],
            [0, 0],
            [0.0, 17.0, 8.0],
            FRONT_PI,
            false,
            0,
            TEX_SHEEP,
        ),
        pb(
            PART_BODY,
            [-4.0, 7.0, -3.0],
            [8.0, 16.0, 6.0],
            [28, 8],
            [0.0, 15.0, 0.0],
            BODY_ROT,
            false,
            0,
            TEX_SHEEP,
        ),
        pb(
            PART_LEG_FL,
            [0.0, 0.0, 3.0],
            [4.0, 12.0, 4.0],
            [0, 16],
            [2.0, 12.0, 5.0],
            NO_ROT,
            false,
            0,
            TEX_SHEEP,
        ),
        pb(
            PART_LEG_FR,
            [-4.0, 0.0, 3.0],
            [4.0, 12.0, 4.0],
            [0, 16],
            [-2.0, 12.0, 5.0],
            NO_ROT,
            false,
            0,
            TEX_SHEEP,
        ),
        pb(
            PART_LEG_BL,
            [0.0, 0.0, -7.0],
            [4.0, 12.0, 4.0],
            [0, 16],
            [2.0, 12.0, -5.0],
            NO_ROT,
            false,
            0,
            TEX_SHEEP,
        ),
        pb(
            PART_LEG_BR,
            [-4.0, 0.0, -7.0],
            [4.0, 12.0, 4.0],
            [0, 16],
            [-2.0, 12.0, -5.0],
            NO_ROT,
            false,
            0,
            TEX_SHEEP,
        ),
    ];
    if !sheared {
        // Wool: stored size = texture dims; layer=1 growth expands the
        // geometry by 1px/side in the builder (world wool body:
        // x +/-5, y 11..19, z +/-9 vs core x +/-4, y 12..18, z +/-8).
        parts.push(pb(
            PART_WOOL_BODY,
            [-4.0, 7.0, -3.0],
            [8.0, 16.0, 6.0],
            [28, 8],
            [0.0, 15.0, 0.0],
            BODY_ROT,
            false,
            1,
            TEX_SHEEP_FUR,
        ));
        parts.push(pb(
            PART_WOOL_HEAD,
            [-3.0, 14.0, 7.0],
            [6.0, 6.0, 6.0],
            [0, 0],
            [0.0, 17.0, 10.0],
            FRONT_PI,
            false,
            1,
            TEX_SHEEP_FUR,
        ));
    }
    parts
}

/// Sheep graze head pitch in radians (head down), spec §6.8 / §7. Mirrors
/// `mc189_sim::animal_goals::GRAZE_HEAD_PITCH` (the Graze goal writes this
/// into `AiContext.head_pitch`, which the I3 bridge copies into
/// `AnimalRenderState.head_pitch`); duplicated as a literal because
/// mc189-render must not depend on mc189-sim. A test pins the value 0.85.
pub const GRAZE_PITCH: f32 = 0.85;

/// Pose for pig/sheep from primitive render-state fields (spec §7:
/// diagonal leg pairs `sin(walk_phase) * 0.65` rad — FL/BR together,
/// FR/BL negated — head yaw/pitch passed through, graze pitch added by
/// the builder to head pitch).
///
/// This is the renderer-side form of spec §7's
/// `pig_sheep_pose(state: &AnimalRenderState)`: mc189-render cannot name
/// the sim's `AnimalRenderState` (no dependency edge render -> sim), so
/// callers pass the fields they need (`walk_phase`, `head_yaw`,
/// `head_pitch`, `is_baby`-derived `scale`). [`pig_sheep_pose_for_state`]
/// is the convenience form taking the baby flag directly. Graze arrives
/// as `head_pitch = GRAZE_PITCH` from the sim Graze goal — pass
/// `graze_pitch = 0.0` then; use the `graze_pitch` argument only when
/// the caller did not already fold grazing into `head_pitch` (the
/// builder sums the two, so passing both would double-apply).
pub fn pig_sheep_pose(
    walk_phase: f64,
    head_yaw: f32,
    head_pitch: f32,
    graze_pitch: f32,
    scale: f32,
) -> PartPose {
    quadruped_pose(walk_phase, head_yaw, head_pitch, graze_pitch, scale)
}

/// Convenience pose from render-state fields: `scale` is the species
/// baby scale (0.5, spec §5) for babies, 1.0 for adults; grazing is
/// carried by `head_pitch` (see [`pig_sheep_pose`] docs).
pub fn pig_sheep_pose_for_state(
    walk_phase: f64,
    head_yaw: f32,
    head_pitch: f32,
    is_baby: bool,
) -> PartPose {
    let scale = if is_baby { 0.5 } else { 1.0 };
    quadruped_pose(walk_phase, head_yaw, head_pitch, 0.0, scale)
}

/// Entity atlas sprite name for the pig saddle overlay texture
/// (`entity/pig/pig_saddle.png`, 64x32; Wave-5 allowlist, spec §1.3/§4).
pub const TEX_PIG_SADDLE: &str = "entity/pig/pig_saddle";

/// Pig saddle overlay parts (Wave-5 spec §8.4): the pig body box
/// duplicated on [`TEX_PIG_SADDLE`] with `layer=2`. Per the I2 layer
/// contract (spec §5), `layer>=2` ⇒ geometry identical to layer 0 with
/// UVs from the stored size — so the saddle seat/straps paint exactly
/// onto the body box and the transparent texels are discarded by the
/// entity alpha test. Pixel evidence: module-doc derivation table
/// (all 106 saddle px unfold-mapped onto the body box, HIGH).
/// Emit these parts only when the pig is saddled (render-side state);
/// the parts are derived from [`pig_model`] so geometry cannot drift.
pub fn pig_saddle_parts() -> Vec<PartBox> {
    let body = pig_model()
        .into_iter()
        .find(|p| p.id == PART_BODY)
        .expect("pig_model carries a body part");
    vec![PartBox {
        layer: 2,
        texture: TEX_PIG_SADDLE,
        ..body
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{build_part_mesh, fits_in_texture, unfold_rect};

    fn rects_any(_name: &str) -> Option<[u16; 4]> {
        Some([0, 0, 64, 64])
    }

    fn build(parts: &[PartBox], pose: &PartPose) -> crate::Mesh {
        build_part_mesh(
            parts, pose, &rects_any, 64, 64, 64, 32, [0.0; 3], 0.0, false,
        )
    }

    fn bbox_px(mesh: &crate::Mesh) -> ([f32; 3], [f32; 3]) {
        let mut mn = [f32::INFINITY; 3];
        let mut mx = [f32::NEG_INFINITY; 3];
        for v in &mesh.vertices {
            for i in 0..3 {
                mn[i] = mn[i].min(v.pos[i] * 16.0);
                mx[i] = mx[i].max(v.pos[i] * 16.0);
            }
        }
        (mn, mx)
    }

    fn only(parts: &[PartBox], id: u8) -> Vec<PartBox> {
        parts.iter().copied().filter(|p| p.id == id).collect()
    }

    /// Spec §4 face rects for a part, recomputed here (builder's table
    /// is private): [top, bottom, west, north, east, south].
    fn face_rects(p: &PartBox) -> [[u32; 4]; 6] {
        let d: Vec<u32> = p.size.iter().map(|s| s.round().max(0.0) as u32).collect();
        let (dx, dy, dz) = (d[0], d[1], d[2]);
        let u = u32::from(p.tex_offset[0]);
        let v = u32::from(p.tex_offset[1]);
        [
            [u + dz, v, dx, dz],
            [u + dz + dx, v, dx, dz],
            [u, v + dz, dz, dy],
            [u + dz, v + dz, dx, dy],
            [u + dz + dx, v + dz, dz, dy],
            [u + 2 * dz + dx, v + dz, dx, dy],
        ]
    }

    #[test]
    fn all_pig_sheep_parts_fit_64x32() {
        let mut all = pig_model();
        all.extend(sheep_model(false));
        all.extend(sheep_model(true));
        for p in &all {
            assert!(
                fits_in_texture(p, 64, 32),
                "part {} size {:?} off {:?} unfold {:?} must fit 64x32",
                p.id,
                p.size,
                p.tex_offset,
                unfold_rect(p)
            );
            for r in face_rects(p) {
                assert!(
                    r[0] + r[2] <= 64 && r[1] + r[3] <= 32,
                    "face rect {r:?} of part {} outside texture",
                    p.id
                );
            }
        }
        // Resolved dims pinned (spec candidates rejected — module docs).
        let pig_body = only(&pig_model(), PART_BODY)[0];
        assert_eq!(pig_body.size, [10.0, 16.0, 8.0]);
        assert_eq!(unfold_rect(&pig_body), [28, 8, 36, 24]);
        let sheep_body = only(&sheep_model(true), PART_BODY)[0];
        assert_eq!(sheep_body.size, [8.0, 16.0, 6.0]);
        assert_eq!(unfold_rect(&sheep_body), [28, 8, 28, 22]);
        let wool_head = only(&sheep_model(false), PART_WOOL_HEAD)[0];
        assert_eq!(wool_head.size, [6.0, 6.0, 6.0]);
        assert_eq!(unfold_rect(&wool_head), [0, 0, 24, 12]);
    }

    #[test]
    fn tables_match_model_rs() {
        // Anti-drift pin: I2's model.rs tables and I5's §7 tables must
        // stay value-identical (see module docs).
        assert_eq!(pig_model(), crate::model::pig_model());
        assert_eq!(sheep_model(true), crate::model::sheep_model(true));
        assert_eq!(sheep_model(false), crate::model::sheep_model(false));
    }

    #[test]
    fn pig_snout_present_no_separate_ear_parts() {
        let parts = pig_model();
        assert_eq!(parts.len(), 7, "head+snout+body+4 legs");
        let snout = only(&parts, PART_SNOUT);
        assert_eq!(snout.len(), 1);
        assert_eq!(snout[0].size, [4.0, 3.0, 1.0]);
        assert_eq!(snout[0].tex_offset, [16, 16]);
        assert_eq!(snout[0].texture, TEX_PIG);
        assert_eq!(snout[0].layer, 0);
        // Snout protrudes 1px in front of the head box (head z 6..14,
        // snout z 14..15).
        let head = only(&parts, PART_HEAD)[0];
        assert_eq!(snout[0].offset[2], head.offset[2] + head.size[2]);
        // Legs: exactly the four leg ids, shared tex rect.
        for id in [PART_LEG_FL, PART_LEG_FR, PART_LEG_BL, PART_LEG_BR] {
            let legs = only(&parts, id);
            assert_eq!(legs.len(), 1, "leg id {id}");
            assert_eq!(legs[0].tex_offset, [0, 16]);
            assert_eq!(legs[0].size, [4.0, 6.0, 4.0]);
        }
        // No ear/other part ids beyond the documented 7 (ears have zero
        // supporting opaque pixels — module docs).
        let mut ids: Vec<u8> = parts.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        assert_eq!(
            ids,
            vec![
                PART_HEAD,
                PART_BODY,
                PART_LEG_FL,
                PART_LEG_FR,
                PART_LEG_BL,
                PART_LEG_BR,
                PART_SNOUT
            ]
        );
        assert!(parts.iter().all(|p| p.texture == TEX_PIG && p.layer == 0));
    }

    #[test]
    fn wool_overlay_larger_than_core_by_spec_margin() {
        // Spec margin: core +2/axis (+1/side) geometry. Builder growth
        // (layer=1) must extend every axis by exactly 1px per side.
        let model = sheep_model(false);
        for (wool_id, core_id) in [(PART_WOOL_BODY, PART_BODY), (PART_WOOL_HEAD, PART_HEAD)] {
            let wool = only(&model, wool_id);
            assert_eq!(wool.len(), 1);
            assert_eq!(wool[0].layer, 1);
            assert_eq!(wool[0].texture, TEX_SHEEP_FUR);
            // Same part ungrown (layer flipped to 0) vs grown (layer 1):
            // bbox must grow by exactly 1px on every side of every axis.
            let mut ungrown = wool.clone();
            ungrown[0].layer = 0;
            let (gmn, gmx) = bbox_px(&build(&ungrown, &PartPose::default()));
            let (wmn, wmx) = bbox_px(&build(&wool, &PartPose::default()));
            for i in 0..3 {
                assert!(
                    (wmn[i] - (gmn[i] - 1.0)).abs() < 1e-3,
                    "wool id {wool_id} axis {i} min {} vs ungrown {}",
                    wmn[i],
                    gmn[i]
                );
                assert!(
                    (wmx[i] - (gmx[i] + 1.0)).abs() < 1e-3,
                    "wool id {wool_id} axis {i} max {} vs ungrown {}",
                    wmx[i],
                    gmx[i]
                );
            }
            let _ = core_id;
        }
        // Grown wool body vs core body, exact world boxes (px).
        let (cmn, cmx) = bbox_px(&build(&only(&model, PART_BODY), &PartPose::default()));
        let (wmn, wmx) = bbox_px(&build(&only(&model, PART_WOOL_BODY), &PartPose::default()));
        assert_eq!(cmn, [-4.0, 12.0, -8.0]);
        assert_eq!(cmx, [4.0, 18.0, 8.0]);
        assert_eq!(wmn, [-5.0, 11.0, -9.0]);
        assert_eq!(wmx, [5.0, 19.0, 9.0]);
        // Sheared: no overlay parts, no fur texture anywhere.
        let sheared = sheep_model(true);
        assert!(sheared.iter().all(|p| p.layer == 0));
        assert!(sheared.iter().all(|p| p.texture == TEX_SHEEP));
        assert_eq!(sheared.len(), 6);
        assert_eq!(model.len(), 8);
    }

    #[test]
    fn graze_pitch_moves_head_down_vertex_check() {
        assert_eq!(GRAZE_PITCH, 0.85);
        let parts = sheep_model(true);
        let head_idx = parts.iter().position(|p| p.id == PART_HEAD).unwrap();
        let leg_idx = parts.iter().position(|p| p.id == PART_LEG_FL).unwrap();
        let neutral = build(&parts, &pig_sheep_pose_for_state(0.0, 0.0, 0.0, false));
        // Graze via head_pitch (the sim Graze goal path) ...
        let grazed = build(
            &parts,
            &pig_sheep_pose_for_state(0.0, 0.0, GRAZE_PITCH, false),
        );
        // ... and via the PartPose graze_pitch field (builder sums them).
        let grazed_field = build(&parts, &pig_sheep_pose(0.0, 0.0, 0.0, GRAZE_PITCH, 1.0));
        assert_eq!(grazed, grazed_field, "head_pitch vs graze_pitch field");

        fn head_slice(m: &crate::Mesh, head_idx: usize) -> &[crate::Vertex] {
            &m.vertices[head_idx * 24..head_idx * 24 + 24]
        }
        // Pitch is a rotation about the in-box head pivot (0,17,8)px:
        // the front-top corner (neutral y=20px, z=10px after the base
        // Ry(pi) about the pivot) must drop
        // substantially, while the rear-top corner swings up — so the
        // head bbox max-y rises even though the face pitches down.
        // (Asserting on bbox max-y would test the wrong thing.)
        let n_head = head_slice(&neutral, head_idx);
        let g_head = head_slice(&grazed, head_idx);
        let front_top = n_head
            .iter()
            .position(|v| {
                (v.pos[1] - 20.0 / 16.0).abs() < 1e-4 && (v.pos[2] - 10.0 / 16.0).abs() < 1e-4
            })
            .expect("neutral front-top head corner");
        assert!(
            g_head[front_top].pos[1] < n_head[front_top].pos[1] - 0.05,
            "graze must pitch head front down: neutral {:?} vs graze {:?} (blocks)",
            n_head[front_top].pos,
            g_head[front_top].pos
        );
        let n_max_y = n_head.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max);
        let g_max_y = g_head.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max);
        assert!(
            g_max_y > n_max_y,
            "rear-top corner swings up about in-box pivot: {n_max_y} -> {g_max_y}"
        );
        // Front of the head (max local z in neutral) also drops:
        // at yaw 0 world z == local z (blocks).
        let front = |m: &crate::Mesh| {
            head_slice(m, head_idx)
                .iter()
                .max_by(|a, b| a.pos[2].partial_cmp(&b.pos[2]).unwrap())
                .unwrap()
                .pos
        };
        assert!(
            front(&grazed)[1] < front(&neutral)[1] - 0.05,
            "head front must drop under graze pitch"
        );
        // Legs and body are untouched by head pitch.
        for k in 0..24 {
            assert_eq!(
                grazed.vertices[leg_idx * 24 + k].pos,
                neutral.vertices[leg_idx * 24 + k].pos,
                "leg vertex {k} must not move under graze"
            );
        }
    }

    #[test]
    fn leg_swing_diagonal_pairs_from_walk_phase() {
        let p = pig_sheep_pose(core::f64::consts::FRAC_PI_2, 0.0, 0.0, 0.0, 1.0);
        assert!((p.leg_swing[0] - 0.65).abs() < 1e-5, "FL {p:?}");
        assert!((p.leg_swing[3] - 0.65).abs() < 1e-5, "BR == FL");
        assert!((p.leg_swing[1] + 0.65).abs() < 1e-5, "FR == -FL");
        assert!((p.leg_swing[2] + 0.65).abs() < 1e-5, "BL == -FL");
        let idle = pig_sheep_pose(0.0, 0.0, 0.0, 0.0, 1.0);
        assert_eq!(idle.leg_swing, [0.0; 4]);
        let nan = pig_sheep_pose(f64::NAN, 0.0, 0.0, 0.0, 1.0);
        assert_eq!(nan.leg_swing, [0.0; 4], "non-finite phase reads as 0");
        // Baby scale via the state convenience form.
        assert_eq!(pig_sheep_pose_for_state(0.0, 0.0, 0.0, true).scale, 0.5);
        assert_eq!(pig_sheep_pose_for_state(0.0, 0.0, 0.0, false).scale, 1.0);
        // Leg swing actually moves leg vertices (vertex check at
        // walk_phase = pi/2, swings at max).
        let parts = pig_model();
        let rest = build(&parts, &pig_sheep_pose(0.0, 0.0, 0.0, 0.0, 1.0));
        let swung = build(
            &parts,
            &pig_sheep_pose(core::f64::consts::FRAC_PI_2, 0.0, 0.0, 0.0, 1.0),
        );
        assert_ne!(rest.vertices, swung.vertices, "swing must move verts");
        // Diagonal pair agreement: FL (idx of PART_LEG_FL) max |pos|
        // delta equals BR's, FR equals BL's (symmetric pivots/sizes).
        let delta = |mesh_a: &crate::Mesh, mesh_b: &crate::Mesh, idx: usize| -> f32 {
            (0..24)
                .map(|k| {
                    let a = mesh_a.vertices[idx * 24 + k].pos;
                    let b = mesh_b.vertices[idx * 24 + k].pos;
                    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
                })
                .fold(0.0f32, f32::max)
        };
        let idx = |id: u8| parts.iter().position(|p| p.id == id).unwrap();
        let d_fl = delta(&rest, &swung, idx(PART_LEG_FL));
        let d_br = delta(&rest, &swung, idx(PART_LEG_BR));
        let d_fr = delta(&rest, &swung, idx(PART_LEG_FR));
        let d_bl = delta(&rest, &swung, idx(PART_LEG_BL));
        assert!(d_fl > 0.01 && d_fr > 0.01, "legs move: {d_fl} {d_fr}");
        assert!(
            (d_fl - d_br).abs() < 1e-4,
            "FL/BR diagonal pair: {d_fl} vs {d_br}"
        );
        assert!(
            (d_fr - d_bl).abs() < 1e-4,
            "FR/BL diagonal pair: {d_fr} vs {d_bl}"
        );
    }

    #[test]
    fn pig_saddle_overlay_is_body_box_layer2() {
        // Wave-5 §8.4: one overlay part, body geometry, layer 2.
        let saddle = pig_saddle_parts();
        assert_eq!(saddle.len(), 1);
        let s = saddle[0];
        assert_eq!(s.id, PART_BODY);
        assert_eq!(s.layer, 2);
        assert_eq!(s.texture, "entity/pig/pig_saddle");
        assert_eq!(s.texture, TEX_PIG_SADDLE);
        assert!(
            crate::atlas::ENTITY_ATLAS_ALLOWLIST.contains(&TEX_PIG_SADDLE),
            "pig_saddle resolves in the entity atlas allowlist (I1)"
        );
        assert!(fits_in_texture(&s, 64, 32), "saddle unfold must fit 64x32");
        // Geometry identical to the core body box (layer>=2 contract):
        // every vertex position matches the layer-0 body part; only
        // layer/texture differ.
        let body = only(&pig_model(), PART_BODY)[0];
        assert_eq!(s.offset, body.offset);
        assert_eq!(s.size, body.size);
        assert_eq!(s.tex_offset, body.tex_offset);
        assert_eq!(s.pivot, body.pivot);
        assert_eq!(s.rotation, body.rotation);
        let ms = build(&saddle, &PartPose::default());
        let mb = build(std::slice::from_ref(&body), &PartPose::default());
        assert_eq!(ms.vertices.len(), 24);
        for (a, b) in ms.vertices.iter().zip(mb.vertices.iter()) {
            assert_eq!(a.pos, b.pos, "layer-2 geometry == layer-0 geometry");
        }
    }
}
