//! Wave-5 I5 — rabbit + squid + bat model tables and pose helpers
//! (spec `docs/waves/wave-05-spec.md` §8.1–§8.3).
//!
//! Spec ownership note: §8 places these tables in this file
//! (`rabbit_model(variant)`, `squid_model()`, `bat_model()` + pose
//! helpers). The builder itself ([`crate::model::build_part_mesh`],
//! [`PartBox`]/[`PartPose`], face table, painted-front `Ry(pi)` rule) is
//! reused, not forked — see `model.rs` module docs for those conventions.
//!
//! # Cross-wave integration (spec §3/§4/§5, landed by I1/I2)
//!
//! - Part ids `PART_TAIL`/`PART_EAR_*`/`PART_TENTACLE_*` are I2's
//!   consts in `model.rs`, re-exported below; ears are head-group and
//!   tentacles map to leg-swing slots `(id−20)%4` in the builder, so
//!   ear sweep (rabbit) and tentacle pulse (squid) rotate vertices.
//! - Pose constructors set I2's `body_pitch` via the pure spec-formula
//!   helpers ([`rabbit_body_pitch`], [`squid_body_pitch`],
//!   [`bat_body_pitch`]); `tail_wag` stays 0 for these species.
//! - Every texture name below is in I1's `ENTITY_ATLAS_ALLOWLIST`
//!   (pinned by test).
//!
//! # Derivation evidence (own python/PIL decode, 2026-12-15)
//!
//! Method: alpha occupancy per row + per-face-rect occupancy for every
//! claimed part (integral-image brute force over box/unfold candidates
//! in ambiguous regions, maximal-tiling resolution where sub-boxes fit
//! inside solid blocks), plus exact colour markers. Face rects use the
//! spec §4 unfold (stored size `(dx,dy,dz)`, origin `(u,v)`); "faces
//! 100%" means every face rect is fully opaque. All three textures are
//! runtime-only (F1); nothing here embeds pixels.
//!
//! Rabbit — `entity/rabbit/brown.png` 64×32 (898 opaque px). All eight
//! skins verified **alpha-identical** (898 px, byte-equal alpha), so
//! geometry is derived once and `variant` selects only the texture.
//! The tiling below covers 854/898 px with every face 100% except the
//! ear end faces (80%; face-rect-union recount, R3 §A1 — the earlier
//! 864 figure summed bounding-rect areas):
//!
//! | Part | Size (dx,dy,dz) | Tex off | Conf | Pixel evidence (measured) |
//! |---|---|---|---|---|
//! | Body | 6,5,10 | (0,0) | **HIGH** | unfold 32×15 cols0-31 rows0-14 all faces 100%: top strip rows0-9 cols10-21 (top+bottom 6×10), side strip rows10-14 cols0-31 (dy=5). Spec candidate order (head first at (0,0)) **rejected**: this box carries no eye marker (its north rect cols10-15 rows10-14 has no dark eye px) — it is the body, length along dz |
//! | Head | 5,4,5 | (32,0) | **HIGH** | unfold 20×9 cols32-51 rows0-8 all faces 100%. Eyes: brown-skin dark px (99,84,67)@(38,5), (97,83,67)@(40,5), (89,76,59)@(38,6), (86,72,56)@(40,6) on north rect (37,5,5,4); the *same* px in `white.png` are saturated red (255,95,86)/(224,83,76) — white-rabbit red eyes, conclusive. Recalled (8,8,8)@(0,0) head rejected (faces 64–88%) |
//! | Ears ×2 | 5,5,1 | (52,0) shared | **HIGH dims, MED identity** | faces top/bot 80% (row0 gap cols57-58), west/north/east/south 100%, unfold 12×6 cols52-63 rows0-5. White-skin pale-pink inner-ear px (245,209,213)@(54,2),(54,4),(54,5) on north face (53,1,5,5) and (248,212,216)@(59,2),(59,3),(59,4) on south face (59,1,5,5). Recalled (3,10,1)@(36,0) rejected ([100,100,40,80,80,80]) and (3,8,1)@(37,0) — that rect is the head's top faces |
//! | Tail | 3,3,2 | (52,6) | **HIGH** | unfold 10×5 cols52-61 rows6-10 all faces 100% (top strip rows6-7 cols54-59) |
//! | Front legs ×2 | 2,7,2 | (0,15), (8,15) | **HIGH** | unfolds 8×9 all faces 100%; top strips rows15-16 cols2-5 / cols10-13, side strips rows17-23 cols0-15 |
//! | Hind shins ×2 | 1,4,1 | (21,15), (35,15) | dims **HIGH**, identity MED | unfolds 4×5 all faces 100% (strips cols21-24 / cols35-38 rows15-19) |
//! | Haunches ×2 | 13,3,1 | (16,20) shared | dims **HIGH**, identity MED-LOW | unfold 28×4 cols16-43 rows20-23 all faces 100% (maximal tiling of the remaining solid block; identity is the recalled thigh-slab reading) |
//! | Hind feet ×2 | 1,7,1 | (15,24), (33,24) | dims **HIGH**, identity MED | unfolds 4×8 cols15-18 / cols33-36 rows24-31 all faces 100% |
//! | Remnants omitted | — | — | **LOW** | 44 opaque px in no unfold (854/898 covered, R3 §A1 recount): 6px at rows9-10 cols32-35 (below head west face), 28px single row31 strip cols8-43 minus foot ends, plus 10 bounding-corner px at rows15/20/24 on the shin/haunch/foot unfolds (row15 cols{21,24,35,38}, row20 cols{16,43}, row24 cols{15,18,33,36}). Recorded, not modelled (W6 screenshot arbiter, W4 sheep-strip precedent) |
//!
//! Deviation from the spec §8.1 candidate ("head, 2 ears, body,
//! 4 legs, tail puff"): pixels resolve **13 boxes** — the hind leg is
//! three boxes (haunch slab + shin + foot) sharing the `PART_LEG_BL/BR`
//! ids and one hip pivot, so pose swing rotates the assembly rigidly.
//! Front legs are the (2,7,2) pair; identities of shin/haunch/foot are
//! the recalled-anatomy reading of exact-dims boxes (MED), their
//! placements LOW (below).
//!
//! Squid — `entity/squid.png` 64×32 (1208 opaque px), full coverage:
//! mantle 1056px + one shared tentacle unfold 152px = 1208/1208.
//!
//! | Part | Size (dx,dy,dz) | Tex off | Conf | Pixel evidence (measured) |
//! |---|---|---|---|---|
//! | Mantle | 12,16,12 | (0,0) | **HIGH** | unfold 48×28 all faces 100%: top/bottom rows0-11 cols12-35, sides rows12-27 cols0-47 (dy=16). Eyes: near-black (19,19,20)@(14,18), (21,18) on north rect (12,12,12,16) = painted front. The sub-box (12,12,12) also fits but leaves the solid rows24-27 block (192px) unexplained; maximal tiling resolves dy=16. No separate eye boxes (painted) |
//! | Tentacles ×8 | 2,18,2 | (48,0) shared | **HIGH** | unfold 8×20 cols48-55 rows0-19 all faces 100%. The sub-box (2,12,2) also fits rows0-13 but leaves rows14-19 (48px) unexplained; maximal tiling resolves dy=18. One shared unfold for all 8 parts (legs precedent) |
//!
//! Bat — `entity/bat.png` **64×64** (833 opaque px):
//!
//! | Part | Size (dx,dy,dz) | Tex off | Conf | Pixel evidence (measured) |
//! |---|---|---|---|---|
//! | Head | 6,6,6 | (0,0) | **HIGH** | unfold 24×12 all faces 100%; eyes pure black (0,0,0)@(7,9), (10,9) on north rect (6,6,6,6), nose row (8,11),(9,11) |
//! | Body | 6,12,6 | (0,16) | **HIGH** | unfold 24×18 all faces 100% (top strip rows16-21 cols6-17, sides rows22-33 cols0-23) |
//! | Ears ×2 | 3,4,1 | (24,0) shared | **HIGH** | unfold 8×5 all faces 100%; dark inner shading (38,26,14) on north rect (25,1,3,4) |
//! | Wings ×2 | 4,11,1 | (43,1) shared | **MED-HIGH** | faces top/west/north/east 100%, south 95%, **bottom 0%** (unpainted membrane underside — alpha test discards it, vanilla-like for a flat wing). Unfold 10×12 cols43-52 rows1-12. Sub-box (4,9,1)@(43,3) also fits inside the solid block; (4,11,1) is the maximal tiling (top face row1 cols44-47 pins dx=4,dz=1) |
//! | Remnants omitted | — | — | **LOW** | 107px in no claimed unfold: wing taper triangle rows13-16 cols43-52 (13px), wedge cols25-32 rows17-27 (66px; best sub-box (2,7,1)@(27,19), all faces fit but 18px of diagonal edge unexplained — no recalled part; possibly dead membrane painting), feet-like comp cols3-8 rows35-40 (28px; best sub-box (1,3,1)@(4,35)). Spec §8.3 candidate "no legs" honoured: no leg/foot boxes emitted. W6 arbiter |
//!
//! Placement pivots/offsets (px, ground-up) are recalled vanilla-style
//! values constrained by the measured dims and the MOB_TABLE AABBs
//! (rabbit 0.6×0.7, squid 0.95×0.95, bat 0.5×0.9): rabbit ear tips reach
//! y16px (1.0 block) over a 0.7 AABB, squid total model height is
//! 34px (mantle 16 + tentacles 18, splayed) over a 0.95 AABB, bat
//! wingspan ~28px over a 0.5 width — vanilla-like model overhang,
//! KD-noted per spec §8. Every placement is **LOW** confidence;
//! dims/texture offsets above are the measured part. Wave 6
//! screenshot-compare is the arbiter for placements and LOW rows.

use crate::model::{
    PartBox, PartPose, PART_BODY, PART_HEAD, PART_LEG_BL, PART_LEG_BR, PART_LEG_FL, PART_LEG_FR,
    PART_WING_LEFT, PART_WING_RIGHT,
};

/// Wave-5 part ids (I2, `model.rs`): tail puff, ears, squid tentacles.
pub use crate::model::{
    PART_EAR_LEFT, PART_EAR_RIGHT, PART_TAIL, PART_TENTACLE_0, PART_TENTACLE_1, PART_TENTACLE_2,
    PART_TENTACLE_3, PART_TENTACLE_4, PART_TENTACLE_5, PART_TENTACLE_6, PART_TENTACLE_7,
};

/// All eight squid tentacle ids in ring order (angles `i * pi/4`).
pub const PART_TENTACLES: [u8; 8] = [
    PART_TENTACLE_0,
    PART_TENTACLE_1,
    PART_TENTACLE_2,
    PART_TENTACLE_3,
    PART_TENTACLE_4,
    PART_TENTACLE_5,
    PART_TENTACLE_6,
    PART_TENTACLE_7,
];

/// Entity atlas sprite name for the squid texture (64x32).
pub const TEX_SQUID: &str = "entity/squid";
/// Entity atlas sprite name for the bat texture (64x64 — not 64x32).
pub const TEX_BAT: &str = "entity/bat";
/// Entity atlas sprite name for the killer-bunny (caerbannog) skin:
/// rabbit variant 7 (spec §8.1; hostile behaviour is sim-side, §6.1.2).
pub const TEX_RABBIT_CAERBANNOG: &str = "entity/rabbit/caerbannog";

/// Rabbit skin variant ids (spec §3.2: `variant` 0..7). This ordering
/// is the Wave-5 table shared with `mc189_sim::animal_rabbit_squid_bat`
/// (each crate pins it independently — render cannot depend on sim);
/// variant 7 is the caerbannog/killer skin.
pub const RABBIT_BROWN: u8 = 0;
/// Rabbit variant: white skin.
pub const RABBIT_WHITE: u8 = 1;
/// Rabbit variant: black skin.
pub const RABBIT_BLACK: u8 = 2;
/// Rabbit variant: white-with-splotches skin.
pub const RABBIT_WHITE_SPLOTCHED: u8 = 3;
/// Rabbit variant: salt-and-pepper skin.
pub const RABBIT_SALT: u8 = 4;
/// Rabbit variant: gold skin.
pub const RABBIT_GOLD: u8 = 5;
/// Rabbit variant: toast skin.
pub const RABBIT_TOAST: u8 = 6;
/// Rabbit variant: caerbannog (killer bunny when named, spec §6.1.2).
pub const RABBIT_CAERBANNOG: u8 = 7;

/// Rabbit skin texture names by variant id (index = variant). All eight
/// skins share one alpha shape (module docs), so only the texture
/// changes between variants.
pub const RABBIT_TEXTURES: [&str; 8] = [
    "entity/rabbit/brown",
    "entity/rabbit/white",
    "entity/rabbit/black",
    "entity/rabbit/white_splotched",
    "entity/rabbit/salt",
    "entity/rabbit/gold",
    "entity/rabbit/toast",
    "entity/rabbit/caerbannog",
];

/// Texture name for a rabbit skin variant. Out-of-range variants fall
/// back to brown (safe default: never silently the killer skin).
pub fn rabbit_texture_name(variant: u8) -> &'static str {
    match RABBIT_TEXTURES.get(usize::from(variant)) {
        Some(name) => name,
        None => RABBIT_TEXTURES[usize::from(RABBIT_BROWN)],
    }
}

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

/// Rabbit part table (adult), 13 boxes on the skin selected by
/// `variant` (see [`rabbit_texture_name`]). Dims/texture offsets are
/// pixel-derived (module docs); placements are recalled LOW values
/// constrained by the 0.6×0.7 AABB. The hind leg is three boxes
/// (haunch + shin + foot) sharing ids `PART_LEG_BL/BR` and the hip
/// pivot `[±3.5, 5, 0.5]`, so leg swing rotates the assembly rigidly;
/// the feet carry base `Rx(+90deg)` to lie flat pointing forward (+z).
/// Killer bunny = variant 7 ([`RABBIT_CAERBANNOG`]) skin; the named
/// hostile behaviour is sim-side (spec §6.1.2).
pub fn rabbit_model(variant: u8) -> Vec<PartBox> {
    let tex = rabbit_texture_name(variant);
    let hip_l = [3.5, 5.0, 0.5];
    let hip_r = [-3.5, 5.0, 0.5];
    vec![
        // Body (6,5,10)@(0,0): x ±3, y 5..10, z -8..2 (length along z,
        // no base rotation needed — dims are already world-oriented).
        pb(
            PART_BODY,
            [-3.0, 5.0, -8.0],
            [6.0, 5.0, 10.0],
            [0, 0],
            [0.0, 7.5, -3.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
        // Head (5,4,5)@(32,0) at the body front; FRONT_PI turns the
        // painted north face (eyes) to +z. Pivot at the neck joint.
        pb(
            PART_HEAD,
            [-2.5, 7.0, 2.0],
            [5.0, 4.0, 5.0],
            [32, 0],
            [0.0, 9.0, 2.0],
            FRONT_PI,
            false,
            0,
            tex,
        ),
        // Ears (5,5,1)@(52,0) shared: Ry(90deg) lays the blade sagittal
        // (thin in x, deep in z), Rz splay tilts the tips outward
        // (RECALL-LOW). Pivots at the head top; head-group pitch (I2)
        // sweeps them with the head.
        pb(
            PART_EAR_LEFT,
            [-1.0, 11.0, 4.0],
            [5.0, 5.0, 1.0],
            [52, 0],
            [1.5, 11.0, 4.5],
            [0.0, core::f32::consts::FRAC_PI_2, -0.2],
            false,
            0,
            tex,
        ),
        pb(
            PART_EAR_RIGHT,
            [-4.0, 11.0, 4.0],
            [5.0, 5.0, 1.0],
            [52, 0],
            [-1.5, 11.0, 4.5],
            [0.0, core::f32::consts::FRAC_PI_2, 0.2],
            true,
            0,
            tex,
        ),
        // Tail puff (3,3,2)@(52,6) behind the body rear (z -8).
        pb(
            PART_TAIL,
            [-1.5, 6.5, -10.0],
            [3.0, 3.0, 2.0],
            [52, 6],
            [0.0, 8.0, -8.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
        // Front legs (2,7,2)@(0,15) / @(8,15): vertical pillars under
        // the body front, pivots at the top for swing.
        pb(
            PART_LEG_FL,
            [1.0, 0.0, 1.0],
            [2.0, 7.0, 2.0],
            [0, 15],
            [2.0, 7.0, 2.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_FR,
            [-3.0, 0.0, 1.0],
            [2.0, 7.0, 2.0],
            [8, 15],
            [-2.0, 7.0, 2.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
        // Hind shins (1,4,1)@(21,15) / @(35,15): from hip pivot down
        // to the foot (y 1..5).
        pb(
            PART_LEG_BL,
            [3.0, 1.0, 0.0],
            [1.0, 4.0, 1.0],
            [21, 15],
            hip_l,
            NO_ROT,
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_BR,
            [-4.0, 1.0, 0.0],
            [1.0, 4.0, 1.0],
            [35, 15],
            hip_r,
            NO_ROT,
            false,
            0,
            tex,
        ),
        // Haunch slabs (13,3,1)@(16,20) shared: Ry(90deg) centred on
        // the hip pivot lays the 13px length along z hugging the body
        // side (x ±3..4, y 3.5..6.5, z -6..7 world).
        pb(
            PART_LEG_BL,
            [-3.0, 3.5, 0.0],
            [13.0, 3.0, 1.0],
            [16, 20],
            hip_l,
            [0.0, core::f32::consts::FRAC_PI_2, 0.0],
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_BR,
            [-10.0, 3.5, 0.0],
            [13.0, 3.0, 1.0],
            [16, 20],
            hip_r,
            [0.0, core::f32::consts::FRAC_PI_2, 0.0],
            true,
            0,
            tex,
        ),
        // Hind feet (1,7,1)@(15,24) / @(33,24): Rx(+90deg) about the
        // hip pivot lays the 7px length flat pointing forward (world
        // y 0..1, z -1.5..5.5 beside the front legs).
        pb(
            PART_LEG_BL,
            [3.0, 3.0, 4.5],
            [1.0, 7.0, 1.0],
            [15, 24],
            hip_l,
            [core::f32::consts::FRAC_PI_2, 0.0, 0.0],
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_BR,
            [-4.0, 3.0, 4.5],
            [1.0, 7.0, 1.0],
            [33, 24],
            hip_r,
            [core::f32::consts::FRAC_PI_2, 0.0, 0.0],
            false,
            0,
            tex,
        ),
    ]
}

/// Squid part table (adult), 9 boxes on [`TEX_SQUID`]: mantle
/// (12,16,12)@(0,0) with painted eyes (no eye boxes) plus eight
/// tentacles (2,18,2)@(48,0) shared, pivoted on a radius-4 ring at
/// the mantle bottom (y18) and splayed outward by a 0.25rad base tilt
/// (placement LOW; dims HIGH — module docs). Mantle carries
/// `Ry(pi)` so the painted north face (eyes) faces +z.
pub fn squid_model() -> Vec<PartBox> {
    let mut parts = vec![pb(
        PART_BODY,
        [-6.0, 18.0, -6.0],
        [12.0, 16.0, 12.0],
        [0, 0],
        [0.0, 26.0, 0.0],
        FRONT_PI,
        false,
        0,
        TEX_SQUID,
    )];
    for (i, id) in PART_TENTACLES.iter().enumerate() {
        let theta = i as f32 * core::f32::consts::FRAC_PI_4;
        let (sin_t, cos_t) = theta.sin_cos();
        let (px, pz) = (4.0 * sin_t, 4.0 * cos_t);
        // Base tilt: Rx(0.25) tips the hanging box, Ry(pi+theta) aims
        // the tip outward along (sin theta, cos theta) (placement LOW).
        parts.push(pb(
            *id,
            [px - 1.0, 0.0, pz - 1.0],
            [2.0, 18.0, 2.0],
            [48, 0],
            [px, 18.0, pz],
            [0.25, core::f32::consts::PI + theta, 0.0],
            false,
            0,
            TEX_SQUID,
        ));
    }
    parts
}

/// Bat part table (adult), 6 boxes on [`TEX_BAT`] (64x64): body
/// (6,12,6)@(0,16) laid along z by `Rx(-90deg)`, head (6,6,6)@(0,0)
/// at the front-top with painted black eyes, short ears (3,4,1)@(24,0)
/// shared, and flat wings (4,11,1)@(43,1) shared (bottom face
/// unpainted — module docs). Placements LOW; no leg boxes (spec §8.3,
/// alpha-derived absence). Wingspan ~28px total (vanilla-like
/// overhang over the 0.5-wide AABB).
pub fn bat_model() -> Vec<PartBox> {
    vec![
        // Body: Rx(-90deg) about the centre pivot lays dy(12) along
        // world z and dz(6) along world y => y 7..13, z -6..6.
        pb(
            PART_BODY,
            [-3.0, 4.0, -3.0],
            [6.0, 12.0, 6.0],
            [0, 16],
            [0.0, 10.0, 0.0],
            BODY_ROT,
            false,
            0,
            TEX_BAT,
        ),
        // Head at the front-top of the body; FRONT_PI turns the
        // painted north face (black eyes) to +z.
        pb(
            PART_HEAD,
            [-3.0, 11.0, 4.0],
            [6.0, 6.0, 6.0],
            [0, 0],
            [0.0, 13.0, 6.0],
            FRONT_PI,
            false,
            0,
            TEX_BAT,
        ),
        // Ears (3,4,1)@(24,0) shared, slight outward splay (LOW).
        pb(
            PART_EAR_LEFT,
            [0.5, 17.0, 6.5],
            [3.0, 4.0, 1.0],
            [24, 0],
            [2.0, 17.0, 7.0],
            [0.0, 0.0, -0.25],
            false,
            0,
            TEX_BAT,
        ),
        pb(
            PART_EAR_RIGHT,
            [-3.5, 17.0, 6.5],
            [3.0, 4.0, 1.0],
            [24, 0],
            [-2.0, 17.0, 7.0],
            [0.0, 0.0, 0.25],
            true,
            0,
            TEX_BAT,
        ),
        // Wings (4,11,1)@(43,1) shared: Euler [-90deg, ∓90deg, 0]
        // (Rx then Ry in builder order) maps dy(11) to world ±x
        // (outward span), dx(4) to world z (chord), dz(1) to world y
        // (thin). Pivots at the body sides for `wing_roll` flap.
        pb(
            PART_WING_LEFT,
            [1.0, 13.0, -0.5],
            [4.0, 11.0, 1.0],
            [43, 1],
            [3.0, 13.0, 0.0],
            [
                -core::f32::consts::FRAC_PI_2,
                -core::f32::consts::FRAC_PI_2,
                0.0,
            ],
            false,
            0,
            TEX_BAT,
        ),
        pb(
            PART_WING_RIGHT,
            [-5.0, 13.0, -0.5],
            [4.0, 11.0, 1.0],
            [43, 1],
            [-3.0, 13.0, 0.0],
            [
                -core::f32::consts::FRAC_PI_2,
                core::f32::consts::FRAC_PI_2,
                0.0,
            ],
            true,
            0,
            TEX_BAT,
        ),
    ]
}

/// Rabbit hop body-lean for `PartPose.body_pitch` (spec §5/§8.1):
/// `-0.3·sin(hop phase)` while rising (`vel_y > 0`), else 0. Hop phase
/// is tick-derived (`tick·0.35` rad, RECALL-LOW candidate). Pure
/// helper used by [`rabbit_pose`]. Non-finite `vel_y` reads as 0.
pub fn rabbit_body_pitch(tick: u64, vel_y: f32) -> f32 {
    if vel_y.is_finite() && vel_y > 0.0 {
        (-0.3 * ((tick as f32) * 0.35).sin()).clamp(-0.3, 0.3)
    } else {
        0.0
    }
}

/// Rabbit pose from primitive render-state fields (spec §8.1):
/// front legs swing together and hind legs counter-phase by
/// `sin(walk_phase)·0.5` (hop gait candidate, RECALL-LOW); while
/// rising (`vel_y > 0.02`) the head pitches up by −0.35rad so the
/// head-group ears sweep back (the whole head pitches with them —
/// ear-only pitch needs a pose field, KD); `body_pitch` is the hop
/// lean from [`rabbit_body_pitch`].
pub fn rabbit_pose(
    walk_phase: f64,
    vel_y: f32,
    head_yaw: f32,
    head_pitch: f32,
    tick: u64,
    scale: f32,
) -> PartPose {
    let s = if walk_phase.is_finite() {
        (walk_phase.sin() as f32) * 0.5
    } else {
        0.0
    };
    let ear_sweep = if vel_y.is_finite() && vel_y > 0.02 {
        -0.35
    } else {
        0.0
    };
    PartPose {
        head_yaw,
        head_pitch: head_pitch + ear_sweep,
        leg_swing: [s, s, -s, -s],
        wing_roll: 0.0,
        graze_pitch: 0.0,
        scale,
        body_pitch: rabbit_body_pitch(tick, vel_y),
        ..PartPose::default()
    }
}

/// Squid swim-tilt for `PartPose.body_pitch` (spec §5/§8.2 exact
/// formula): `clamp(−vel_y·2.0, −0.4, 0.4)`. Pure helper used by
/// [`squid_pose`]. Non-finite reads as 0.
pub fn squid_body_pitch(vel_y: f32) -> f32 {
    if vel_y.is_finite() {
        (-vel_y * 2.0).clamp(-0.4, 0.4)
    } else {
        0.0
    }
}

/// Squid pose (spec §8.2): tentacle swing slots
/// `sin(tick·0.25 + slot·π/2)·0.35` for slots 0..4 (tentacles share
/// slots `(id−20)%4` in the builder's leg mapping, staggered pairs);
/// `body_pitch` is the swim tilt from [`squid_body_pitch`].
pub fn squid_pose(tick: u64, vel_y: f32, scale: f32) -> PartPose {
    let t = (tick as f32) * 0.25;
    let mut leg_swing = [0.0f32; 4];
    for (slot, swing) in leg_swing.iter_mut().enumerate() {
        *swing = (t + slot as f32 * core::f32::consts::FRAC_PI_2).sin() * 0.35;
    }
    PartPose {
        leg_swing,
        scale,
        body_pitch: squid_body_pitch(vel_y),
        ..PartPose::default()
    }
}

/// Bat hang inversion for `PartPose.body_pitch` (spec §5/§8.3 exact
/// formula): `π` while hanging upside-down, else 0. Pure helper used
/// by [`bat_pose`] (the builder rotates all parts Rx(π) about the
/// `PART_BODY` pivot).
pub fn bat_body_pitch(hanging: bool) -> f32 {
    if hanging {
        core::f32::consts::PI
    } else {
        0.0
    }
}

/// Bat pose (spec §8.3 exact formulas): `wing_roll =
/// sin(tick·0.9)·0.8` in flight, 0 while hanging (wings folded);
/// `body_pitch` is the hang inversion from [`bat_body_pitch`]
/// (Rx(π) about the body pivot flips the whole model upside-down).
pub fn bat_pose(tick: u64, hanging: bool, scale: f32) -> PartPose {
    let wing_roll = if hanging {
        0.0
    } else {
        ((tick as f32) * 0.9).sin() * 0.8
    };
    PartPose {
        wing_roll,
        scale,
        body_pitch: bat_body_pitch(hanging),
        ..PartPose::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{build_part_mesh, fits_in_texture, unfold_rect};

    fn rects_any(_name: &str) -> Option<[u16; 4]> {
        Some([0, 0, 64, 64])
    }

    fn build(parts: &[PartBox], pose: &PartPose, tex_w: u32, tex_h: u32) -> crate::Mesh {
        build_part_mesh(
            parts, pose, &rects_any, 64, 64, tex_w, tex_h, [0.0; 3], 0.0, false,
        )
    }

    fn only(parts: &[PartBox], id: u8) -> Vec<PartBox> {
        parts.iter().copied().filter(|p| p.id == id).collect()
    }

    /// Spec §4 face rects for a part: [top, bottom, west, north, east, south].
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

    fn assert_fits(parts: &[PartBox], tex_w: u32, tex_h: u32) {
        for p in parts {
            assert!(
                fits_in_texture(p, tex_w, tex_h),
                "part {} size {:?} off {:?} unfold {:?} must fit {tex_w}x{tex_h}",
                p.id,
                p.size,
                p.tex_offset,
                unfold_rect(p)
            );
            for r in face_rects(p) {
                assert!(
                    r[0] + r[2] <= tex_w && r[1] + r[3] <= tex_h,
                    "face rect {r:?} of part {} outside texture",
                    p.id
                );
            }
        }
    }

    #[test]
    fn rabbit_parts_fit_and_dims_pinned() {
        let parts = rabbit_model(RABBIT_BROWN);
        assert_eq!(
            parts.len(),
            13,
            "body+head+2 ears+tail+2 front+2 shin+2 haunch+2 feet"
        );
        assert_fits(&parts, 64, 32);
        // Pixel-derived dims/offsets pinned (module-doc table).
        let body = only(&parts, PART_BODY)[0];
        assert_eq!(body.size, [6.0, 5.0, 10.0]);
        assert_eq!(body.tex_offset, [0, 0]);
        assert_eq!(unfold_rect(&body), [0, 0, 32, 15]);
        let head = only(&parts, PART_HEAD)[0];
        assert_eq!(head.size, [5.0, 4.0, 5.0]);
        assert_eq!(head.tex_offset, [32, 0]);
        assert_eq!(unfold_rect(&head), [32, 0, 20, 9]);
        for (id, off) in [(PART_EAR_LEFT, [52, 0]), (PART_EAR_RIGHT, [52, 0])] {
            let ear = only(&parts, id)[0];
            assert_eq!(ear.size, [5.0, 5.0, 1.0]);
            assert_eq!(ear.tex_offset, off);
        }
        let tail = only(&parts, PART_TAIL)[0];
        assert_eq!(tail.size, [3.0, 3.0, 2.0]);
        assert_eq!(tail.tex_offset, [52, 6]);
        let fl = only(&parts, PART_LEG_FL)[0];
        assert_eq!(fl.size, [2.0, 7.0, 2.0]);
        assert_eq!(fl.tex_offset, [0, 15]);
        let fr = only(&parts, PART_LEG_FR)[0];
        assert_eq!(fr.tex_offset, [8, 15]);
        // Hind leg assembly: 3 boxes per side sharing the leg id.
        assert_eq!(only(&parts, PART_LEG_BL).len(), 3, "shin+haunch+foot");
        assert_eq!(only(&parts, PART_LEG_BR).len(), 3);
        // All hind boxes share the hip pivot (rigid swing assembly).
        for p in only(&parts, PART_LEG_BL) {
            assert_eq!(p.pivot, [3.5, 5.0, 0.5], "BL box pivot");
        }
        for p in only(&parts, PART_LEG_BR) {
            assert_eq!(p.pivot, [-3.5, 5.0, 0.5], "BR box pivot");
        }
        assert!(parts.iter().all(|p| p.layer == 0));
    }

    #[test]
    fn rabbit_one_geometry_all_skin_variants() {
        let base = rabbit_model(RABBIT_BROWN);
        for v in 0..8u8 {
            let m = rabbit_model(v);
            assert_eq!(m.len(), base.len(), "variant {v} part count");
            for (a, b) in m.iter().zip(base.iter()) {
                assert_eq!(a.id, b.id, "variant {v} id");
                assert_eq!(a.offset, b.offset, "variant {v} offset");
                assert_eq!(a.size, b.size, "variant {v} size");
                assert_eq!(a.tex_offset, b.tex_offset, "variant {v} tex offset");
                assert_eq!(a.pivot, b.pivot, "variant {v} pivot");
                assert_eq!(a.rotation, b.rotation, "variant {v} rotation");
                assert_eq!(a.mirror, b.mirror, "variant {v} mirror");
                assert_eq!(a.layer, b.layer, "variant {v} layer");
                assert_eq!(a.texture, rabbit_texture_name(v), "variant {v} texture");
            }
        }
        // Exact skin names pinned (spec §1.3; allowlist membership is
        // asserted in species_texture_names_in_entity_atlas_allowlist).
        assert_eq!(
            RABBIT_TEXTURES,
            [
                "entity/rabbit/brown",
                "entity/rabbit/white",
                "entity/rabbit/black",
                "entity/rabbit/white_splotched",
                "entity/rabbit/salt",
                "entity/rabbit/gold",
                "entity/rabbit/toast",
                "entity/rabbit/caerbannog",
            ]
        );
        assert_eq!(
            rabbit_texture_name(RABBIT_CAERBANNOG),
            TEX_RABBIT_CAERBANNOG
        );
        assert_eq!(
            rabbit_texture_name(99),
            "entity/rabbit/brown",
            "fallback brown"
        );
        assert_fits(&rabbit_model(RABBIT_CAERBANNOG), 64, 32);
    }

    #[test]
    fn squid_mantle_and_eight_tentacles() {
        let parts = squid_model();
        assert_eq!(parts.len(), 9, "mantle + 8 tentacles");
        assert_fits(&parts, 64, 32);
        let mantle = only(&parts, PART_BODY)[0];
        assert_eq!(mantle.size, [12.0, 16.0, 12.0]);
        assert_eq!(mantle.tex_offset, [0, 0]);
        assert_eq!(mantle.texture, TEX_SQUID);
        assert_eq!(unfold_rect(&mantle), [0, 0, 48, 28]);
        // No eye boxes: exactly the mantle + tentacle ids, nothing else.
        let mut ids: Vec<u8> = parts.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        let mut expect = vec![PART_BODY];
        expect.extend_from_slice(&PART_TENTACLES);
        expect.sort_unstable();
        assert_eq!(ids, expect);
        for (i, id) in PART_TENTACLES.iter().enumerate() {
            let t = only(&parts, *id);
            assert_eq!(t.len(), 1, "tentacle {i}");
            assert_eq!(t[0].size, [2.0, 18.0, 2.0]);
            assert_eq!(t[0].tex_offset, [48, 0], "tentacles share one unfold");
            assert_eq!(t[0].texture, TEX_SQUID);
            // Ring placement: pivot on radius-4 circle at mantle bottom.
            let r2 = t[0].pivot[0] * t[0].pivot[0] + t[0].pivot[2] * t[0].pivot[2];
            assert!((r2 - 16.0).abs() < 1e-3, "tentacle {i} ring radius^2 {r2}");
            assert_eq!(t[0].pivot[1], 18.0, "tentacle {i} pivot height");
        }
        // Tentacle spread angles are distinct (no two pivots coincide).
        let mut pivots: Vec<[f32; 3]> = PART_TENTACLES
            .iter()
            .map(|id| only(&parts, *id)[0].pivot)
            .collect();
        pivots.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap());
        pivots.dedup();
        assert_eq!(pivots.len(), 8);
    }

    #[test]
    fn squid_pose_tentacle_slots_and_body_pitch() {
        // Spec §8.2: sin(tick*0.25 + slot*pi/2)*0.35. At tick 0:
        // [0, 0.35, ~0, -0.35].
        let p = squid_pose(0, 0.0, 1.0);
        assert!((p.leg_swing[0]).abs() < 1e-6, "slot0 {:?}", p.leg_swing);
        assert!(
            (p.leg_swing[1] - 0.35).abs() < 1e-6,
            "slot1 {:?}",
            p.leg_swing
        );
        assert!(p.leg_swing[2].abs() < 1e-6, "slot2 {:?}", p.leg_swing);
        assert!(
            (p.leg_swing[3] + 0.35).abs() < 1e-6,
            "slot3 {:?}",
            p.leg_swing
        );
        // Half period later (tick*0.25 = pi/2): slots rotate by one.
        let p2 = squid_pose(6, 0.0, 1.0); // sin(1.5)≈0.997
        assert!(
            (p2.leg_swing[0] - 0.35 * 1.5f32.sin()).abs() < 1e-6,
            "rot {:?}",
            p2.leg_swing
        );
        // Body pitch formula clamp(-vel_y*2, -0.4, 0.4) exact (spec §8.2).
        assert_eq!(squid_body_pitch(0.0), 0.0);
        assert!((squid_body_pitch(0.1) + 0.2).abs() < 1e-7);
        assert_eq!(squid_body_pitch(10.0), -0.4);
        assert_eq!(squid_body_pitch(-10.0), 0.4);
        assert_eq!(squid_body_pitch(f32::NAN), 0.0);
        // Vertex sanity + tentacle motion: 9 boxes * 24 verts; between
        // tick 0 (slot0 swing 0) and tick 6 (slot0 swing ~0.349) the
        // slot-mapped tentacles move while the mantle does not.
        let parts = squid_model();
        let m0 = build(&parts, &squid_pose(0, 0.0, 1.0), 64, 32);
        let m6 = build(&parts, &squid_pose(6, 0.0, 1.0), 64, 32);
        assert_eq!(m0.vertices.len(), 9 * 24);
        assert_eq!(m0.indices.len(), 9 * 36);
        let idx = |id: u8| parts.iter().position(|p| p.id == id).unwrap();
        for id in [PART_TENTACLE_0, PART_TENTACLE_1, PART_TENTACLE_4] {
            let s = idx(id) * 24;
            let moved = (0..24).any(|k| m0.vertices[s + k].pos != m6.vertices[s + k].pos);
            assert!(moved, "tentacle id {id} must swing between ticks");
        }
        let s = idx(PART_BODY) * 24;
        for k in 0..24 {
            assert_eq!(
                m0.vertices[s + k].pos,
                m6.vertices[s + k].pos,
                "mantle vertex {k} static"
            );
        }
    }

    #[test]
    fn bat_parts_fit_64x64_and_dims_pinned() {
        let parts = bat_model();
        assert_eq!(parts.len(), 6, "body+head+2 ears+2 wings, no legs");
        assert_fits(&parts, 64, 64);
        let head = only(&parts, PART_HEAD)[0];
        assert_eq!(head.size, [6.0, 6.0, 6.0]);
        assert_eq!(head.tex_offset, [0, 0]);
        let body = only(&parts, PART_BODY)[0];
        assert_eq!(body.size, [6.0, 12.0, 6.0]);
        assert_eq!(body.tex_offset, [0, 16]);
        assert_eq!(unfold_rect(&body), [0, 16, 24, 18]);
        for id in [PART_EAR_LEFT, PART_EAR_RIGHT] {
            let ear = only(&parts, id)[0];
            assert_eq!(ear.size, [3.0, 4.0, 1.0]);
            assert_eq!(ear.tex_offset, [24, 0]);
            assert_eq!(ear.texture, TEX_BAT);
        }
        for id in [PART_WING_LEFT, PART_WING_RIGHT] {
            let wing = only(&parts, id)[0];
            assert_eq!(wing.size, [4.0, 11.0, 1.0]);
            assert_eq!(wing.tex_offset, [43, 1]);
            assert_eq!(unfold_rect(&wing), [43, 1, 10, 12]);
        }
        assert!(parts.iter().all(|p| p.texture == TEX_BAT && p.layer == 0));
        assert!(parts
            .iter()
            .all(|p| p.id != PART_LEG_FL && p.id != PART_LEG_FR));
    }

    #[test]
    fn bat_wing_flap_moves_wing_vertices_only() {
        let parts = bat_model();
        let idx = |id: u8| parts.iter().position(|p| p.id == id).unwrap();
        let rest = build(&parts, &bat_pose(0, false, 1.0), 64, 64);
        let flap = build(&parts, &bat_pose(2, false, 1.0), 64, 64);
        assert_eq!(rest.vertices.len(), 6 * 24);
        // tick 0: sin(0)=0 roll. tick 2: sin(1.8)*0.8 ≈ 0.779 roll.
        let roll = bat_pose(2, false, 1.0).wing_roll;
        assert!((roll - 0.8 * 1.8f32.sin()).abs() < 1e-6, "wing_roll {roll}");
        assert_eq!(bat_pose(0, false, 1.0).wing_roll, 0.0);
        for id in [PART_WING_LEFT, PART_WING_RIGHT] {
            let s = idx(id) * 24;
            let moved = (0..24).any(|k| rest.vertices[s + k].pos != flap.vertices[s + k].pos);
            assert!(moved, "wing id {id} vertices must move under flap");
            // Wing tips (largest |x| verts) rise under positive roll.
            let tip = |m: &crate::Mesh| {
                (0..24)
                    .map(|k| m.vertices[s + k].pos)
                    .max_by(|a, b| a[0].abs().partial_cmp(&b[0].abs()).unwrap())
                    .unwrap()
            };
            assert!(tip(&flap)[1] > tip(&rest)[1], "wing id {id} tip rises");
        }
        // Body and head vertices are untouched by wing_roll.
        for id in [PART_BODY, PART_HEAD, PART_EAR_LEFT, PART_EAR_RIGHT] {
            let s = idx(id) * 24;
            for k in 0..24 {
                assert_eq!(
                    rest.vertices[s + k].pos,
                    flap.vertices[s + k].pos,
                    "part {id} vertex {k} must not move under wing flap"
                );
            }
        }
    }

    #[test]
    fn bat_hang_pose_inversion() {
        // Spec §8.3 formulas: hanging => wing_roll 0, body_pitch pi.
        assert_eq!(bat_body_pitch(true), core::f32::consts::PI);
        assert_eq!(bat_body_pitch(false), 0.0);
        assert_eq!(
            bat_pose(2, true, 1.0).wing_roll,
            0.0,
            "folded while hanging"
        );
        assert_eq!(bat_pose(2, true, 1.0).body_pitch, core::f32::consts::PI);
        assert!(
            bat_pose(2, false, 1.0).wing_roll > 0.7,
            "flapping in flight"
        );
        assert_eq!(bat_pose(2, false, 1.0).body_pitch, 0.0);
        // Builder-level inversion: Rx(pi) about the PART_BODY pivot
        // [0,10,0]px flips the head (top y=17px) below the pivot.
        let parts = bat_model();
        let head_idx = parts.iter().position(|p| p.id == PART_HEAD).unwrap();
        let body = only(&parts, PART_BODY)[0];
        let piv_blk = body.pivot[1] / 16.0;
        let flying = build(&parts, &bat_pose(0, false, 1.0), 64, 64);
        let hanging = build(&parts, &bat_pose(0, true, 1.0), 64, 64);
        fn head_extreme(m: &crate::Mesh, head_idx: usize, top: bool) -> f32 {
            m.vertices[head_idx * 24..head_idx * 24 + 24]
                .iter()
                .map(|v| v.pos[1])
                .fold(if top { f32::MIN } else { f32::MAX }, |a, b| {
                    if top {
                        a.max(b)
                    } else {
                        a.min(b)
                    }
                })
        }
        let fly_top = head_extreme(&flying, head_idx, true);
        let hang_top = head_extreme(&hanging, head_idx, true);
        let hang_bot = head_extreme(&hanging, head_idx, false);
        assert!(
            (fly_top - 17.0 / 16.0).abs() < 1e-3,
            "flying head top {fly_top}"
        );
        assert!(fly_top > piv_blk, "flying head above body pivot");
        assert!(
            hang_top < piv_blk,
            "hanging head below body pivot: {hang_top} vs {piv_blk}"
        );
        // Rx(pi) about the 10px pivot: head span 11..17px -> 3..9px.
        assert!(
            (hang_bot - 3.0 / 16.0).abs() < 1e-3,
            "hanging head bottom 17px->3px: {hang_bot}"
        );
        assert!(
            (hang_top - 9.0 / 16.0).abs() < 1e-3,
            "hanging head top 11px->9px: {hang_top}"
        );
    }

    #[test]
    fn rabbit_pose_hop_legs_ear_sweep_and_body_pitch() {
        // Hop gait: front pair together, hind counter-phase.
        let p = rabbit_pose(core::f64::consts::FRAC_PI_2, 0.0, 0.0, 0.0, 0, 1.0);
        assert!((p.leg_swing[0] - 0.5).abs() < 1e-6, "FL {:?}", p.leg_swing);
        assert_eq!(p.leg_swing[0], p.leg_swing[1], "front pair together");
        assert_eq!(p.leg_swing[2], -p.leg_swing[0], "hind counter-phase");
        assert_eq!(p.leg_swing[3], -p.leg_swing[0]);
        // Airborne (rising) ear sweep via head pitch; grounded: none.
        let rising = rabbit_pose(0.0, 0.3, 0.0, 0.1, 0, 1.0);
        assert!(
            (rising.head_pitch - (0.1 - 0.35)).abs() < 1e-7,
            "sweep {:?}",
            rising.head_pitch
        );
        let grounded = rabbit_pose(0.0, 0.0, 0.0, 0.1, 0, 1.0);
        assert_eq!(grounded.head_pitch, 0.1);
        let falling = rabbit_pose(0.0, -0.3, 0.0, 0.1, 0, 1.0);
        assert_eq!(falling.head_pitch, 0.1, "sweep only while vel_y>0");
        // Body-pitch helper: bounded ±0.3 while rising, 0 otherwise.
        assert_eq!(rabbit_body_pitch(3, 0.0), 0.0);
        assert_eq!(rabbit_body_pitch(3, -0.2), 0.0);
        for tick in 0..32u64 {
            let b = rabbit_body_pitch(tick, 0.3);
            assert!(b.abs() <= 0.3, "tick {tick} lean {b}");
            assert!((b - (-0.3 * ((tick as f32) * 0.35).sin())).abs() < 1e-7);
        }
        // Vertex sanity: 13 boxes. Ear sweep is live at vertex level
        // (ears are head-group): rising vs grounded at tick 0 (body
        // pitch 0 in both) moves ear/head verts, body verts static.
        let parts = rabbit_model(0);
        let m = build(&parts, &PartPose::default(), 64, 32);
        assert_eq!(m.vertices.len(), 13 * 24);
        assert_eq!(m.indices.len(), 13 * 36);
        let grounded = build(&parts, &rabbit_pose(0.0, 0.0, 0.0, 0.0, 0, 1.0), 64, 32);
        let rising = build(&parts, &rabbit_pose(0.0, 0.3, 0.0, 0.0, 0, 1.0), 64, 32);
        let idx = |id: u8| parts.iter().position(|p| p.id == id).unwrap();
        for id in [PART_EAR_LEFT, PART_EAR_RIGHT, PART_HEAD] {
            let s = idx(id) * 24;
            let moved = (0..24).any(|k| grounded.vertices[s + k].pos != rising.vertices[s + k].pos);
            assert!(moved, "part {id} must move under ear-sweep head pitch");
        }
        let s = idx(PART_BODY) * 24;
        for k in 0..24 {
            assert_eq!(
                grounded.vertices[s + k].pos,
                rising.vertices[s + k].pos,
                "body vertex {k} static"
            );
        }
    }

    #[test]
    fn species_texture_names_in_entity_atlas_allowlist() {
        // Exact sprite names (spec §1.3/§4) resolve in I1's allowlist.
        assert_eq!(TEX_SQUID, "entity/squid");
        assert_eq!(TEX_BAT, "entity/bat");
        assert_eq!(TEX_RABBIT_CAERBANNOG, "entity/rabbit/caerbannog");
        let allow = crate::atlas::ENTITY_ATLAS_ALLOWLIST;
        for v in 0..8u8 {
            let name = rabbit_texture_name(v);
            assert!(
                allow.contains(&name),
                "rabbit variant {v} {name} in allowlist"
            );
            assert!(rabbit_model(v).iter().all(|p| p.texture == name));
        }
        for name in [TEX_SQUID, TEX_BAT] {
            assert!(allow.contains(&name), "{name} in allowlist");
        }
        assert!(squid_model().iter().all(|p| p.texture == TEX_SQUID));
        assert!(bat_model().iter().all(|p| p.texture == TEX_BAT));
    }
}
