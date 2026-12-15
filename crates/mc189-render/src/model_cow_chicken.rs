//! Wave-4 I6 species surface for cow + chicken (spec
//! `docs/waves/wave-04-spec.md` §8): the pixel-derived part tables'
//! canonical re-exports, the cow/chicken pose helpers (chicken
//! fall-flap + idle peck), and the §8 derivation-gate evidence table.
//!
//! Spec ownership note: §8 places the cow/chicken part tables in
//! this file (`cow_model()`, `chicken_model()`, pose helpers). The
//! I2 core builder in [`crate::model`] landed first and carries the
//! same tables there; this file defines the §8 tables locally and a
//! test (`tables_match_model_rs`) pins them value-equal to
//! `model::`'s copies so the duplication cannot drift silently
//! (same pattern as I5's `model_pig_sheep.rs`). The builder itself
//! (`build_part_mesh`, `PartBox`/`PartPose`, painted-front /
//! base-rotation conventions) is reused, not forked — see
//! `model.rs` module docs.
//!
//! # Derivation evidence (I6 own decode, 2026-12-15)
//!
//! Method: Pillow decode of the runtime 64x32 PNGs
//! (`entity/cow/cow.png`, `entity/chicken.png` — runtime-only, never
//! committed, spec F1); per-face-rect alpha occupancy + dominant
//! colours for every candidate unfold, plus an exhaustive
//! "opaque-but-uncovered pixel" sweep over both textures. Unfold
//! arithmetic: width `2*dx+2*dz`, height `dz+dy`, must fit 64x32.
//! The sweep found exactly six opaque pixels covered by no resolved
//! unfold — cow `(63,0)` and chicken `(36,3..=7)` pale-yellow — so
//! no texture rect remains for a cow muzzle box or a chicken tail
//! box (see deviations).
//!
//! | Part | Resolved size (dx,dy,dz) | Tex | Conf | Pixel evidence (this decode) |
//! |---|---|---|---|---|
//! | Cow head | 8,8,6 | (0,0) | HIGH | all 6 faces 100% opaque; eyes pure black (6,9),(13,9) + nostrils (8,12),(11,12) on north rect (6,6,8,8). Spec candidate (8,8,8) rejected: its faces are 75–100% (west/north 75%) |
//! | Cow muzzle | — (painted, no box) | on head | MED-HIGH | pink (253,179,179)/(206,145,145) wraps the head front corners at (2..4,7..9) west and (15..16,7..9) east; nostrils are the black px above. No separate tex rect exists (sweep, below) ⇒ **deviation from a separate muzzle/nose part**: muzzle painting only |
//! | Cow horns x2 | 1,3,1 | (22,0) shared | HIGH dims / LOW tilt | all faces 100%; grey px rows0–3 cols22–25 (top (84,84,84) at (23,0)). Base Rz -/+0.35 by side is RECALL (kept from `model.rs`) |
//! | Cow body | 12,18,10 | (18,4) | HIGH | all faces 100%; unfold 44x28 exactly fills cols18–61 rows4–31. Spec candidate (10,20,14)@(18,4) rejected: unfold 48x34 overflows 64x32 and side faces are 70% |
//! | Cow legs x4 | 4,12,4 | (0,16) shared | HIGH | all faces 100%; hoof-dark (25,25,25) row31 cols0–11 (+ (86,86,86) at 13–14) |
//! | Cow udder | 5,6,1 | (52,0) | LOW | top/bottom/west/north 100% pink (247,175,175) frame, centre (206,145,145)/(150,106,106); east+south 0% (attachment faces). Spec candidate (6,4,6)@(52,0) overflows (24x10 past x=64). One stray pink px at (63,0) sits outside this unfold; slab placement under the rear belly is recalled geometry — Wave-6 arbiter |
//! | Chicken body | 6,8,6 | (0,9) | HIGH | all faces 100% white/grey (211/226); no tail rect remains (see deviations) |
//! | Chicken head | 4,6,3 | (0,0) | MED-HIGH | top 100%, west/north/east/south 100%, bottom 0% (neck attachment); eyes black (3,4),(6,4) on north rect; red wattle spill (255,0,0) at (4..5,7..8) on north. Spec candidate (5,6,5) rejected: faces 40–93% |
//! | Chicken beak | 4,2,2 | (14,0) | HIGH | all faces 100%; orange-tan (193,147,67) top/west/north, (150,114,52) bottom/east/south. Spec offset (14,4) rejected — that rect is the wattle |
//! | Chicken wattle | 4,2,2 | (14,4) | MED-HIGH | top/west/north/east 100% pure red (255,0,0); bottom+south 0% (attachment). Spec candidate (2,2,1)@(14,7) rejected: faces 0–100% mixed |
//! | Chicken wings x2 | 1,4,6 | (24,13) | HIGH | all faces 100% (top (30,13,1,6), sides rows19–22 cols24–37). Spec offset (0,22) rejected: 0–16% faces. One shared tex rect; the two wing parts mirror each other, pivot at the top inner edge for roll flap |
//! | Chicken legs x2 | 1,2,1 | (32,0) shared | LOW-MED | pale yellow (224,204,105): top (33,0) 100%, west/north/east 100%; south+bottom 0%. Spec candidate (1,3,1)@(17,13) rejected (top 0%, faces 66%). Unresolved: separate pale 1x5 line at col36 rows3–7 fits no unfold — not modelled, flagged LOW |
//!
//! Deviations recorded, never silently guessed (spec §8 gate):
//! - **Cow muzzle/nose**: no separate part — the muzzle is painted on
//!   the head box (evidence above); a separate box would need a tex
//!   rect that does not exist in the 64x32 texture.
//! - **Chicken tail**: no part — every opaque chicken pixel is
//!   accounted for by the resolved unfolds except the col36 line;
//!   cols38–63 rows13–22 and all of rows23–31 are fully transparent,
//!   so there is no tail texture rect. Tail feathers, if any, are
//!   painted on the body box. Wave-6 screenshot-compare is arbiter.
//! - **Babies**: uniform `pose.scale = baby_scale (0.5)` only. The
//!   §5 "×1.35 head-parts" baby ratio cannot be expressed by the
//!   `model.rs` builder (no head-group scale in `PartPose`), so it
//!   is not applied here; recorded as a deviation (spec R-7).
//!
//! Placement pivots/offsets are the `model.rs` tables' recalled
//! vanilla-style values constrained by the measured dims above;
//! nothing LOW is presented as confirmed.

use crate::model::{
    PartBox, PartPose, PART_BEAK, PART_BODY, PART_HEAD, PART_HORN_LEFT, PART_HORN_RIGHT,
    PART_LEG_BL, PART_LEG_BR, PART_LEG_FL, PART_LEG_FR, PART_UDDER, PART_WATTLE, PART_WING_LEFT,
    PART_WING_RIGHT, TEX_CHICKEN, TEX_COW,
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

/// Cow part table (adult): head (8,8,6), horns, body (12,18,10)
/// with `Rx(-90deg)` layout (world y 12..22, z +/-9), 4 legs, and
/// the LOW-confidence udder slab on `entity/cow/cow`. Muzzle is
/// painted on the head box (module docs) — no separate part.
pub fn cow_model() -> Vec<PartBox> {
    vec![
        pb(
            PART_HEAD,
            [-4.0, 15.0, 7.0],
            [8.0, 8.0, 6.0],
            [0, 0],
            [0.0, 19.0, 9.0],
            FRONT_PI,
            false,
            0,
            TEX_COW,
        ),
        pb(
            PART_BODY,
            [-6.0, 8.0, -5.0],
            [12.0, 18.0, 10.0],
            [18, 4],
            [0.0, 17.0, 0.0],
            BODY_ROT,
            false,
            0,
            TEX_COW,
        ),
        pb(
            PART_LEG_FL,
            [2.0, 0.0, 5.0],
            [4.0, 12.0, 4.0],
            [0, 16],
            [4.0, 12.0, 7.0],
            NO_ROT,
            false,
            0,
            TEX_COW,
        ),
        pb(
            PART_LEG_FR,
            [-6.0, 0.0, 5.0],
            [4.0, 12.0, 4.0],
            [0, 16],
            [-4.0, 12.0, 7.0],
            NO_ROT,
            false,
            0,
            TEX_COW,
        ),
        pb(
            PART_LEG_BL,
            [2.0, 0.0, -9.0],
            [4.0, 12.0, 4.0],
            [0, 16],
            [4.0, 12.0, -7.0],
            NO_ROT,
            false,
            0,
            TEX_COW,
        ),
        pb(
            PART_LEG_BR,
            [-6.0, 0.0, -9.0],
            [4.0, 12.0, 4.0],
            [0, 16],
            [-4.0, 12.0, -7.0],
            NO_ROT,
            false,
            0,
            TEX_COW,
        ),
        // Horn base tilt Rz -/+0.35 (RECALL-LOW) composed after Ry(pi):
        // +x horn tilts its top toward +x, mirrored -x horn outward.
        pb(
            PART_HORN_LEFT,
            [2.0, 23.0, 9.5],
            [1.0, 3.0, 1.0],
            [22, 0],
            [2.5, 23.0, 10.0],
            [0.0, core::f32::consts::PI, -0.35],
            false,
            0,
            TEX_COW,
        ),
        pb(
            PART_HORN_RIGHT,
            [-3.0, 23.0, 9.5],
            [1.0, 3.0, 1.0],
            [22, 0],
            [-2.5, 23.0, 10.0],
            [0.0, core::f32::consts::PI, 0.35],
            true,
            0,
            TEX_COW,
        ),
        pb(
            PART_UDDER,
            [-2.5, 6.0, -9.0],
            [5.0, 6.0, 1.0],
            [52, 0],
            [0.0, 9.0, -8.5],
            NO_ROT,
            false,
            0,
            TEX_COW,
        ),
    ]
}

/// Chicken part table (adult): body (6,8,6)@(0,9) on 2px legs, head
/// (4,6,3), beak/wattle (4,2,2) stacked at (14,0)/(14,4), wings
/// (1,4,6)@(24,13) pivoted at the top inner edge for flap roll,
/// legs (1,2,1)@(32,0) with `Ry(pi)` so their painted north faces
/// point front (+z), all on `entity/chicken`. No tail part (module
/// docs — no tex rect exists for one).
pub fn chicken_model() -> Vec<PartBox> {
    vec![
        pb(
            PART_BODY,
            [-3.0, 2.0, -3.0],
            [6.0, 8.0, 6.0],
            [0, 9],
            [0.0, 6.0, 0.0],
            NO_ROT,
            false,
            0,
            TEX_CHICKEN,
        ),
        pb(
            PART_HEAD,
            [-2.0, 8.0, 2.0],
            [4.0, 6.0, 3.0],
            [0, 0],
            [0.0, 10.0, 3.0],
            FRONT_PI,
            false,
            0,
            TEX_CHICKEN,
        ),
        pb(
            PART_BEAK,
            [-2.0, 11.0, 5.0],
            [4.0, 2.0, 2.0],
            [14, 0],
            [0.0, 12.0, 6.0],
            FRONT_PI,
            false,
            0,
            TEX_CHICKEN,
        ),
        pb(
            PART_WATTLE,
            [-2.0, 9.0, 5.0],
            [4.0, 2.0, 2.0],
            [14, 4],
            [0.0, 10.0, 6.0],
            FRONT_PI,
            false,
            0,
            TEX_CHICKEN,
        ),
        pb(
            PART_WING_LEFT,
            [3.0, 5.0, -3.0],
            [1.0, 4.0, 6.0],
            [24, 13],
            [3.0, 9.0, 0.0],
            NO_ROT,
            false,
            0,
            TEX_CHICKEN,
        ),
        pb(
            PART_WING_RIGHT,
            [-4.0, 5.0, -3.0],
            [1.0, 4.0, 6.0],
            [24, 13],
            [-3.0, 9.0, 0.0],
            NO_ROT,
            true,
            0,
            TEX_CHICKEN,
        ),
        pb(
            PART_LEG_FL,
            [1.0, 0.0, -0.5],
            [1.0, 2.0, 1.0],
            [32, 0],
            [1.5, 2.0, 0.0],
            FRONT_PI,
            false,
            0,
            TEX_CHICKEN,
        ),
        pb(
            PART_LEG_FR,
            [-2.0, 0.0, -0.5],
            [1.0, 2.0, 1.0],
            [32, 0],
            [-1.5, 2.0, 0.0],
            FRONT_PI,
            false,
            0,
            TEX_CHICKEN,
        ),
    ]
}

/// Chicken wing-flap amplitude in radians (spec §8: `sin(tick*0.6)*0.9`).
pub const CHICKEN_FLAP_AMPLITUDE: f32 = 0.9;
/// Chicken peck dip amplitude in radians (spec §8: 0.5).
pub const CHICKEN_PECK_PITCH: f32 = 0.5;
/// Deterministic peck cycle length in ticks (spec §8: ~every 60–180
/// ticks via tick hash; `model::chicken_pose` uses a fixed 150-tick
/// cycle with no rng in render).
pub const CHICKEN_PECK_CYCLE_TICKS: u64 = 150;

/// Render-state `falling` rule (mirrors `AnimalRenderState::falling`
/// in mc189-sim `animals.rs`: airborne and moving down). Exposed here
/// so the play.rs caller can feed [`chicken_pose`] from a render
/// snapshot's `vel_y`/`on_ground`-equivalent fields without the
/// render crate depending on the sim crate.
pub fn chicken_falling(vel_y: f64, on_ground: bool) -> bool {
    !on_ground && vel_y < 0.0
}

/// Pose scale for an age class: adults 1.0, babies `baby_scale`
/// (0.5, spec §5/§8). Uniform only — see the baby head-ratio
/// deviation in the module docs.
pub fn species_scale(is_baby: bool) -> f32 {
    if is_baby {
        0.5
    } else {
        1.0
    }
}

/// Cow pose (spec §8: head neutral): diagonal quadruped gait
/// `sin(walk_phase)*0.65` on FL/BR negated on FR/BL, head yaw/pitch
/// passed through, no graze, no wing roll (`model::quadruped_pose`).
pub fn cow_pose(walk_phase: f64, head_yaw: f32, head_pitch: f32, scale: f32) -> PartPose {
    crate::model::quadruped_pose(walk_phase, head_yaw, head_pitch, 0.0, scale)
}

/// Chicken pose (spec §8): wing flap `sin(tick*0.6)*0.9` **only**
/// while `falling` (0 otherwise — wings rotate out/under roll about
/// their own pivots in the builder), plus the deterministic idle
/// peck dip. Legs swing symmetrically on slots 0/1 (the FL/FR ids
/// the chicken legs use). Delegates to `model::chicken_pose`, whose
/// constants are pinned against [`CHICKEN_FLAP_AMPLITUDE`] /
/// [`CHICKEN_PECK_PITCH`] / [`CHICKEN_PECK_CYCLE_TICKS`] by tests.
pub fn chicken_pose(
    walk_phase: f64,
    head_yaw: f32,
    head_pitch: f32,
    falling: bool,
    tick: u64,
    scale: f32,
) -> PartPose {
    crate::model::chicken_pose(walk_phase, head_yaw, head_pitch, falling, tick, scale)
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

    fn find(parts: &[PartBox], id: u8) -> &PartBox {
        parts
            .iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("part id {id} present"))
    }

    fn count_id(parts: &[PartBox], id: u8) -> usize {
        parts.iter().filter(|p| p.id == id).count()
    }

    #[test]
    fn tables_match_model_rs() {
        // Anti-drift pin: I2's model.rs tables and I6's §8 tables must
        // stay value-identical (see module docs).
        assert_eq!(cow_model(), crate::model::cow_model());
        assert_eq!(chicken_model(), crate::model::chicken_model());
    }

    #[test]
    fn uv_bounds_all_cow_chicken_parts_fit_64x32() {
        for model in [cow_model(), chicken_model()] {
            for p in &model {
                assert!(
                    fits_in_texture(p, 64, 32),
                    "part id {} tex {:?} size {:?} off {:?} unfold {:?} must fit 64x32",
                    p.id,
                    p.texture,
                    p.size,
                    p.tex_offset,
                    unfold_rect(p)
                );
                let [u, v, w, h] = unfold_rect(p);
                assert!(u as u32 + w as u32 <= 64 && v as u32 + h as u32 <= 32);
            }
        }
        // Resolved-dims spot pins (derivation table above).
        let cow = cow_model();
        assert_eq!(find(&cow, PART_HEAD).size, [8.0, 8.0, 6.0]);
        assert_eq!(find(&cow, PART_HEAD).tex_offset, [0, 0]);
        assert_eq!(find(&cow, PART_BODY).size, [12.0, 18.0, 10.0]);
        assert_eq!(find(&cow, PART_BODY).tex_offset, [18, 4]);
        assert_eq!(unfold_rect(find(&cow, PART_BODY)), [18, 4, 44, 28]);
        assert_eq!(find(&cow, PART_UDDER).size, [5.0, 6.0, 1.0]);
        assert_eq!(find(&cow, PART_UDDER).tex_offset, [52, 0]);
        let chicken = chicken_model();
        assert_eq!(find(&chicken, PART_BODY).size, [6.0, 8.0, 6.0]);
        assert_eq!(find(&chicken, PART_BODY).tex_offset, [0, 9]);
        assert_eq!(find(&chicken, PART_HEAD).size, [4.0, 6.0, 3.0]);
        assert_eq!(find(&chicken, PART_BEAK).size, [4.0, 2.0, 2.0]);
        assert_eq!(find(&chicken, PART_BEAK).tex_offset, [14, 0]);
        assert_eq!(find(&chicken, PART_WATTLE).tex_offset, [14, 4]);
        assert_eq!(find(&chicken, PART_WING_LEFT).tex_offset, [24, 13]);
        assert_eq!(
            unfold_rect(find(&chicken, PART_WING_LEFT)),
            [24, 13, 14, 10]
        );
        assert_eq!(find(&chicken, PART_LEG_FL).size, [1.0, 2.0, 1.0]);
        assert_eq!(find(&chicken, PART_LEG_FL).tex_offset, [32, 0]);
    }

    #[test]
    fn cow_parts_present_no_separate_muzzle_part() {
        let cow = cow_model();
        // head + body + 4 legs + 2 horns + udder = 9 parts.
        assert_eq!(cow.len(), 9);
        assert_eq!(count_id(&cow, PART_HEAD), 1);
        assert_eq!(count_id(&cow, PART_BODY), 1);
        assert_eq!(count_id(&cow, PART_HORN_LEFT), 1);
        assert_eq!(count_id(&cow, PART_HORN_RIGHT), 1);
        assert_eq!(count_id(&cow, PART_UDDER), 1);
        for id in [PART_LEG_FL, PART_LEG_FR, PART_LEG_BL, PART_LEG_BR] {
            assert_eq!(count_id(&cow, id), 1, "leg id {id}");
            assert_eq!(find(&cow, id).size, [4.0, 12.0, 4.0]);
            assert_eq!(find(&cow, id).tex_offset, [0, 16]);
        }
        assert!(find(&cow, PART_HORN_RIGHT).mirror, "right horn mirrored");
        assert!(!find(&cow, PART_HORN_LEFT).mirror);
        for p in &cow {
            assert_eq!(p.texture, TEX_COW);
            assert_eq!(p.layer, 0);
        }
        // Mesh vertex/index counts: 24 verts / 36 indices per box.
        let m = build(&cow, &PartPose::default());
        assert_eq!(m.vertices.len(), cow.len() * 24);
        assert_eq!(m.indices.len(), cow.len() * 36);
    }

    #[test]
    fn chicken_wing_parts_exist_and_no_tail_part() {
        let chicken = chicken_model();
        // body + head + beak + wattle + 2 wings + 2 legs = 8 parts.
        // No tail part: no tex rect exists for one (module docs).
        assert_eq!(chicken.len(), 8);
        for id in [
            PART_BODY,
            PART_HEAD,
            PART_BEAK,
            PART_WATTLE,
            PART_WING_LEFT,
            PART_WING_RIGHT,
        ] {
            assert_eq!(count_id(&chicken, id), 1, "part id {id}");
        }
        // Chicken legs ride the FL/FR ids (2 legs, not 4).
        assert_eq!(count_id(&chicken, PART_LEG_FL), 1);
        assert_eq!(count_id(&chicken, PART_LEG_FR), 1);
        assert_eq!(count_id(&chicken, PART_LEG_BL), 0);
        assert_eq!(count_id(&chicken, PART_LEG_BR), 0);
        let wing_l = find(&chicken, PART_WING_LEFT);
        let wing_r = find(&chicken, PART_WING_RIGHT);
        assert_eq!(wing_l.size, [1.0, 4.0, 6.0]);
        assert_eq!(wing_r.size, [1.0, 4.0, 6.0]);
        assert_eq!(wing_l.tex_offset, [24, 13]);
        assert_eq!(wing_r.tex_offset, [24, 13]);
        assert!(!wing_l.mirror);
        assert!(wing_r.mirror, "right (-x) wing mirrored");
        // Wing pivots sit at the top inner edge of each wing box
        // (flap roll axis), on opposite sides of the 6px-wide body.
        assert_eq!(wing_l.pivot, [3.0, 9.0, 0.0]);
        assert_eq!(wing_r.pivot, [-3.0, 9.0, 0.0]);
        for p in &chicken {
            assert_eq!(p.texture, TEX_CHICKEN);
            assert_eq!(p.layer, 0);
        }
    }

    #[test]
    fn fall_flap_pose_rotates_wings_only_while_falling() {
        let chicken = chicken_model();
        // Angle assert: flap follows sin(tick*0.6)*0.9 while falling,
        // exactly 0 on the ground (tick 13: sin(7.8) ~ 0.998).
        let falling = chicken_pose(0.0, 0.0, 0.0, true, 13, 1.0);
        let expected = (13.0f64 * 0.6).sin() as f32 * CHICKEN_FLAP_AMPLITUDE;
        assert!(
            (falling.wing_roll - expected).abs() < 1e-6,
            "wing_roll {} vs expected {}",
            falling.wing_roll,
            expected
        );
        assert!(falling.wing_roll.abs() > 0.8, "flap near peak at tick 13");
        let grounded = chicken_pose(0.0, 0.0, 0.0, false, 13, 1.0);
        assert_eq!(grounded.wing_roll, 0.0, "no flap unless falling");

        // Vertex assert: wing_roll moves wing verts, leaves body alone.
        let rest = build(&chicken, &PartPose::default());
        let flapped = build(&chicken, &falling);
        let wing_idx = chicken
            .iter()
            .position(|p| p.id == PART_WING_LEFT)
            .expect("left wing");
        let (a, b) = (wing_idx * 24, wing_idx * 24 + 24);
        assert!(
            rest.vertices[a..b]
                .iter()
                .zip(flapped.vertices[a..b].iter())
                .any(|(x, y)| x.pos != y.pos),
            "fall-flap must move left-wing vertices"
        );
        let rwing_idx = chicken
            .iter()
            .position(|p| p.id == PART_WING_RIGHT)
            .expect("right wing");
        let (ra, rb) = (rwing_idx * 24, rwing_idx * 24 + 24);
        assert!(
            rest.vertices[ra..rb]
                .iter()
                .zip(flapped.vertices[ra..rb].iter())
                .any(|(x, y)| x.pos != y.pos),
            "fall-flap must move right-wing vertices (mirrored roll)"
        );
        // Body is parts[0]: untouched by wing roll.
        for k in 0..24 {
            assert_eq!(
                rest.vertices[k].pos, flapped.vertices[k].pos,
                "body vert {k}"
            );
        }
        // Grounded pose at a non-peck tick reproduces the rest mesh
        // in the wings (peck off at tick 1000 % 150 = 100).
        let grounded_mesh = build(&chicken, &chicken_pose(0.0, 0.0, 0.0, false, 1000, 1.0));
        assert_eq!(grounded_mesh, rest, "grounded chicken pose == rest pose");
    }

    #[test]
    fn chicken_peck_dips_head_pitch_on_deterministic_cycle() {
        // Peak of the peck bump: cycle tick 6 of 150 -> sin(pi/2)*0.5.
        let pecked = chicken_pose(0.0, 0.0, 0.0, false, 150 * 3 + 6, 1.0);
        assert!(
            (pecked.head_pitch - CHICKEN_PECK_PITCH).abs() < 1e-5,
            "peck peak {} vs {}",
            pecked.head_pitch,
            CHICKEN_PECK_PITCH
        );
        // Quiet phase of the same cycle: no dip.
        let quiet = chicken_pose(0.0, 0.0, 0.0, false, 150 * 3 + 60, 1.0);
        assert_eq!(quiet.head_pitch, 0.0);
        // Peck is additive over the caller's head pitch and does not
        // flap the wings while grounded.
        let with_base = chicken_pose(0.0, 0.1, 0.2, false, 150 * 3 + 6, 1.0);
        assert!((with_base.head_pitch - (0.2 + CHICKEN_PECK_PITCH)).abs() < 1e-5);
        assert_eq!(with_base.wing_roll, 0.0);
        // Deterministic: same tick, same pose (no rng in render).
        assert_eq!(pecked, chicken_pose(0.0, 0.0, 0.0, false, 150 * 3 + 6, 1.0));
    }

    #[test]
    fn cow_pose_neutral_head_diagonal_gait() {
        let pose = cow_pose(core::f64::consts::FRAC_PI_2, 0.1, 0.2, 1.0);
        assert_eq!(pose.head_yaw, 0.1);
        assert_eq!(pose.head_pitch, 0.2);
        assert_eq!(pose.graze_pitch, 0.0, "cow head neutral: no graze pitch");
        assert_eq!(pose.wing_roll, 0.0);
        assert!((pose.leg_swing[0] - 0.65).abs() < 1e-5, "FL swing");
        assert!(
            (pose.leg_swing[3] - 0.65).abs() < 1e-5,
            "BR == FL (diagonal pair)"
        );
        assert!((pose.leg_swing[1] + 0.65).abs() < 1e-5, "FR == -FL");
        assert!((pose.leg_swing[2] + 0.65).abs() < 1e-5, "BL == -FL");
        assert_eq!(pose.scale, 1.0);
    }

    #[test]
    fn falling_and_scale_helpers() {
        assert!(chicken_falling(-0.12, false));
        assert!(!chicken_falling(-0.12, true), "on ground: not falling");
        assert!(!chicken_falling(0.0, false), "vel_y == 0: not falling");
        assert!(!chicken_falling(0.05, false), "rising: not falling");
        assert_eq!(species_scale(false), 1.0);
        assert_eq!(species_scale(true), 0.5);
    }
}
