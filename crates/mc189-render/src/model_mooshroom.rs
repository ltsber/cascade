//! Wave-6 I5 — mooshroom model (spec `docs/waves/wave-06-spec.md`
//! §8.1): the cow part table cloned at the mooshroom texture, gated
//! by an own pixel derivation of `entity/cow/mooshroom.png` against
//! `entity/cow/cow.png` (runtime-only decodes, spec F1 — no pixels
//! are embedded here).
//!
//! The builder itself ([`crate::model::build_part_mesh`], `PartBox`/
//! [`PartPose`], face table, painted-front `Ry(pi)` rule) is reused,
//! not forked — see `model.rs` module docs. Mooshroom geometry is
//! derived by cloning [`crate::model::cow_model`] and swapping only
//! the `texture` field to [`TEX_MOOSHROOM`], so every dim, offset,
//! pivot and rotation stays value-identical to the cow table by
//! construction (pinned by test). Pose reuses the cow quadruped
//! fields via [`crate::model_cow_chicken::cow_pose`].
//!
//! # Derivation evidence (own python/PIL decode, 2026-12-15)
//!
//! Method: Pillow decode of both runtime 64x32 PNGs; per-pixel alpha
//! and RGB diff across the whole texture, per-face-rect alpha
//! occupancy for every cow part evaluated on the mooshroom texture,
//! colour histograms and connected-component analysis of the body-
//! top rect `(28,4,12,10)`, plus an exhaustive opaque-but-uncovered
//! sweep using the union of all cow face rects.
//!
//! Headline result: the mooshroom texture is a **pure recolor** of
//! the cow texture. Alpha is byte-identical (0 alpha-diff px; both
//! textures hold exactly 1637 opaque px with alpha ∈ {0,255} only,
//! bbox 0–63 / 0–31 in both). Every cow face keeps its exact
//! occupancy on the mooshroom texture (table below), so all cow
//! dims/tex-offsets transfer HIGH. RGB differs on exactly 1090 px:
//!
//! | Cow RGB | Mooshroom RGB | px |
//! |---|---|---|
//! | (63,48,36) | (160,15,16) | 529 |
//! | (53,42,31) | (148,14,15) | 398 |
//! | (67,53,37) | (168,16,18) | 111 |
//! | (68,54,38) | (168,16,18) | 42 |
//! | (52,41,30) | (146,14,15) | 1 |
//! | (161,161,161) / (129,129,129) | (160,15,16) | 2 / 1 |
//! | (201,201,201) / (255,255,255) | (0,0,0) | 4 / 2 |
//!
//! Brown→red transitions account for 1081 of the 1090 diff px (the
//! five cow browns are lost entirely); the remaining 9 px are three
//! grey px at (41..43,4) on the body bottom rect turning red, and
//! six white/grey px on the head north rect at (6,8),(7,8),(12,8),
//! (13,8),(7,9),(12,9) turning black. Pinks, hoof greys and all
//! other colours are unchanged. Mooshroom gains exactly **4** new
//! opaque colours — (146,14,15), (148,14,15), (160,15,16),
//! (168,16,18) — which refines spec §1.3's "5 new colours" (its
//! per-colour totals 532/398/153 for the three main reds recount
//! exact: 529+2+1, 398, 111+42). No patch shape or boundary moves:
//! the diff is confined to recolouring cow pixels in place.
//!
//! | Part | Size (dx,dy,dz) | Tex | Conf | Pixel evidence (this decode, on mooshroom.png) |
//! |---|---|---|---|---|
//! | Head | 8,8,6 | (0,0) | HIGH | all 6 faces 100% opaque (top (6,0,8,6), north (6,6,8,8) painted front incl. the 6 recolored eye px above; muzzle/nostril painting RGB-identical to cow — no separate muzzle/snout box, as on cow) |
//! | Horns x2 | 1,3,1 | (22,0) shared | HIGH dims / LOW tilt | all faces 100% (rect cols22–25 rows0–3); cloned Rz∓0.35 base tilt is RECALL-LOW, inherited from cow (§8.2 disposition: no extent proof, unchanged) |
//! | Body | 12,18,10 | (18,4) | HIGH | all 6 faces 100% opaque (unfold 44x28 cols18–61 rows4–31), `Rx(-90deg)` layout as cow |
//! | Legs x4 | 4,12,4 | (0,16) shared | HIGH | all faces 100% opaque |
//! | Udder | 5,6,1 | (52,0) | LOW placement | top/bottom/west/north 100% pink, east/south 0% (attachment) — byte-identical claim to cow incl. the 1 stray pink px at (63,0) inside the udder unfold corner gap; slab placement under rear belly stays recalled LOW (§8.2: no fix, see below) |
//!
//! Coverage: the cow face-rect union covers **1636/1637** mooshroom
//! opaque px (**99.94%**); the sole uncovered px is `(63,0)` (pink
//! (247,175,175), shared with cow), which lies inside the udder
//! unfold rect, so the unfold union covers 1637/1637 (100%).
//!
//! ## Mushroom-cap gate (spec §8.1 / §15 R-5): caps ship = ∅
//!
//! Caps (`PART_MUSHROOM_1..3`, I2 ids 29–31) ship **only if
//! colour-supported** — this decode finds no distinct cap rect:
//!
//! - **No unclaimed alpha.** Above sweep: zero opaque mooshroom px
//!   outside the cow geometry's claims except the shared `(63,0)`
//!   udder-corner stray. There is no cap tex rect to claim.
//! - **No cap-specific painting.** The diff map is a recolor of cow
//!   pixels in place; every patch boundary is a cow patch boundary.
//!   Body-top rect (28,4,12,10): 120 px = 74 new-red (one connected,
//!   per-pixel dappled component) + 46 shared greys (129/161/179)
//!   in exactly two components — 22 px at x28–35/y4–8 and 24 px at
//!   x35–39/y8–13 — i.e. the brief's "white spots" are cow's grey
//!   patches, unchanged. Side faces show the same dapple character
//!   (west 146/180 new-red, north 144/216, east 135/180, south
//!   103/216), so the top face has no distinct cap pattern. The
//!   largest solid new-red sub-rect of the top face, (28,9,7,5),
//!   is merely the patch-free corner of the cow back painting
//!   (bounds set by cow grey patches); head-top (6,0,8,6) is the
//!   same dapple (27/48 new-red, no solid cap region beyond a
//!   4x3 corner). Any cap box would sample arbitrary sub-rects of
//!   claimed body/head painting with invented dims — RECALL
//!   geometry with no pixel anchor.
//!
//! Per the §8.1 gate the mooshroom therefore ships **painted-only**
//! (caps = ∅, KD): the red recolor carries the mushroom reading,
//! exactly the acceptable gated outcome of §15 R-5. Pinned by test
//! (no part id 29–31, part count = cow's 9). If the Batch-C2
//! screenshot arbiter (§11.2/§11.3) later shows the caps are
//! extent-proven-wrong to omit, caps can be added then with I2's
//! ids — that is a C2 evidence decision, not a Batch-A guess.
//!
//! ## Wave-6 §8.2 arbiter dispositions inherited by this clone
//!
//! Batch-C2 fixes are evidence-gated on harness/extent proof
//! (§8.2: "fix only harness/extent-proven-wrong parts"; §13
//! sequences captures before fixes). No such proof exists in-tree
//! yet (the §11.2 pose harness is I8 Batch-B — no captures or
//! extent verdicts to fix against), and this decode recounts
//! every listed remnant as still best-fit at its current
//! geometry, so **no §8.2 geometry fix is applied** — each item
//! stays documented at its existing LOW in its home file: cow
//! udder + horn tilt (cloned here unchanged), chicken legs/col-36
//! (recount: 5 px, every candidate box has ≤1 painted face),
//! sheep 2x6 strip/ears (recount: 12 px in both sheep textures;
//! best ear candidate paints only north+east with west stealing a
//! body px), rabbit placements/hind-legs/44 px remnant (recount:
//! 854/898 face-covered), bat wing remnant (recount: 107 px
//! uncovered). Squid/pig-snout stay capture-only per §8.2. The
//! I2 `head_scale` field has landed (§3.4) and [`mooshroom_pose`]
//! carries its 1.0 default via the cow pose; baby head-ratio
//! ×1.35 is still not applied — §8.2 makes it conditional on
//! side-extents support, which Batch C2 has not produced.
//!
//! ## Integration notes (Batch-A neighbours, all landed)
//!
//! - I1 (§4): `entity/cow/mooshroom` is in the entity atlas
//!   allowlist (43 sprites); pinned by test below.
//! - I2 (§3.4): `PART_MUSHROOM_1..3 = 29..31`, `TEX_MOOSHROOM`
//!   and `PartPose.head_scale` are in `model.rs`. Caps are ∅
//!   (above), so no mushroom id is emitted here; [`TEX_MOOSHROOM`]
//!   is re-exported from `model` (Wave-5 species-file precedent).
//! - I3 (§3.1/§8.1, F8): `MOOSHROOM_PARAMS` is canonical in
//!   `mc189-sim::animals`; the one-line re-export lives in
//!   `mc189-sim::animal_cow_chicken`.

use crate::model::{PartBox, PartPose};

/// Entity atlas sprite name for the mooshroom texture (64x32,
/// frozen §3.4 value; canonical home is `model.rs`, re-exported
/// here per the Wave-5 species-file precedent).
pub use crate::model::TEX_MOOSHROOM;

/// Mooshroom part table (adult): the cow table (head 8,8,6@(0,0)
/// with painted muzzle — no snout box; horns 1,3,1@(22,0); body
/// 12,18,10@(18,4) `Rx(-90deg)`; legs 4,12,4@(0,16); udder
/// 5,6,1@(52,0) LOW) cloned at [`TEX_MOOSHROOM`], and **no**
/// mushroom-cap parts (painted-only per the §8.1 derivation gate —
/// module docs). 9 boxes, layer 0.
pub fn mooshroom_model() -> Vec<PartBox> {
    crate::model::cow_model()
        .into_iter()
        .map(|p| PartBox {
            texture: TEX_MOOSHROOM,
            ..p
        })
        .collect()
}

/// Mooshroom pose: exactly the cow quadruped fields (diagonal gait
/// `sin(walk_phase)*0.65`, head yaw/pitch pass-through, no graze,
/// no wing roll, `head_scale` 1.0 via the cow pose — module docs).
/// Delegates to [`crate::model_cow_chicken::cow_pose`].
pub fn mooshroom_pose(walk_phase: f64, head_yaw: f32, head_pitch: f32, scale: f32) -> PartPose {
    crate::model_cow_chicken::cow_pose(walk_phase, head_yaw, head_pitch, scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        build_part_mesh, fits_in_texture, unfold_rect, PART_BODY, PART_HEAD, PART_HORN_LEFT,
        PART_HORN_RIGHT, PART_LEG_BL, PART_LEG_BR, PART_LEG_FL, PART_LEG_FR, PART_MUSHROOM_1,
        PART_MUSHROOM_2, PART_MUSHROOM_3, PART_SNOUT, PART_UDDER,
    };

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

    /// Spec §4 face rects for a part, recomputed here (builder's
    /// table is private): [top, bottom, west, north, east, south].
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
    fn uv_bounds_all_mooshroom_parts_fit_64x32() {
        let parts = mooshroom_model();
        for p in &parts {
            assert!(
                fits_in_texture(p, 64, 32),
                "part id {} size {:?} off {:?} unfold {:?} must fit 64x32",
                p.id,
                p.size,
                p.tex_offset,
                unfold_rect(p)
            );
            for r in face_rects(p) {
                assert!(
                    r[0] + r[2] <= 64 && r[1] + r[3] <= 32,
                    "face rect {r:?} of part {} outside 64x32",
                    p.id
                );
            }
        }
        // Derivation pins: cow unfolds transfer unchanged (alpha-
        // identical texture — module docs). Face-rect union of
        // these unfolds covers 1636/1637 opaque px (99.94%); the
        // sole uncovered px (63,0) sits in the udder unfold.
        let head = find(&parts, PART_HEAD);
        assert_eq!(head.size, [8.0, 8.0, 6.0]);
        assert_eq!(head.tex_offset, [0, 0]);
        assert_eq!(unfold_rect(head), [0, 0, 28, 14]);
        assert_eq!(unfold_rect(find(&parts, PART_HORN_LEFT)), [22, 0, 4, 4]);
        assert_eq!(unfold_rect(find(&parts, PART_HORN_RIGHT)), [22, 0, 4, 4]);
        let body = find(&parts, PART_BODY);
        assert_eq!(body.size, [12.0, 18.0, 10.0]);
        assert_eq!(body.tex_offset, [18, 4]);
        assert_eq!(unfold_rect(body), [18, 4, 44, 28]);
        for id in [PART_LEG_FL, PART_LEG_FR, PART_LEG_BL, PART_LEG_BR] {
            let leg = find(&parts, id);
            assert_eq!(leg.size, [4.0, 12.0, 4.0]);
            assert_eq!(leg.tex_offset, [0, 16]);
            assert_eq!(unfold_rect(leg), [0, 16, 16, 16]);
        }
        let udder = find(&parts, PART_UDDER);
        assert_eq!(udder.size, [5.0, 6.0, 1.0]);
        assert_eq!(udder.tex_offset, [52, 0]);
        assert_eq!(unfold_rect(udder), [52, 0, 12, 7]);
    }

    #[test]
    fn cow_geometry_cloned_at_mooshroom_texture() {
        // Clone pin: every field except `texture` value-identical
        // to the cow table (spec §8.1 "cow geometry cloned").
        let moo = mooshroom_model();
        let cow = crate::model::cow_model();
        assert_eq!(moo.len(), cow.len());
        for (m, c) in moo.iter().zip(cow.iter()) {
            assert_eq!(m.id, c.id, "id");
            assert_eq!(m.offset, c.offset, "offset id {}", m.id);
            assert_eq!(m.size, c.size, "size id {}", m.id);
            assert_eq!(m.tex_offset, c.tex_offset, "tex_offset id {}", m.id);
            assert_eq!(m.pivot, c.pivot, "pivot id {}", m.id);
            assert_eq!(m.rotation, c.rotation, "rotation id {}", m.id);
            assert_eq!(m.mirror, c.mirror, "mirror id {}", m.id);
            assert_eq!(m.layer, c.layer, "layer id {}", m.id);
            assert_eq!(m.texture, TEX_MOOSHROOM);
            assert_eq!(c.texture, crate::model::TEX_COW);
        }
        assert_eq!(TEX_MOOSHROOM, "entity/cow/mooshroom");
        assert_eq!(TEX_MOOSHROOM, crate::model::TEX_MOOSHROOM);
        // I1 (§4): the sprite resolves in the entity atlas allowlist.
        assert!(
            crate::atlas::ENTITY_ATLAS_ALLOWLIST.contains(&TEX_MOOSHROOM),
            "mooshroom in entity atlas allowlist (I1)"
        );
        // Muzzle is painted on the head box — no snout/muzzle part.
        assert_eq!(count_id(&moo, PART_SNOUT), 0);
        assert_eq!(count_id(&moo, PART_HEAD), 1);
        assert!(moo.iter().all(|p| p.layer == 0));
    }

    #[test]
    fn caps_painted_only_no_mushroom_parts() {
        // §8.1 derivation gate outcome (module docs): caps = ∅.
        // Pin absence of I2's frozen mushroom ids (29/30/31, spec
        // §3.4 — values pinned in model.rs) plus the cow count of 9.
        let moo = mooshroom_model();
        assert_eq!(moo.len(), 9, "head+body+4 legs+2 horns+udder");
        for cap_id in [PART_MUSHROOM_1, PART_MUSHROOM_2, PART_MUSHROOM_3] {
            assert_eq!(count_id(&moo, cap_id), 0, "cap id {cap_id} absent");
        }
        let mut ids: Vec<u8> = moo.iter().map(|p| p.id).collect();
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
                PART_HORN_LEFT,
                PART_HORN_RIGHT,
                PART_UDDER,
            ]
        );
    }

    #[test]
    fn mesh_counts_and_zero_pose_bbox() {
        let parts = mooshroom_model();
        let m = build(&parts, &PartPose::default());
        assert_eq!(m.vertices.len(), parts.len() * 24);
        assert_eq!(m.indices.len(), parts.len() * 36);
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        // Zero-pose bbox (px), measured from the built mesh:
        // x±6 (body/legs), z -9..11 (body rear to head front after
        // its Ry(pi) about the (0,19,9) pivot), y 0 at the hooves
        // to the tilted horn tips at ~25.99 (head top is y23).
        // Extents (for the §11.3b arbiter): width 12px, depth
        // 20px, height ~25.99px.
        let mut mn = [f32::INFINITY; 3];
        let mut mx = [f32::NEG_INFINITY; 3];
        for v in &m.vertices {
            for i in 0..3 {
                mn[i] = mn[i].min(v.pos[i] * 16.0);
                mx[i] = mx[i].max(v.pos[i] * 16.0);
            }
        }
        assert_eq!(mn, [-6.0, 0.0, -9.0]);
        assert_eq!(mx[0], 6.0);
        assert_eq!(mx[2], 11.0);
        assert!(
            (mx[1] - 25.989567).abs() < 1e-3,
            "horn-tip max y {} vs pinned 25.989567",
            mx[1]
        );
    }

    #[test]
    fn mooshroom_pose_is_cow_pose() {
        // Pose reuse pin: identical fields to cow_pose (spec §8.1
        // "mooshroom_pose = cow fields").
        for (phase, yaw, pitch, scale) in [
            (0.0, 0.0, 0.0, 1.0),
            (core::f64::consts::FRAC_PI_2, 0.1, 0.2, 1.0),
            (1.3, -0.4, 0.05, 0.5),
        ] {
            assert_eq!(
                mooshroom_pose(phase, yaw, pitch, scale),
                crate::model_cow_chicken::cow_pose(phase, yaw, pitch, scale),
                "pose({phase},{yaw},{pitch},{scale})"
            );
        }
        // Diagonal gait + neutral head pins (cow fields).
        let p = mooshroom_pose(core::f64::consts::FRAC_PI_2, 0.1, 0.2, 1.0);
        assert!((p.leg_swing[0] - 0.65).abs() < 1e-5, "FL swing");
        assert_eq!(p.leg_swing[0], p.leg_swing[3], "BR == FL diagonal");
        assert_eq!(p.leg_swing[1], p.leg_swing[2], "FR == BL diagonal");
        assert_eq!(p.graze_pitch, 0.0);
        assert_eq!(p.wing_roll, 0.0);
        assert_eq!(p.scale, 1.0);
        // Baby ×1.35 head ratio is §8.2-gated on C2 side-extents;
        // the pose carries I2's 1.0 default (module docs).
        assert_eq!(p.head_scale, 1.0);
        // Vertex-level: walk swing moves legs, not the body.
        let parts = mooshroom_model();
        let rest = build(&parts, &PartPose::default());
        let swung = build(&parts, &p);
        let body_idx = parts.iter().position(|x| x.id == PART_BODY).unwrap();
        for k in 0..24 {
            assert_eq!(
                rest.vertices[body_idx * 24 + k].pos,
                swung.vertices[body_idx * 24 + k].pos,
                "body vertex {k} static under leg swing"
            );
        }
        let leg_idx = parts.iter().position(|x| x.id == PART_LEG_FL).unwrap();
        assert!(
            (0..24).any(
                |k| rest.vertices[leg_idx * 24 + k].pos != swung.vertices[leg_idx * 24 + k].pos
            ),
            "leg vertices move under swing"
        );
    }
}
