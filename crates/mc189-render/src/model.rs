//! Wave-4 entity model system (spec `docs/waves/wave-04-spec.md` §4/§7/§8):
//! frozen [`PartBox`]/[`PartPose`] types, the box-to-[`Mesh`](crate::Mesh)
//! builder, and the pig/sheep/cow/chicken part tables resolved against the
//! actual runtime textures (see "Derivation evidence" below).
//!
//! # Conventions (pinned here + by tests)
//!
//! - Model space is **pixels**, ground-up: origin at the feet centre, `+y`
//!   up, `+z` front (the animal faces `+z` at yaw 0), `+x` = animal's left
//!   hand side when facing `+z` (right-handed: `x cross y = z`). The builder
//!   converts px/16 to blocks, then applies entity yaw exactly as spec §4:
//!   `wx = lx*cosY - lz*sinY; wz = lx*sinY + lz*cosY` (yaw 90deg => front
//!   faces `-x`, matching `PlayerBody::forward_xz`), then adds `origin`.
//! - For a part, `offset`..`offset+size` is the box in its **local
//!   (pre-rotation) frame** and `pivot` is the rotation centre in the same
//!   px frame. For the common zero-rotation parts the local frame *is* the
//!   ground-up frame (`offset` = ground-up min corner). The quadruped
//!   bodies carry base rotation `Rx(-90deg)` about their centre pivot (the
//!   vanilla `ModelQuadruped` layout): local `dy` becomes world length
//!   (`-z`..`+z`), local `dz` becomes world height, so their local `offset`
//!   is `pivot - size/2` per axis. Builder rotation is `Rz*Ry*Rx`
//!   (right-handed) about `pivot`, then pose rotations about the relevant
//!   pivot, then uniform `pose.scale` about the feet origin.
//! - **Painted-front rule (pixel-derived, documented deviation from the
//!   spec's implicit assumption):** in every Wave-4 texture the painted
//!   front face (eyes/nostrils/beak) is the unfold *north* rect
//!   `(u+dz, v+dz, dx, dy)`, not the south rect. The builder's face table
//!   below follows spec §4 literally (world `+z` samples the south rect),
//!   so head-group parts (heads, snouts, beaks, wattles, horns) and the
//!   chicken legs carry base `Ry(pi)` about their own box centre, which
//!   turns the painted north face to `+z` without moving the box. The
//!   `eyes_on_painted_front` test pins this for all four species.
//! - Face UV rects (texel space, y-down, unfold origin `(u,v)`, size
//!   `(dx,dy,dz)` = stored `size`): top(+Y) `(u+dz, v, dx, dz)`;
//!   bottom(-Y) `(u+dz+dx, v, dx, dz)`; west(-X) `(u, v+dz, dz, dy)`;
//!   north(-Z) `(u+dz, v+dz, dx, dy)`; east(+X) `(u+dz+dx, v+dz, dz, dy)`;
//!   south(+Z) `(u+2dz+dx, v+dz, dx, dy)`. Quad corners in order
//!   `[top-left, bottom-left, bottom-right, top-right]` of the face rect
//!   (image axes: `+u` to the viewer's right outside the face, `+v` down;
//!   top face `+v` = `+z`, bottom face `+v` = `-z`), wound so
//!   `(v1-v0) x (v2-v0)` is the outward normal; triangles `(0,1,2),(0,2,3)`.
//! - Atlas UVs use the `atlas::uv_rect` half-texel inset at sprite level
//!   applied to the face's fraction of the sprite, and the glow backend's
//!   vertical flip (`v_gl = 1 - v_pixel`), matching `mesher::sprite_uv`.
//!   A texture name with no atlas rect (or zero atlas/texture dims) yields
//!   UV `(0,0)` on every vertex: the part samples transparent padding and
//!   is discarded by the entity layer's alpha test instead of showing a
//!   wrong texture.
//! - `mirror=true` swaps the east/west face rects and flips `u` inside
//!   those two faces (spec §4); geometry is unchanged.
//! - `layer=1` is a **wool/growth overlay** (vanilla `ModelRenderer.addBox`
//!   growth): geometry is expanded by 1px on every side (offset-1,
//!   size+2) while UVs are computed from the stored `size`/`tex_offset`
//!   (the texture dims). This is forced by the pixels: `sheep_fur` body
//!   and leg alpha rects are *identical* to the core rects while the
//!   in-game wool geometry is larger (see evidence table).
//! - `layer>=2` is an **overlay with no growth** (Wave-5 spec §5):
//!   geometry is identical to the same box at `layer=0` and UVs come
//!   from the stored `size`/`tex_offset`. Horse markings/armor, the
//!   wolf collar and the pig saddle reuse their core box definitions
//!   this way (same offset/size/pivot/rotation, different
//!   `texture`/`layer`), so an overlay tracks its core part's pose
//!   exactly. Only `layer==1` grows — pinned by
//!   `layer2_overlay_geometry_equals_layer0_and_layer1_grows`.
//! - Pose rotations (right-handed, model frame, applied after base): head
//!   group (head+snout/beak/wattle/horns/wool head) about the `PART_HEAD`
//!   pivot by `Ry(head_yaw) * Rx(head_pitch + graze_pitch)` — positive
//!   pitch pitches the front down; legs about their own pivot by
//!   `Rx(leg_swing[i])` — positive swing moves the foot toward `-z`
//!   (rearward); wings about their own pivot by `Rz(+wing_roll)` for the
//!   `+x` wing and `Rz(-wing_roll)` for the `-x` wing (symmetric flap
//!   up). Wave-5 additions: tail parts (`PART_TAIL`) rotate by
//!   `Ry(tail_wag)` about their own pivot; tentacle parts
//!   (`PART_TENTACLE_0..=7`) rotate by `Rx(leg_swing[(id-20)%4])` about
//!   their own pivot (the extended `leg_index` mapping — 8 tentacles
//!   share 4 swing slots in staggered pairs); finally `body_pitch`
//!   rotates **every** part by `Rx(body_pitch)` about the `PART_BODY`
//!   pivot (the feet origin when no body part is present), after the
//!   part-local pose above and before `scale`/entity yaw. At
//!   `body_pitch=0` that stage is skipped, so Wave-4 zero-pose meshes
//!   are bit-identical. Bat wings reuse `PART_WING_LEFT/RIGHT` +
//!   `wing_roll` (no new ids). Wave-6 addition: `head_scale` uniformly
//!   scales head-group points about the `PART_HEAD` pivot **before**
//!   `Ry(head_yaw) * Rx(head_pitch + graze_pitch)` (normals are
//!   unchanged: a uniform scale does not rotate directions);
//!   non-finite/<=0 reads as 1.0 and exactly 1.0 skips the stage, so
//!   Wave-4/5 meshes are bit-identical. Mooshroom cap parts
//!   (`PART_MUSHROOM_1..=3`, Wave 6) are body-attached, **not** head
//!   group: head yaw/pitch/scale leave them untouched, while their
//!   base rotation still applies about their own pivot and they take
//!   the all-parts `body_pitch` stage like every other part.
//! - Face shading is baked by the rotated (post-base, post-pose,
//!   pre-entity-yaw) normal's dominant axis: +Y 255, -Y 128, +/-Z 204,
//!   +/-X 153, alpha 255; `hurt` multiplies RGB by (1.0, 0.3, 0.3).
//!   `light=[15,15]` (fullbright, KD per spec). Normals are the fully
//!   rotated (including entity yaw) unit normals quantized to i8*127.
//!
//! # Derivation evidence (python/PIL decode of the 64x32 runtime PNGs)
//!
//! Method: alpha run-lengths per row + per-face-rect occupancy + dominant
//! colours / exact dark-pixel coordinates. Every resolved part below has
//! **100% opaque painted faces** and exactly **0% on attachment faces**
//! (pig snout south/back, chicken head bottom, chicken wattle+leg
//! south/bottom, cow udder east/south) — the fits are exact, so dims and
//! tex offsets quoted HIGH are measured, not recalled. Unfold arithmetic
//! must fit 64x32; `fits_in_texture` + tests enforce it for every part.
//!
//! | Part | Size (dx,dy,dz) | Tex | Conf | Pixel evidence |
//! |---|---|---|---|---|
//! | Pig head | 8,8,8 | (0,0) | HIGH | top rows0-7 cols8-23, sides rows8-15 cols0-31; eyes (black px) at (8,11),(15,11) = north-face edges |
//! | Pig snout | 4,3,1 | (16,16) | HIGH | nostril px at (17,18),(20,18) on north rect; south rect 0% (back against head) |
//! | Pig body | 10,16,8 | (28,8) | HIGH | alpha block cols28-63 rows8-31 = 36x24 unfold; top strip cols36-55 rows8-15 => dz=8, dx=10, dy=16. Spec candidate permutation (dz=16) overflows; resolved. Base Rx(-90deg): world 10 wide x 8 tall x 16 long |
//! | Pig legs x4 | 4,6,4 | (0,16) | HIGH | top cols4-11 rows16-19, sides cols0-15 rows20-25 |
//! | Sheep head | 6,6,8 | (0,0) | HIGH | top cols8-19 rows0-7, sides cols0-27 rows8-13; eyes at (8,10),(13,10) on north rect |
//! | Sheep body | 8,16,6 | (28,8) | MED-HIGH | side strip cols28-55 rows14-29 (28x16), top strip cols34-51 rows8-13 => dz=6, dy=16, dx+dz=14. Alternative (9,17,5) misplaces every strip boundary by 1px. Unresolved: extra opaque 2x6 rect at (50,8) in both sheep textures (tan core / white fur), fits an ear box (1,6,1) with east/south/bottom unpainted — no such part is recalled and geometry would be a 6px stick, so ears are **omitted, LOW**, Wave-6 arbiter |
//! | Sheep legs x4 | 4,12,4 | (0,16) | HIGH | top cols4-11 rows16-19, sides cols0-15 rows20-31 (dy=12) |
//! | Sheep wool body | 8,16,6 (=core tex dims) | (28,8) on sheep_fur | HIGH (tex), growth rule above | fur body alpha rect identical to core (cols28-55 rows8-29, all faces 100%) |
//! | Sheep wool head | 6,6,6 | (0,0) on sheep_fur | HIGH (tex) | fur head top cols6-17 rows0-5, sides cols0-23 rows6-11 => (6,6,6), differs from core (6,6,8); layer=1 growth gives 8x8x8 geometry |
//! | Cow head | 8,8,6 | (0,0) | HIGH | top cols6-21 rows0-5 (dz=6), sides cols0-27 rows6-13; eyes (6,9),(13,9) + nostrils (8,12),(11,12) on north rect. Spec candidate dz=8 rejected. Muzzle is painted on this box (pink px (2..4,15..16, rows7-9) wrap the front corners, grey nose rows11-13) — **no separate muzzle part** |
//! | Cow horns x2 | 1,3,1 | (22,0) shared | HIGH | rect 4x4 cols22-25 rows0-3: top row0 cols23-24, sides rows1-3 cols22-25, grey horn px rows2-3. Base Rz -/+0.35 by side (RECALL, LOW) |
//! | Cow body | 12,18,10 | (18,4) | HIGH | alpha block cols18-61 rows4-31 (44x28); top strip rows4-13 cols28-51 (dz=10, dx=12), side strip rows14-31 (dy=18). Spec candidate (10,20,14) rejected. World: 12 wide x 10 tall x 18 long. Belly pink (30-35,26-31) sits on the north rect => north face is the underside under Rx(-90deg) (MED-HIGH); front/rear rect assignment MEDIUM |
//! | Cow legs x4 | 4,12,4 | (0,16) | HIGH | as sheep legs; hoof-dark row31 cols0-11 |
//! | Cow udder | 5,6,1 | (52,0) | LOW | painted rect cols52-63 rows0-6 (12x7) fits unfold (5,6,1) exactly to the texture edge; north/west/top/bottom 100% pink (centre shading ce9191 cols53-56 rows2-5), east/south 0%. Slab placement under rear belly is recalled geometry — flagged, Wave-6 arbiter. (Belly pink inside the body texture above is separate painting.) |
//! | Chicken body | 6,8,6 | (0,9) | HIGH | top cols6-17 rows9-14, sides cols0-23 rows15-22 |
//! | Chicken head | 4,6,3 | (0,0) | MED-HIGH | top face cols3-6 rows0-2 (dx4 x dz3), sides cols0-13 rows3-8 (west3+north4+east3+south4, dy=6); eyes (3,4),(6,4) on north rect; bottom rect 0% (neck). Spec candidate (5,6,5) rejected |
//! | Chicken beak | 4,2,2 | (14,0) | HIGH | cols14-25 rows0-3 full: top rows0-1 cols16-23, sides rows2-3 cols14-25; orange-tan (193,147,67)/(150,114,52). Spec offset (14,4) rejected (that rect is the wattle) |
//! | Chicken wattle | 4,2,2 | (14,4) | MED-HIGH | bright red (255,0,0): top cols16-19 rows4-5, sides cols14-21 rows6-7; bottom+south 0% (attachment). Spec candidate (2,2,1)@(14,7) rejected |
//! | Chicken wings x2 | 1,4,6 | (24,13) | HIGH | top cols30-31 rows13-18 (dz=6, dx=1), sides cols24-37 rows19-22 (dy=4). Spec offset (0,22) rejected |
//! | Chicken legs x2 | 1,2,1 | (32,0) shared | LOW-MED | pale yellow (224,204,105): top px (33,0), sides cols32-34 rows1-2; south+bottom 0%. Unresolved: separate pale 1x5 line at col36 rows3-7 (fits a lone west face) — not modelled, flagged LOW |
//!
//! Placement pivots/offsets (px) are recalled vanilla-style values
//! constrained by the measured texture dims and the AABB heights
//! (pig top 14px~0.9, sheep 20px~1.3 with head, cow body top 22px +
//! head/horns overhang the 1.3 AABB — vanilla-like model overhang,
//! KD-noted per spec §7; chicken top ~14px vs 0.7 AABB, KD-noted).
//! Wave 6 screenshot-compare is the pixel-parity arbiter for every
//! LOW/MEDIUM row above; nothing LOW is silently presented as confirmed.

use crate::{Mesh, Vertex};

/// Part id: head (pose pivot source for the whole head group).
pub const PART_HEAD: u8 = 0;
/// Part id: body.
pub const PART_BODY: u8 = 1;
/// Part id: front-left leg (leg_swing[0]; chicken legs use FL/FR).
pub const PART_LEG_FL: u8 = 2;
/// Part id: front-right leg (leg_swing[1]).
pub const PART_LEG_FR: u8 = 3;
/// Part id: back-left leg (leg_swing[2]).
pub const PART_LEG_BL: u8 = 4;
/// Part id: back-right leg (leg_swing[3]).
pub const PART_LEG_BR: u8 = 5;
/// Part id: pig snout (head group).
pub const PART_SNOUT: u8 = 6;
/// Part id: cow horn on the animal's left (+x side) (head group).
pub const PART_HORN_LEFT: u8 = 7;
/// Part id: cow horn on the animal's right (-x side, mirrored) (head group).
pub const PART_HORN_RIGHT: u8 = 8;
/// Part id: cow udder slab (LOW confidence, see module docs).
pub const PART_UDDER: u8 = 9;
/// Part id: chicken beak (head group).
pub const PART_BEAK: u8 = 10;
/// Part id: chicken wattle (head group).
pub const PART_WATTLE: u8 = 11;
/// Part id: chicken wing on the +x side.
pub const PART_WING_LEFT: u8 = 12;
/// Part id: chicken wing on the -x side (mirrored).
pub const PART_WING_RIGHT: u8 = 13;
/// Part id: sheep wool head overlay (head group, layer 1).
pub const PART_WOOL_HEAD: u8 = 14;
/// Part id: sheep wool body overlay (layer 1).
pub const PART_WOOL_BODY: u8 = 15;
/// Part id: tail (Wave 5; `Ry(tail_wag)` about its own pivot).
pub const PART_TAIL: u8 = 16;
/// Part id: ear on the animal's left (+x side) (head group, Wave 5).
pub const PART_EAR_LEFT: u8 = 17;
/// Part id: ear on the animal's right (-x side) (head group, Wave 5).
pub const PART_EAR_RIGHT: u8 = 18;
/// Part id: mane (head group, Wave 5).
pub const PART_MANE: u8 = 19;
/// Part id: squid tentacle 0 (Wave 5; swing slot `(id-20)%4`).
pub const PART_TENTACLE_0: u8 = 20;
/// Part id: squid tentacle 1 (Wave 5; swing slot `(id-20)%4`).
pub const PART_TENTACLE_1: u8 = 21;
/// Part id: squid tentacle 2 (Wave 5; swing slot `(id-20)%4`).
pub const PART_TENTACLE_2: u8 = 22;
/// Part id: squid tentacle 3 (Wave 5; swing slot `(id-20)%4`).
pub const PART_TENTACLE_3: u8 = 23;
/// Part id: squid tentacle 4 (Wave 5; swing slot `(id-20)%4`).
pub const PART_TENTACLE_4: u8 = 24;
/// Part id: squid tentacle 5 (Wave 5; swing slot `(id-20)%4`).
pub const PART_TENTACLE_5: u8 = 25;
/// Part id: squid tentacle 6 (Wave 5; swing slot `(id-20)%4`).
pub const PART_TENTACLE_6: u8 = 26;
/// Part id: squid tentacle 7 (Wave 5; swing slot `(id-20)%4`).
pub const PART_TENTACLE_7: u8 = 27;
/// Part id: wolf collar overlay (layer>=2, Wave 5; not head group).
pub const PART_COLLAR: u8 = 28;
/// Part id: mooshroom cap 1 (Wave 6; body-attached, not head group —
/// head yaw/pitch/`head_scale` do not move it; its base rotation is
/// about its own pivot and it takes the `body_pitch` stage).
pub const PART_MUSHROOM_1: u8 = 29;
/// Part id: mooshroom cap 2 (Wave 6; body-attached, not head group).
pub const PART_MUSHROOM_2: u8 = 30;
/// Part id: mooshroom cap 3 (Wave 6; body-attached, not head group).
pub const PART_MUSHROOM_3: u8 = 31;

/// Entity atlas sprite name for the pig texture (atlas allowlist name).
pub const TEX_PIG: &str = "entity/pig/pig";
/// Entity atlas sprite name for the sheep core texture.
pub const TEX_SHEEP: &str = "entity/sheep/sheep";
/// Entity atlas sprite name for the sheep wool (fur) overlay texture.
pub const TEX_SHEEP_FUR: &str = "entity/sheep/sheep_fur";
/// Entity atlas sprite name for the cow texture.
pub const TEX_COW: &str = "entity/cow/cow";
/// Entity atlas sprite name for the mooshroom texture (Wave 6;
/// 64x32, alpha-identical to the cow texture per spec §1.3).
pub const TEX_MOOSHROOM: &str = "entity/cow/mooshroom";
/// Entity atlas sprite name for the chicken texture.
pub const TEX_CHICKEN: &str = "entity/chicken";

/// One textured box part (frozen Wave-4 spec §4 fields).
///
/// `offset`/`size`/`pivot` are model pixels (see module docs for the
/// local-vs-ground-up frame rule for base-rotated parts); `tex_offset`
/// is the unfold origin in the part's own texture (64x32 in Wave 4);
/// `rotation` is the base Euler in radians `[rx, ry, rz]` applied
/// `Rz*Ry*Rx` about `pivot`; `layer` 0 = core, 1 = growth overlay
/// (geometry +1px/side, UVs from stored `size`), >=2 = no-growth
/// overlay (geometry identical to layer 0, UVs from stored `size`);
/// `texture` is the entity-atlas sprite name.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartBox {
    pub id: u8,
    pub offset: [f32; 3],
    pub size: [f32; 3],
    pub tex_offset: [u16; 2],
    pub pivot: [f32; 3],
    pub rotation: [f32; 3],
    pub mirror: bool,
    pub layer: u8,
    pub texture: &'static str,
}

/// Per-frame pose for [`build_part_mesh`] (frozen Wave-4 spec §4 fields).
/// Angles are radians; `scale` is a uniform model scale about the feet
/// origin (1.0 = adult). Non-finite angles read as 0 and a non-finite or
/// non-positive `scale` reads as 1. Wave-6 `head_scale` follows the
/// same guard (non-finite/<=0 reads as 1.0, the bit-identical default).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartPose {
    pub head_yaw: f32,
    pub head_pitch: f32,
    /// Radians per leg, order FL, FR, BL, BR.
    pub leg_swing: [f32; 4],
    pub wing_roll: f32,
    /// Extra downward head pitch (sheep graze); added to `head_pitch`.
    pub graze_pitch: f32,
    pub scale: f32,
    /// Wave-5: `Rx` about the `PART_BODY` pivot applied to all parts
    /// after part-local pose, before scale/yaw (bat hang `PI`, squid
    /// tilt, rabbit hop lean). 0.0 = no body rotation.
    pub body_pitch: f32,
    /// Wave-5: `Ry` about each tail part's own pivot. 0.0 = no wag.
    pub tail_wag: f32,
    /// Wave-6: uniform scale of head-group points about the
    /// `PART_HEAD` pivot, applied before head yaw/pitch. 1.0 = no
    /// scaling (the stage is skipped, so Wave-4/5 meshes are
    /// bit-identical); non-finite or <= 0 reads as 1.0.
    pub head_scale: f32,
}

impl Default for PartPose {
    fn default() -> Self {
        Self {
            head_yaw: 0.0,
            head_pitch: 0.0,
            leg_swing: [0.0; 4],
            wing_roll: 0.0,
            graze_pitch: 0.0,
            scale: 1.0,
            body_pitch: 0.0,
            tail_wag: 0.0,
            head_scale: 1.0,
        }
    }
}

/// Texel unfold rect `[u, v, w, h]` of a part's box in its own texture:
/// `w = 2*dx + 2*dz`, `h = dz + dy` from the stored (texture) size.
/// Saturates at u16 range for out-of-range part definitions.
pub fn unfold_rect(part: &PartBox) -> [u16; 4] {
    let d = tex_dims(part.size);
    let w = (2 * d[0] + 2 * d[2]).min(u16::MAX as u32);
    let h = (d[2] + d[1]).min(u16::MAX as u32);
    [part.tex_offset[0], part.tex_offset[1], w as u16, h as u16]
}

/// True when the part's whole unfold fits inside a `tex_w`x`tex_h`
/// texture (the Wave-4 derivation-gate arithmetic check).
pub fn fits_in_texture(part: &PartBox, tex_w: u32, tex_h: u32) -> bool {
    let [u, v, w, h] = unfold_rect(part);
    u as u32 + w as u32 <= tex_w && v as u32 + h as u32 <= tex_h
}

fn tex_dims(size: [f32; 3]) -> [u32; 3] {
    let mut d = [0u32; 3];
    for (i, s) in size.iter().enumerate() {
        let r = if s.is_finite() { s.round() } else { 0.0 };
        d[i] = r.max(0.0) as u32;
    }
    d
}

/// Face texel rects `[top, bottom, west, north, east, south]`, each
/// `[u, v, w, h]` in the part texture (spec §4 table).
fn face_rects(part: &PartBox) -> [[u32; 4]; 6] {
    let [dx, dy, dz] = tex_dims(part.size);
    let u = part.tex_offset[0] as u32;
    let v = part.tex_offset[1] as u32;
    [
        [u + dz, v, dx, dz],               // top (+Y)
        [u + dz + dx, v, dx, dz],          // bottom (-Y)
        [u, v + dz, dz, dy],               // west (-X)
        [u + dz, v + dz, dx, dy],          // north (-Z)
        [u + dz + dx, v + dz, dz, dy],     // east (+X)
        [u + 2 * dz + dx, v + dz, dx, dy], // south (+Z)
    ]
}

fn finite_or_zero(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

fn rot_x(p: [f32; 3], a: f32) -> [f32; 3] {
    let a = finite_or_zero(a);
    let (s, c) = a.sin_cos();
    [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
}

fn rot_y(p: [f32; 3], a: f32) -> [f32; 3] {
    let a = finite_or_zero(a);
    let (s, c) = a.sin_cos();
    [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]
}

fn rot_z(p: [f32; 3], a: f32) -> [f32; 3] {
    let a = finite_or_zero(a);
    let (s, c) = a.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]
}

/// `Rz*Ry*Rx` applied to a vector (spec §4 base-rotation order).
fn rot_euler(p: [f32; 3], e: [f32; 3]) -> [f32; 3] {
    rot_z(rot_y(rot_x(p, e[0]), e[1]), e[2])
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn is_head_group(id: u8) -> bool {
    matches!(
        id,
        PART_HEAD
            | PART_SNOUT
            | PART_HORN_LEFT
            | PART_HORN_RIGHT
            | PART_BEAK
            | PART_WATTLE
            | PART_WOOL_HEAD
            | PART_EAR_LEFT
            | PART_EAR_RIGHT
            | PART_MANE
    )
}

fn leg_index(id: u8) -> Option<usize> {
    match id {
        PART_LEG_FL => Some(0),
        PART_LEG_FR => Some(1),
        PART_LEG_BL => Some(2),
        PART_LEG_BR => Some(3),
        // Wave-5 tentacles share the 4 swing slots in staggered pairs:
        // slot = (id - 20) % 4, rotated Rx about their own pivot.
        PART_TENTACLE_0 | PART_TENTACLE_4 => Some(0),
        PART_TENTACLE_1 | PART_TENTACLE_5 => Some(1),
        PART_TENTACLE_2 | PART_TENTACLE_6 => Some(2),
        PART_TENTACLE_3 | PART_TENTACLE_7 => Some(3),
        _ => None,
    }
}

/// Apply the pose rotation (no translation) for `part` to a vector that
/// is already base-rotated. Head-group parts rotate about the head
/// pivot for points and about the origin for directions — callers use
/// [`pose_point`] for points; this helper is the direction form. This
/// is the part-local stage only; the builder applies `body_pitch`
/// afterwards (to directions there, to points in [`pose_point`]).
fn pose_dir(part: &PartBox, head_pitch: f32, pose: &PartPose, n: [f32; 3]) -> [f32; 3] {
    if is_head_group(part.id) {
        rot_y(rot_x(n, head_pitch), pose.head_yaw)
    } else if let Some(i) = leg_index(part.id) {
        rot_x(n, pose.leg_swing[i])
    } else if part.id == PART_WING_LEFT {
        rot_z(n, pose.wing_roll)
    } else if part.id == PART_WING_RIGHT {
        rot_z(n, -pose.wing_roll)
    } else if part.id == PART_TAIL {
        rot_y(n, pose.tail_wag)
    } else {
        n
    }
}

fn pose_point(
    part: &PartBox,
    head_pivot: [f32; 3],
    body_pivot: [f32; 3],
    head_pitch: f32,
    pose: &PartPose,
    p: [f32; 3],
) -> [f32; 3] {
    let local = if is_head_group(part.id) {
        // Wave-6 head-scale stage: uniform scale of the head-group
        // offset about the PART_HEAD pivot, before head yaw/pitch.
        // Skipped at exactly 1.0 (like the body_pitch==0 skip below)
        // so Wave-4/5 meshes stay bit-identical; non-finite/<=0 => 1.0.
        let head_scale = if pose.head_scale.is_finite() && pose.head_scale > 0.0 {
            pose.head_scale
        } else {
            1.0
        };
        let rel = sub(p, head_pivot);
        let rel = if head_scale != 1.0 {
            [
                rel[0] * head_scale,
                rel[1] * head_scale,
                rel[2] * head_scale,
            ]
        } else {
            rel
        };
        let r = rot_y(rot_x(rel, head_pitch), pose.head_yaw);
        add(head_pivot, r)
    } else if leg_index(part.id).is_some()
        || part.id == PART_WING_LEFT
        || part.id == PART_WING_RIGHT
        || part.id == PART_TAIL
    {
        add(
            part.pivot,
            pose_dir(part, head_pitch, pose, sub(p, part.pivot)),
        )
    } else {
        p
    };
    // Wave-5 body stage: Rx about the PART_BODY pivot, after the
    // part-local pose above, before scale/yaw in the builder. Skipped
    // at exactly 0 so zero-pose (Wave-4) meshes are bit-identical.
    let body_pitch = finite_or_zero(pose.body_pitch);
    if body_pitch != 0.0 {
        add(body_pivot, rot_x(sub(local, body_pivot), body_pitch))
    } else {
        local
    }
}

fn shade_for(n_model: [f32; 3], hurt: bool) -> [u8; 4] {
    let (ax, ay, az) = (n_model[0].abs(), n_model[1].abs(), n_model[2].abs());
    let v: u8 = if ay >= ax && ay >= az {
        if n_model[1] >= 0.0 {
            255
        } else {
            128
        }
    } else if az >= ax {
        204
    } else {
        153
    };
    if hurt {
        let g = (v as f32 * 0.3).round() as u8;
        [v, g, g, 255]
    } else {
        [v, v, v, 255]
    }
}

fn norm_i8(x: f32) -> i8 {
    let c = if x.is_finite() {
        x.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    (c * 127.0).round() as i8
}

fn enc01(x: f32) -> u16 {
    if !x.is_finite() {
        return 0;
    }
    (x.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// Sprite-texel point `(tx, ty)` (y down, in the part texture) to frozen
/// `Vertex.uv` encoding, or `[0,0]` when the mapping is unavailable.
fn atlas_uv(
    sprite: Option<[u16; 4]>,
    atlas_w: u32,
    atlas_h: u32,
    tex_w: u32,
    tex_h: u32,
    tx: f32,
    ty: f32,
) -> [u16; 2] {
    let [sx, sy, sw, sh] = match sprite {
        Some(r) if atlas_w > 0 && atlas_h > 0 && tex_w > 0 && tex_h > 0 && r[2] > 0 && r[3] > 0 => {
            r
        }
        _ => return [0, 0],
    };
    // Half-texel inset at sprite level (atlas::uv_rect), then the face's
    // fraction of the sprite; v flips for the glow upload (mesher::sprite_uv).
    let u0 = (sx as f32 + 0.5) / atlas_w as f32;
    let u1 = (sx as f32 + sw as f32 - 0.5) / atlas_w as f32;
    let v0 = (sy as f32 + 0.5) / atlas_h as f32;
    let v1 = (sy as f32 + sh as f32 - 0.5) / atlas_h as f32;
    let u = u0 + (tx / tex_w as f32) * (u1 - u0);
    let v_pixel = v0 + (ty / tex_h as f32) * (v1 - v0);
    [enc01(u), enc01(1.0 - v_pixel)]
}

/// Face table: outward normal (box-local), unit-box corner offsets for
/// [TL, BL, BR, TR], and the matching (u01, v01) face-rect corners.
/// Unit corner component 1.0 selects offset+size on that axis.
const FACE_NORMALS: [[f32; 3]; 6] = [
    [0.0, 1.0, 0.0],  // top
    [0.0, -1.0, 0.0], // bottom
    [-1.0, 0.0, 0.0], // west
    [0.0, 0.0, -1.0], // north
    [1.0, 0.0, 0.0],  // east
    [0.0, 0.0, 1.0],  // south
];
const FACE_CORNERS: [[[f32; 3]; 4]; 6] = [
    // top (+Y): TL(x0,z0) BL(x0,z1) BR(x1,z1) TR(x1,z0) at y1
    [
        [0.0, 1.0, 0.0],
        [0.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
        [1.0, 1.0, 0.0],
    ],
    // bottom (-Y): TL(x0,z1) BL(x0,z0) BR(x1,z0) TR(x1,z1) at y0
    [
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 0.0, 1.0],
    ],
    // west (-X): TL(y1,z0) BL(y0,z0) BR(y0,z1) TR(y1,z1) at x0
    [
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 1.0],
    ],
    // north (-Z): TL(x1,y1) BL(x1,y0) BR(x0,y0) TR(x0,y1) at z0
    [
        [1.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    ],
    // east (+X): TL(y1,z1) BL(y0,z1) BR(y0,z0) TR(y1,z0) at x1
    [
        [1.0, 1.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
    ],
    // south (+Z): TL(x0,y1) BL(x0,y0) BR(x1,y0) TR(x1,y1) at z1
    [
        [0.0, 1.0, 1.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
    ],
];
const FACE_UV01: [[f32; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];

/// Build one entity mesh from `parts` in model (pixel) space.
///
/// Every part emits 24 vertices / 36 indices (6 quads). `rects` maps a
/// part's `texture` sprite name to its `[x, y, w, h]` atlas texel rect;
/// `atlas_w`/`atlas_h` are the entity atlas dimensions and
/// `tex_w`/`tex_h` the part texture dimensions (64x32 in Wave 4).
/// `origin` is the feet-centre world position (blocks), `yaw_deg` the
/// entity yaw in Minecraft degrees (0 = facing +z/south). See the module
/// docs for the full convention pin.
#[allow(clippy::too_many_arguments)] // frozen spec §4 signature
pub fn build_part_mesh(
    parts: &[PartBox],
    pose: &PartPose,
    rects: &dyn Fn(&str) -> Option<[u16; 4]>,
    atlas_w: u32,
    atlas_h: u32,
    tex_w: u32,
    tex_h: u32,
    origin: [f64; 3],
    yaw_deg: f32,
    hurt: bool,
) -> Mesh {
    let head_pivot = parts
        .iter()
        .find(|p| p.id == PART_HEAD)
        .map(|p| p.pivot)
        .unwrap_or([0.0; 3]);
    // Wave-5 body stage pivot: the (first) PART_BODY part's pivot, or
    // the feet origin when a mesh carries no body part.
    let body_pivot = parts
        .iter()
        .find(|p| p.id == PART_BODY)
        .map(|p| p.pivot)
        .unwrap_or([0.0; 3]);
    let body_pitch = finite_or_zero(pose.body_pitch);
    let head_pitch = finite_or_zero(pose.head_pitch) + finite_or_zero(pose.graze_pitch);
    let scale = if pose.scale.is_finite() && pose.scale > 0.0 {
        pose.scale
    } else {
        1.0
    };
    let yaw = finite_or_zero(yaw_deg).to_radians();
    let (sy, cy) = yaw.sin_cos();
    let org = [
        if origin[0].is_finite() {
            origin[0]
        } else {
            0.0
        },
        if origin[1].is_finite() {
            origin[1]
        } else {
            0.0
        },
        if origin[2].is_finite() {
            origin[2]
        } else {
            0.0
        },
    ];

    let mut mesh = Mesh::empty();
    mesh.vertices.reserve(parts.len() * 24);
    mesh.indices.reserve(parts.len() * 36);

    for part in parts {
        // Geometry box: layer==1 grows +1px/side (wool); layer 0 and
        // layer>=2 (markings/armor/collar/saddle overlays) do not grow —
        // overlay geometry equals the core box, UVs use stored size.
        let grow = if part.layer == 1 { 1.0 } else { 0.0 };
        let goff = [
            finite_or_zero(part.offset[0]) - grow,
            finite_or_zero(part.offset[1]) - grow,
            finite_or_zero(part.offset[2]) - grow,
        ];
        let gsize = [
            finite_or_zero(part.size[0]).max(0.0) + 2.0 * grow,
            finite_or_zero(part.size[1]).max(0.0) + 2.0 * grow,
            finite_or_zero(part.size[2]).max(0.0) + 2.0 * grow,
        ];
        let rects_all = face_rects(part);
        let sprite = rects(part.texture);
        let base = mesh.vertices.len() as u32;

        for (face, normal_local) in FACE_NORMALS.iter().enumerate() {
            // Face rect (+ mirror swap/flip for +/-X faces).
            let mut rect = rects_all[face];
            let mut flip_u = false;
            if part.mirror {
                if face == 2 {
                    rect = rects_all[4];
                    flip_u = true;
                } else if face == 4 {
                    rect = rects_all[2];
                    flip_u = true;
                }
            }
            let n_local = pose_dir(
                part,
                head_pitch,
                pose,
                rot_euler(*normal_local, part.rotation),
            );
            // Body stage for directions: the same Rx(body_pitch) the
            // points get in pose_point, after the part-local pose.
            let n_model = if body_pitch != 0.0 {
                rot_x(n_local, body_pitch)
            } else {
                n_local
            };
            let color = shade_for(n_model, hurt);
            // World normal: entity yaw (spec formula) applied to (x,z).
            let n_world = [
                n_model[0] * cy - n_model[2] * sy,
                n_model[1],
                n_model[0] * sy + n_model[2] * cy,
            ];
            let normal = [
                norm_i8(n_world[0]),
                norm_i8(n_world[1]),
                norm_i8(n_world[2]),
            ];

            for (ci, corner01) in FACE_CORNERS[face].iter().enumerate() {
                let local_px = [
                    goff[0] + corner01[0] * gsize[0],
                    goff[1] + corner01[1] * gsize[1],
                    goff[2] + corner01[2] * gsize[2],
                ];
                let mut p = add(
                    part.pivot,
                    rot_euler(sub(local_px, part.pivot), part.rotation),
                );
                p = pose_point(part, head_pivot, body_pivot, head_pitch, pose, p);
                let lb = [
                    p[0] * scale / 16.0,
                    p[1] * scale / 16.0,
                    p[2] * scale / 16.0,
                ];
                let wx = lb[0] * cy - lb[2] * sy;
                let wz = lb[0] * sy + lb[2] * cy;
                let pos = [
                    (org[0] + wx as f64) as f32,
                    (org[1] + lb[1] as f64) as f32,
                    (org[2] + wz as f64) as f32,
                ];
                let [u01, v01] = FACE_UV01[ci];
                let uu = if flip_u { 1.0 - u01 } else { u01 };
                let tx = rect[0] as f32 + uu * rect[2] as f32;
                let ty = rect[1] as f32 + v01 * rect[3] as f32;
                let uv = atlas_uv(sprite, atlas_w, atlas_h, tex_w, tex_h, tx, ty);
                mesh.vertices
                    .push(Vertex::new(pos, color, uv, [15, 15], normal));
            }
            let b = base + (face * 4) as u32;
            mesh.indices
                .extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        }
    }
    mesh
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

/// Pig part table (adult): dims/UVs HIGH confidence per module evidence;
/// pivots recalled (±3,±5 legs per spec §7). Total height 14px (~0.9).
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

/// Sheep part table (adult). `sheared=true` omits the wool overlay parts
/// (layer 1 on [`TEX_SHEEP_FUR`]). Ears omitted (LOW evidence, module
/// docs). Total height 20px (~1.25) at the head top.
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

/// Cow part table (adult): head (8,8,6), horns, body (12,18,10) with
/// Rx(-90deg) layout (world y 12..22, z +/-9), legs, and the LOW
/// confidence udder slab. Muzzle is texture on the head box.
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
/// (4,6,3), beak/wattle stacked at (14,0)/(14,4), wings (1,4,6)@(24,13)
/// pivoted at the top inner edge for flap roll, legs (1,2,1)@(32,0)
/// with Ry(pi) so their painted north faces point front (+z).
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

/// Quadruped pose from primitive walk/head inputs (render-side helper;
/// sim state stays in mc189-sim). Diagonal leg pairs swing together:
/// `sin(walk_phase) * 0.65` rad on FL/BR, negated on FR/BL (spec §7 gait
/// candidate; sign convention in module docs).
pub fn quadruped_pose(
    walk_phase: f64,
    head_yaw: f32,
    head_pitch: f32,
    graze_pitch: f32,
    scale: f32,
) -> PartPose {
    let s = if walk_phase.is_finite() {
        (walk_phase.sin() as f32) * 0.65
    } else {
        0.0
    };
    PartPose {
        head_yaw,
        head_pitch,
        leg_swing: [s, -s, -s, s],
        wing_roll: 0.0,
        graze_pitch,
        scale,
        body_pitch: 0.0,
        tail_wag: 0.0,
        head_scale: 1.0,
    }
}

/// Chicken pose from primitives (spec §8 candidates): wing flap
/// `sin(tick*0.6)*0.9` only while falling (0 otherwise); peck dip of
/// 0.5rad for 12 ticks in every deterministic 150-tick cycle (no rng in
/// render). Legs use swing slots 0/1 (FL/FR ids).
pub fn chicken_pose(
    walk_phase: f64,
    head_yaw: f32,
    head_pitch: f32,
    falling: bool,
    tick: u64,
    scale: f32,
) -> PartPose {
    let s = if walk_phase.is_finite() {
        (walk_phase.sin() as f32) * 0.5
    } else {
        0.0
    };
    let wing_roll = if falling {
        ((tick as f64) * 0.6).sin() as f32 * 0.9
    } else {
        0.0
    };
    let cyc = (tick % 150) as f32;
    let peck = if cyc < 12.0 {
        0.5 * (cyc / 12.0 * core::f32::consts::PI).sin()
    } else {
        0.0
    };
    PartPose {
        head_yaw,
        head_pitch: head_pitch + peck,
        leg_swing: [s, s, 0.0, 0.0],
        wing_roll,
        graze_pitch: 0.0,
        scale,
        body_pitch: 0.0,
        tail_wag: 0.0,
        head_scale: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects_any(_name: &str) -> Option<[u16; 4]> {
        Some([0, 0, 64, 64])
    }

    fn build(parts: &[PartBox], pose: &PartPose) -> Mesh {
        build_part_mesh(
            parts, pose, &rects_any, 64, 64, 64, 32, [0.0; 3], 0.0, false,
        )
    }

    fn near(a: f32, b: f32, eps: f32, what: &str) {
        assert!((a - b).abs() <= eps, "{what}: {a} vs {b} (eps {eps})");
    }

    fn pos_near(a: [f32; 3], b: [f32; 3], eps: f32, what: &str) {
        for i in 0..3 {
            near(a[i], b[i], eps, what);
        }
    }

    /// Decode a vertex UV back to sprite texel coords for the test
    /// atlas (sprite rect [0,0,64,64] in a 64x64 atlas, tex 64x32):
    /// inverts the half-texel-inset mapping used by `atlas_uv`.
    fn uv_to_texel(uv: [u16; 2]) -> [f32; 2] {
        let u = uv[0] as f32 / 65535.0 * 64.0;
        let v_pixel = (1.0 - uv[1] as f32 / 65535.0) * 64.0;
        [(u - 0.5) / 63.0 * 64.0, (v_pixel - 0.5) / 63.0 * 32.0]
    }

    fn bbox_px(mesh: &Mesh) -> ([f32; 3], [f32; 3]) {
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

    fn part(
        id: u8,
        offset: [f32; 3],
        size: [f32; 3],
        tex_offset: [u16; 2],
        pivot: [f32; 3],
        rotation: [f32; 3],
        mirror: bool,
    ) -> PartBox {
        PartBox {
            id,
            offset,
            size,
            tex_offset,
            pivot,
            rotation,
            mirror,
            layer: 0,
            texture: TEX_PIG,
        }
    }

    #[test]
    fn species_counts_textures_and_layers() {
        assert_eq!(pig_model().len(), 7);
        assert_eq!(sheep_model(true).len(), 6);
        assert_eq!(sheep_model(false).len(), 8);
        assert_eq!(cow_model().len(), 9);
        assert_eq!(chicken_model().len(), 8);
        for p in pig_model() {
            assert_eq!(p.texture, TEX_PIG);
            assert_eq!(p.layer, 0);
        }
        for p in sheep_model(true) {
            assert_eq!(p.texture, TEX_SHEEP);
        }
        let sheep_all = sheep_model(false);
        let wool: Vec<_> = sheep_all.iter().filter(|p| p.layer == 1).collect();
        assert_eq!(wool.len(), 2);
        assert!(wool.iter().all(|p| p.texture == TEX_SHEEP_FUR));
        assert!(wool.iter().any(|p| p.id == PART_WOOL_BODY));
        assert!(wool.iter().any(|p| p.id == PART_WOOL_HEAD));
        for p in cow_model() {
            assert_eq!(p.texture, TEX_COW);
        }
        for p in chicken_model() {
            assert_eq!(p.texture, TEX_CHICKEN);
        }
    }

    #[test]
    fn all_wave4_parts_fit_64x32() {
        let mut all: Vec<PartBox> = Vec::new();
        all.extend(pig_model());
        all.extend(sheep_model(false));
        all.extend(cow_model());
        all.extend(chicken_model());
        for p in &all {
            assert!(
                fits_in_texture(p, 64, 32),
                "part id {} tex {:?} size {:?} off {:?} unfold {:?} must fit 64x32",
                p.id,
                p.texture,
                p.size,
                p.tex_offset,
                unfold_rect(p)
            );
            for r in face_rects(p) {
                assert!(
                    r[0] + r[2] <= 64 && r[1] + r[3] <= 32,
                    "face rect {r:?} out of texture"
                );
            }
        }
        // Resolved dims (spot-pin the derivation table).
        let pig_body = pig_model().into_iter().find(|p| p.id == PART_BODY).unwrap();
        assert_eq!(pig_body.size, [10.0, 16.0, 8.0]);
        assert_eq!(unfold_rect(&pig_body), [28, 8, 36, 24]);
        let cow_body = cow_model().into_iter().find(|p| p.id == PART_BODY).unwrap();
        assert_eq!(cow_body.size, [12.0, 18.0, 10.0]);
        assert_eq!(unfold_rect(&cow_body), [18, 4, 44, 28]);
        let chicken_wing = chicken_model()
            .into_iter()
            .find(|p| p.id == PART_WING_LEFT)
            .unwrap();
        assert_eq!(chicken_wing.tex_offset, [24, 13]);
        assert_eq!(unfold_rect(&chicken_wing), [24, 13, 14, 10]);
    }

    #[test]
    fn vert_and_index_counts_per_box() {
        for model in [
            pig_model(),
            sheep_model(false),
            cow_model(),
            chicken_model(),
        ] {
            let m = build(&model, &PartPose::default());
            assert_eq!(m.vertices.len(), model.len() * 24);
            assert_eq!(m.indices.len(), model.len() * 36);
            assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        }
        let one = build(
            &[part(
                PART_BODY,
                [0.0; 3],
                [16.0, 16.0, 16.0],
                [0, 0],
                [0.0; 3],
                NO_ROT,
                false,
            )],
            &PartPose::default(),
        );
        assert_eq!(one.vertices.len(), 24);
        assert_eq!(one.indices.len(), 36);
    }

    #[test]
    fn zero_pose_axis_aligned_and_shading() {
        let parts = [part(
            PART_BODY,
            [0.0; 3],
            [16.0, 16.0, 16.0],
            [0, 0],
            [0.0; 3],
            NO_ROT,
            false,
        )];
        let m = build(&parts, &PartPose::default());
        let (mn, mx) = bbox_px(&m);
        pos_near(mn, [0.0, 0.0, 0.0], 1e-4, "min corner blocks->px");
        pos_near(mx, [16.0, 16.0, 16.0], 1e-4, "max corner blocks->px");
        // Face order top,bottom,west,north,east,south (4 verts each).
        let expect_shade = [255u8, 128, 153, 204, 153, 204];
        let expect_normal: [[i8; 3]; 6] = [
            [0, 127, 0],
            [0, -127, 0],
            [-127, 0, 0],
            [0, 0, -127],
            [127, 0, 0],
            [0, 0, 127],
        ];
        for f in 0..6 {
            for k in 0..4 {
                let v = &m.vertices[f * 4 + k];
                assert_eq!(
                    v.color,
                    [expect_shade[f], expect_shade[f], expect_shade[f], 255],
                    "face {f}"
                );
                assert_eq!(v.normal, expect_normal[f], "face {f}");
                assert_eq!(v.light, [15, 15]);
            }
        }
        // Outward winding: first triangle normal points outward.
        let t = |i: u32| m.vertices[i as usize].pos;
        let (a, b, c) = (t(0), t(1), t(2)); // top face
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let cr = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        assert!(cr[1] > 0.0, "top triangle outward (+y): {cr:?}");
    }

    #[test]
    fn marker_face_uv_table() {
        // size (dx,dy,dz)=(2,3,4) at tex (10,5): spec rects are
        // top(14,5,2,4) bottom(16,5,2,4) west(10,9,4,3) north(14,9,2,3)
        // east(16,9,4,3) south(20,9,2,3).
        let parts = [part(
            PART_BODY,
            [0.0; 3],
            [2.0, 3.0, 4.0],
            [10, 5],
            [0.0; 3],
            NO_ROT,
            false,
        )];
        let m = build(&parts, &PartPose::default());
        let expect: [(f32, f32, f32, f32); 6] = [
            (14.0, 5.0, 16.0, 9.0),
            (16.0, 5.0, 18.0, 9.0),
            (10.0, 9.0, 14.0, 12.0),
            (14.0, 9.0, 16.0, 12.0),
            (16.0, 9.0, 20.0, 12.0),
            (20.0, 9.0, 22.0, 12.0),
        ];
        for (f, e) in expect.iter().enumerate() {
            let (mut mn, mut mx) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
            for k in 0..4 {
                let t = uv_to_texel(m.vertices[f * 4 + k].uv);
                for i in 0..2 {
                    mn[i] = mn[i].min(t[i]);
                    mx[i] = mx[i].max(t[i]);
                }
            }
            near(mn[0], e.0, 1.0, "face u min");
            near(mn[1], e.1, 1.0, "face v min");
            near(mx[0], e.2, 1.0, "face u max");
            near(mx[1], e.3, 1.0, "face v max");
        }
    }

    #[test]
    fn eyes_on_painted_front() {
        // The +z-facing head face must sample the unfold *north* rect
        // (painted eyes/nostrils live there in every species texture).
        let cases: [(Vec<PartBox>, [f32; 4]); 4] = [
            (pig_model(), [8.0, 8.0, 16.0, 16.0]), // head (8,8,8)@(0,0): north (8,8,8,8)
            (sheep_model(true), [8.0, 8.0, 14.0, 14.0]), // head (6,6,8): north (8,8,6,6)
            (cow_model(), [6.0, 6.0, 14.0, 14.0]), // head (8,8,6): north (6,6,8,8)
            (chicken_model(), [3.0, 3.0, 7.0, 9.0]), // head (4,6,3): north (3,3,4,6)
        ];
        for (model, rect) in &cases {
            let head_idx = model.iter().position(|p| p.id == PART_HEAD).unwrap();
            let m = build(model, &PartPose::default());
            let start = head_idx * 24;
            // Find the +z-normal face of the head (normal after Ry(pi)
            // base is world/model +z) by its vertex normals.
            let mut found = false;
            for f in 0..6 {
                let v0 = &m.vertices[start + f * 4];
                if v0.normal == [0, 0, 127] {
                    found = true;
                    let (mut mn, mut mx) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
                    for k in 0..4 {
                        let t = uv_to_texel(m.vertices[start + f * 4 + k].uv);
                        for i in 0..2 {
                            mn[i] = mn[i].min(t[i]);
                            mx[i] = mx[i].max(t[i]);
                        }
                    }
                    near(mn[0], rect[0], 1.0, "front u min");
                    near(mn[1], rect[1], 1.0, "front v min");
                    near(mx[0], rect[2], 1.0, "front u max");
                    near(mx[1], rect[3], 1.0, "front v max");
                }
            }
            assert!(found, "head +z face found");
        }
    }

    #[test]
    fn pivot_rotation_leg_swing_and_head_pitch() {
        // Leg: pivot at top centre (0,16,0), box hangs to y=0.
        let leg = part(
            PART_LEG_FL,
            [-2.0, 0.0, -2.0],
            [4.0, 16.0, 4.0],
            [0, 16],
            [0.0, 16.0, 0.0],
            NO_ROT,
            false,
        );
        let head = part(
            PART_HEAD,
            [-4.0, 16.0, 0.0],
            [8.0, 8.0, 8.0],
            [0, 0],
            [0.0, 20.0, 0.0],
            NO_ROT,
            false,
        );
        let parts = [leg, head];
        let zero = build(&parts, &PartPose::default());
        let pose = PartPose {
            leg_swing: [core::f32::consts::FRAC_PI_2, 0.0, 0.0, 0.0],
            head_pitch: core::f32::consts::FRAC_PI_2,
            ..PartPose::default()
        };
        let posed = build(&parts, &pose);
        // Leg bottom-front corner local px (-2,0,2): rel pivot (-2,-16,2);
        // Rx(+90deg): (x,y,z)->(x,-z,y) => (-2,-2,-16); +pivot => (-2,14,-16)
        // px = (-0.125, 0.875, -1.0) blocks. Must appear in leg verts 0..24.
        let expect_leg = [-0.125, 0.875, -1.0];
        assert!(
            posed.vertices[..24]
                .iter()
                .any(|v| (0..3).all(|i| (v.pos[i] - expect_leg[i]).abs() < 1e-4)),
            "leg swing Rx(90) corner"
        );
        // Head front-top corner local px (-4,24,8): rel head pivot
        // (0,20,0) => (-4,4,8); Rx(90) => (-4,-8,4); +pivot => (-4,12,4)px
        // = (-0.25, 0.75, 0.25) blocks (front pitches down).
        let expect_head = [-0.25, 0.75, 0.25];
        assert!(
            posed.vertices[24..]
                .iter()
                .any(|v| (0..3).all(|i| (v.pos[i] - expect_head[i]).abs() < 1e-4)),
            "head pitch Rx(90) corner"
        );
        // Zero pose: no leg vertex moved by head pitch and vice versa —
        // head block (verts 24..) at zero pose spans y 16..24px.
        let (mn, mx) = bbox_px(&Mesh::new(zero.vertices[24..].to_vec(), vec![]));
        pos_near(mn, [-4.0, 16.0, 0.0], 1e-3, "head zero min");
        pos_near(mx, [4.0, 24.0, 8.0], 1e-3, "head zero max");
        // Graze adds to head pitch: graze-only equals pitch-only mesh.
        let graze_only = PartPose {
            graze_pitch: 0.4,
            ..PartPose::default()
        };
        let pitch_only = PartPose {
            head_pitch: 0.4,
            ..PartPose::default()
        };
        assert_eq!(build(&parts, &graze_only), build(&parts, &pitch_only));
    }

    #[test]
    fn quadruped_body_rotation_places_box() {
        // Pig body alone: world x +/-5, y 6..14, z -8..8 (px).
        let body: Vec<PartBox> = pig_model()
            .into_iter()
            .filter(|p| p.id == PART_BODY)
            .collect();
        let m = build(&body, &PartPose::default());
        let (mn, mx) = bbox_px(&m);
        pos_near(mn, [-5.0, 6.0, -8.0], 1e-3, "pig body min");
        pos_near(mx, [5.0, 14.0, 8.0], 1e-3, "pig body max");
        // Cow body alone: x +/-6, y 12..22, z +/-9.
        let body: Vec<PartBox> = cow_model()
            .into_iter()
            .filter(|p| p.id == PART_BODY)
            .collect();
        let m = build(&body, &PartPose::default());
        let (mn, mx) = bbox_px(&m);
        pos_near(mn, [-6.0, 12.0, -9.0], 1e-3, "cow body min");
        pos_near(mx, [6.0, 22.0, 9.0], 1e-3, "cow body max");
    }

    #[test]
    fn sheep_wool_overlay_larger_than_body() {
        let model = sheep_model(false);
        let core: Vec<PartBox> = model
            .iter()
            .copied()
            .filter(|p| p.id == PART_BODY)
            .collect();
        let wool: Vec<PartBox> = model
            .iter()
            .copied()
            .filter(|p| p.id == PART_WOOL_BODY)
            .collect();
        let (cmn, cmx) = bbox_px(&build(&core, &PartPose::default()));
        let (wmn, wmx) = bbox_px(&build(&wool, &PartPose::default()));
        pos_near(cmn, [-4.0, 12.0, -8.0], 1e-3, "core min");
        pos_near(cmx, [4.0, 18.0, 8.0], 1e-3, "core max");
        pos_near(wmn, [-5.0, 11.0, -9.0], 1e-3, "wool min");
        pos_near(wmx, [5.0, 19.0, 9.0], 1e-3, "wool max");
        for i in 0..3 {
            assert!(
                wmn[i] < cmn[i] && wmx[i] > cmx[i],
                "wool strictly larger on axis {i}"
            );
        }
        // Wool head likewise larger than core head in x/y.
        let core_h: Vec<PartBox> = model
            .iter()
            .copied()
            .filter(|p| p.id == PART_HEAD)
            .collect();
        let wool_h: Vec<PartBox> = model
            .iter()
            .copied()
            .filter(|p| p.id == PART_WOOL_HEAD)
            .collect();
        let (cmn, cmx) = bbox_px(&build(&core_h, &PartPose::default()));
        let (wmn, wmx) = bbox_px(&build(&wool_h, &PartPose::default()));
        assert!(wmx[0] - wmn[0] > cmx[0] - cmn[0], "wool head wider");
        assert!(wmx[1] - wmn[1] > cmx[1] - cmn[1], "wool head taller");
        // Sheared model has no overlay at all.
        assert!(sheep_model(true).iter().all(|p| p.layer == 0));
    }

    #[test]
    fn mirror_swaps_east_west_uvs_only() {
        let mk = |mirror: bool| {
            [part(
                PART_BODY,
                [0.0; 3],
                [4.0, 6.0, 8.0],
                [0, 0],
                [0.0; 3],
                NO_ROT,
                mirror,
            )]
        };
        let plain = build(&mk(false), &PartPose::default());
        let mirrored = build(&mk(true), &PartPose::default());
        // Geometry identical.
        for (a, b) in plain.vertices.iter().zip(mirrored.vertices.iter()) {
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.normal, b.normal);
        }
        // East face (verts 16..20), TL corner at (x1,y1,z1): unmirrored
        // samples east rect left edge u=dz+dx=12; mirrored samples the
        // west rect flipped: u = 0+dz=8.
        let corner = [4.0f32 / 16.0, 6.0 / 16.0, 8.0 / 16.0];
        let find_tl = |m: &Mesh| {
            m.vertices[16..20]
                .iter()
                .find(|v| (0..3).all(|i| (v.pos[i] - corner[i]).abs() < 1e-6))
                .unwrap()
                .uv
        };
        near(
            uv_to_texel(find_tl(&plain))[0],
            12.0,
            1.0,
            "east TL unmirrored",
        );
        near(
            uv_to_texel(find_tl(&mirrored))[0],
            8.0,
            1.0,
            "east TL mirrored",
        );
        // South face UVs unchanged by mirror.
        for k in 0..4 {
            assert_eq!(plain.vertices[20 + k].uv, mirrored.vertices[20 + k].uv);
        }
    }

    #[test]
    fn hurt_tint_present_and_absent() {
        let parts = pig_model();
        let ok = build(&parts, &PartPose::default());
        let hurt = build_part_mesh(
            &parts,
            &PartPose::default(),
            &rects_any,
            64,
            64,
            64,
            32,
            [0.0; 3],
            0.0,
            true,
        );
        assert_eq!(ok.vertices[0].color, [255, 255, 255, 255]); // a top face
        assert_eq!(hurt.vertices[0].color, [255, 77, 77, 255]);
        // Positions/UVs unchanged by hurt.
        for (a, b) in ok.vertices.iter().zip(hurt.vertices.iter()) {
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.uv, b.uv);
        }
    }

    #[test]
    fn entity_yaw_and_scale_and_origin() {
        let parts = [part(
            PART_BODY,
            [0.0, 0.0, 16.0],
            [16.0, 16.0, 16.0],
            [0, 0],
            [0.0; 3],
            NO_ROT,
            false,
        )];
        // yaw 90: local front-top corner (1,1,2) -> wx=-2, wz=1 (spec formula).
        let m = build_part_mesh(
            &parts,
            &PartPose::default(),
            &rects_any,
            64,
            64,
            64,
            32,
            [0.0; 3],
            90.0,
            false,
        );
        assert!(
            m.vertices.iter().any(|v| {
                (v.pos[0] + 2.0).abs() < 1e-4
                    && (v.pos[1] - 1.0).abs() < 1e-4
                    && (v.pos[2] - 1.0).abs() < 1e-4
            }),
            "yaw90 front corner to -x"
        );
        // Yaw 0 + origin offset + scale 0.5.
        let pose = PartPose {
            scale: 0.5,
            ..PartPose::default()
        };
        let m = build_part_mesh(
            &parts,
            &pose,
            &rects_any,
            64,
            64,
            64,
            32,
            [10.0, 20.0, 30.0],
            0.0,
            false,
        );
        let (mn, mx) = bbox_px(&m);
        // bbox_px reads vertex pos (world incl origin) * 16: origin
        // [10,20,30]*16 = [160,320,480] plus scaled local px [0,0,8].
        pos_near(mn, [160.0, 320.0, 488.0], 1e-3, "scaled+origin min");
        pos_near(mx, [168.0, 328.0, 496.0], 1e-3, "scaled+origin max");
    }

    #[test]
    fn missing_rect_and_zero_dims_are_safe() {
        let parts = pig_model();
        let none_rects = |_: &str| None;
        let m = build_part_mesh(
            &parts,
            &PartPose::default(),
            &none_rects,
            64,
            64,
            64,
            32,
            [0.0; 3],
            0.0,
            false,
        );
        assert!(m.vertices.iter().all(|v| v.uv == [0, 0]));
        assert_eq!(m.vertices.len(), parts.len() * 24);
        let m0 = build_part_mesh(
            &parts,
            &PartPose::default(),
            &rects_any,
            0,
            0,
            0,
            0,
            [0.0; 3],
            0.0,
            false,
        );
        assert!(m0.vertices.iter().all(|v| v.uv == [0, 0]));
        // Non-finite pose/yaw/origin inputs sanitize instead of NaN verts.
        let pose = PartPose {
            scale: f32::NAN,
            head_yaw: f32::INFINITY,
            ..PartPose::default()
        };
        let m2 = build_part_mesh(
            &parts,
            &pose,
            &rects_any,
            64,
            64,
            64,
            32,
            [f64::NAN; 3],
            f32::NAN,
            false,
        );
        assert!(m2
            .vertices
            .iter()
            .all(|v| v.pos.iter().all(|c| c.is_finite())));
    }

    #[test]
    fn pose_helpers_diagonal_gait_and_chicken_flap() {
        let q = quadruped_pose(core::f64::consts::FRAC_PI_2, 0.1, 0.2, 0.85, 1.0);
        near(q.leg_swing[0], 0.65, 1e-5, "FL swing");
        near(q.leg_swing[3], 0.65, 1e-5, "BR swing==FL");
        near(q.leg_swing[1], -0.65, 1e-5, "FR swing==-FL");
        near(q.leg_swing[2], -0.65, 1e-5, "BL swing==-FL");
        near(q.graze_pitch, 0.85, 1e-6, "graze passthrough");
        // Chicken: no flap while walking on the ground, flap when falling.
        let walk = chicken_pose(0.0, 0.0, 0.0, false, 1000, 1.0);
        assert_eq!(walk.wing_roll, 0.0);
        let fall = chicken_pose(0.0, 0.0, 0.0, true, 13, 1.0); // sin(13*0.6) ~ 1
        assert!(
            fall.wing_roll.abs() > 0.1,
            "flap while falling: {}",
            fall.wing_roll
        );
        // Peck: some tick in the cycle dips, ground ticks do not.
        let pecked = chicken_pose(0.0, 0.0, 0.0, false, 150 * 3 + 6, 1.0);
        assert!(pecked.head_pitch > 0.4, "peck dip: {}", pecked.head_pitch);
        let quiet = chicken_pose(0.0, 0.0, 0.0, false, 150 * 3 + 60, 1.0);
        assert_eq!(quiet.head_pitch, 0.0);
    }

    #[test]
    fn wing_roll_moves_only_wings() {
        let parts = chicken_model();
        let rest = build(&parts, &PartPose::default());
        let pose = PartPose {
            wing_roll: 0.9,
            ..PartPose::default()
        };
        let flapped = build(&parts, &pose);
        let wing_range = |model: &[PartBox]| {
            let (body_idx, _) = model
                .iter()
                .enumerate()
                .find(|(_, p)| p.id == PART_WING_LEFT)
                .unwrap();
            (body_idx * 24, body_idx * 24 + 24)
        };
        let (a, b) = wing_range(&parts);
        assert!(
            rest.vertices[a..b]
                .iter()
                .zip(flapped.vertices[a..b].iter())
                .any(|(x, y)| x.pos != y.pos),
            "wing verts move under wing_roll"
        );
        // Body verts (first part) unchanged.
        for k in 0..24 {
            assert_eq!(rest.vertices[k].pos, flapped.vertices[k].pos);
        }
    }

    #[test]
    fn wave5_part_ids_and_head_group_are_frozen() {
        assert_eq!(PART_TAIL, 16);
        assert_eq!(PART_EAR_LEFT, 17);
        assert_eq!(PART_EAR_RIGHT, 18);
        assert_eq!(PART_MANE, 19);
        assert_eq!(PART_TENTACLE_0, 20);
        assert_eq!(PART_TENTACLE_7, 27);
        assert_eq!(PART_COLLAR, 28);
        for i in 0..8u8 {
            assert_eq!(PART_TENTACLE_0 + i, 20 + i);
        }
        // Ears and mane join the head group (spec §5); tail, collar
        // and tentacles do not.
        for id in [PART_HEAD, PART_EAR_LEFT, PART_EAR_RIGHT, PART_MANE] {
            assert!(is_head_group(id), "id {id} in head group");
        }
        for id in [PART_TAIL, PART_COLLAR, PART_TENTACLE_0, PART_BODY] {
            assert!(!is_head_group(id), "id {id} not in head group");
        }
    }

    #[test]
    fn wave5_pose_fields_default_zero_in_pose_and_helpers() {
        let d = PartPose::default();
        assert_eq!(d.body_pitch, 0.0);
        assert_eq!(d.tail_wag, 0.0);
        assert_eq!(d.scale, 1.0);
        let q = quadruped_pose(1.0, 0.1, 0.2, 0.3, 1.0);
        assert_eq!(q.body_pitch, 0.0);
        assert_eq!(q.tail_wag, 0.0);
        let c = chicken_pose(1.0, 0.1, 0.2, true, 7, 1.0);
        assert_eq!(c.body_pitch, 0.0);
        assert_eq!(c.tail_wag, 0.0);
    }

    #[test]
    fn body_pitch_pi_flips_all_parts_about_body_pivot() {
        // Body pivot (0,10,0)px. Body box y10..14 z0..4 (rel dy/dz
        // 0..4); leg box y10..14 z2..6. Rx(pi) negates dy and dz.
        let body = part(
            PART_BODY,
            [-2.0, 10.0, 0.0],
            [4.0, 4.0, 4.0],
            [0, 0],
            [0.0, 10.0, 0.0],
            NO_ROT,
            false,
        );
        let leg = part(
            PART_LEG_FL,
            [6.0, 10.0, 2.0],
            [4.0, 4.0, 4.0],
            [0, 16],
            [8.0, 12.0, 4.0],
            NO_ROT,
            false,
        );
        let parts = [body, leg];
        let rest = build(&parts, &PartPose::default());
        let (mn, mx) = bbox_px(&Mesh::new(rest.vertices[..24].to_vec(), vec![]));
        pos_near(mn, [-2.0, 10.0, 0.0], 1e-3, "body rest min");
        pos_near(mx, [2.0, 14.0, 4.0], 1e-3, "body rest max");
        assert_eq!(rest.vertices[0].normal, [0, 127, 0]); // top face
        let pose = PartPose {
            body_pitch: core::f32::consts::PI,
            ..PartPose::default()
        };
        let flipped = build(&parts, &pose);
        // Body: y 10..14 -> 6..10, z 0..4 -> -4..0 about (0,10,0).
        let (mn, mx) = bbox_px(&Mesh::new(flipped.vertices[..24].to_vec(), vec![]));
        pos_near(mn, [-2.0, 6.0, -4.0], 1e-3, "body flipped min");
        pos_near(mx, [2.0, 10.0, 0.0], 1e-3, "body flipped max");
        // Top-face normal flips to -Y under the same Rx(pi).
        assert_eq!(flipped.vertices[0].normal, [0, -127, 0]);
        // ALL parts take the body stage: the leg flips too
        // (y 10..14 -> 6..10, z 2..6 -> -6..-2; x untouched).
        let (mn, mx) = bbox_px(&Mesh::new(flipped.vertices[24..].to_vec(), vec![]));
        pos_near(mn, [6.0, 6.0, -6.0], 1e-3, "leg flipped min");
        pos_near(mx, [10.0, 10.0, -2.0], 1e-3, "leg flipped max");
    }

    #[test]
    fn tail_wag_rotates_only_tail_parts_about_own_pivot() {
        // Tail pivot (0,10,-6); box x-2..2 y8..12 z-14..-6, i.e. rel
        // pivot x[-2,2] y[-2,2] z[-8,0]. Ry(pi/2): (x,z)->(z,-x).
        let body = part(
            PART_BODY,
            [-4.0, 8.0, -4.0],
            [8.0, 6.0, 8.0],
            [28, 8],
            [0.0, 10.0, 0.0],
            NO_ROT,
            false,
        );
        let tail = part(
            PART_TAIL,
            [-2.0, 8.0, -14.0],
            [4.0, 4.0, 8.0],
            [0, 16],
            [0.0, 10.0, -6.0],
            NO_ROT,
            false,
        );
        let parts = [body, tail];
        let rest = build(&parts, &PartPose::default());
        let (mn, mx) = bbox_px(&Mesh::new(rest.vertices[24..].to_vec(), vec![]));
        pos_near(mn, [-2.0, 8.0, -14.0], 1e-3, "tail rest min");
        pos_near(mx, [2.0, 12.0, -6.0], 1e-3, "tail rest max");
        let pose = PartPose {
            tail_wag: core::f32::consts::FRAC_PI_2,
            ..PartPose::default()
        };
        let wagged = build(&parts, &pose);
        // Wagged about own pivot: x[-8,0] y[8,12] z[-8,-4].
        let (mn, mx) = bbox_px(&Mesh::new(wagged.vertices[24..].to_vec(), vec![]));
        pos_near(mn, [-8.0, 8.0, -8.0], 1e-3, "tail wagged min");
        pos_near(mx, [0.0, 12.0, -4.0], 1e-3, "tail wagged max");
        // Only tail ids rotate: the body slice is bit-identical.
        for k in 0..24 {
            assert_eq!(rest.vertices[k].pos, wagged.vertices[k].pos);
        }
    }

    #[test]
    fn body_pitch_applies_after_tail_wag() {
        // Same fixture as the tail test. Local Ry(pi/2) gives tail
        // x[-8,0] y[8,12] z[-8,-4]; then Rx(pi) about the body pivot
        // (0,10,0) gives z[4,8] (y range is symmetric about 10). The
        // reversed order would land at x[12,20] z[-8,-4] instead.
        let body = part(
            PART_BODY,
            [-4.0, 8.0, -4.0],
            [8.0, 6.0, 8.0],
            [28, 8],
            [0.0, 10.0, 0.0],
            NO_ROT,
            false,
        );
        let tail = part(
            PART_TAIL,
            [-2.0, 8.0, -14.0],
            [4.0, 4.0, 8.0],
            [0, 16],
            [0.0, 10.0, -6.0],
            NO_ROT,
            false,
        );
        let pose = PartPose {
            body_pitch: core::f32::consts::PI,
            tail_wag: core::f32::consts::FRAC_PI_2,
            ..PartPose::default()
        };
        let posed = build(&[body, tail], &pose);
        let (mn, mx) = bbox_px(&Mesh::new(posed.vertices[24..].to_vec(), vec![]));
        pos_near(mn, [-8.0, 8.0, 4.0], 1e-3, "tail composed min");
        pos_near(mx, [0.0, 12.0, 8.0], 1e-3, "tail composed max");
    }

    #[test]
    fn tentacle_slots_share_leg_swing_in_staggered_pairs() {
        for i in 0..8u8 {
            assert_eq!(leg_index(PART_TENTACLE_0 + i), Some((i % 4) as usize));
        }
        assert_eq!(leg_index(PART_TAIL), None);
        assert_eq!(leg_index(PART_COLLAR), None);
        // Identical tentacle boxes at distinct ids: swing slot 0 (Rx
        // pi/2) must move tentacles 0 and 4 identically and leave
        // slots 1..3 (tentacles 1,2,3,5,6,7) untouched.
        let parts: Vec<PartBox> = (0..8u8)
            .map(|i| {
                part(
                    PART_TENTACLE_0 + i,
                    [-2.0, 0.0, -2.0],
                    [4.0, 16.0, 4.0],
                    [0, 16],
                    [0.0, 16.0, 0.0],
                    NO_ROT,
                    false,
                )
            })
            .collect();
        let rest = build(&parts, &PartPose::default());
        let pose = PartPose {
            leg_swing: [core::f32::consts::FRAC_PI_2, 0.0, 0.0, 0.0],
            ..PartPose::default()
        };
        let posed = build(&parts, &pose);
        fn slice(m: &Mesh, i: usize) -> &[Vertex] {
            &m.vertices[i * 24..i * 24 + 24]
        }
        assert!(
            slice(&posed, 0)
                .iter()
                .zip(slice(&rest, 0).iter())
                .any(|(a, b)| a.pos != b.pos),
            "tentacle 0 moves under slot-0 swing"
        );
        for (a, b) in slice(&posed, 0).iter().zip(slice(&posed, 4).iter()) {
            assert_eq!(a.pos, b.pos, "tentacles 0 and 4 share slot 0");
        }
        for i in [1usize, 2, 3, 5, 6, 7] {
            for (a, b) in slice(&posed, i).iter().zip(slice(&rest, i).iter()) {
                assert_eq!(a.pos, b.pos, "tentacle {i} in an unswung slot");
            }
        }
    }

    #[test]
    fn layer2_overlay_geometry_equals_layer0_and_layer1_grows() {
        // Core box reused as an overlay (markings/armor/collar/saddle
        // pattern): only `layer` (and in real use `texture`) differ.
        let core = part(
            PART_HEAD,
            [2.0, 3.0, 4.0],
            [4.0, 6.0, 8.0],
            [0, 0],
            [4.0, 6.0, 8.0],
            NO_ROT,
            false,
        );
        let mut overlay = core;
        overlay.layer = 2;
        let mut overlay3 = core;
        overlay3.layer = 3;
        let mut grown = core;
        grown.layer = 1;
        let m0 = build(&[core], &PartPose::default());
        // Full mesh equality: positions, normals, colours, UVs, indices.
        assert_eq!(build(&[overlay], &PartPose::default()), m0);
        assert_eq!(build(&[overlay3], &PartPose::default()), m0);
        // Overlay geometry is unchanged under a different texture name.
        let mut marking = core;
        marking.layer = 2;
        marking.texture = "entity/horse/horse_markings_white";
        let mm = build(&[marking], &PartPose::default());
        for (a, b) in mm.vertices.iter().zip(m0.vertices.iter()) {
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.normal, b.normal);
        }
        // A layer>=2 duplicate of a head-group box tracks the core
        // part's pose exactly (same id, same box).
        let pitched = PartPose {
            head_pitch: 0.7,
            ..PartPose::default()
        };
        assert_eq!(build(&[overlay], &pitched), build(&[core], &pitched));
        // Layer 1, by contrast, grows 1px on every side over layer 0.
        let m1 = build(&[grown], &PartPose::default());
        let (mn0, mx0) = bbox_px(&m0);
        let (mn1, mx1) = bbox_px(&m1);
        pos_near(mn0, [2.0, 3.0, 4.0], 1e-3, "core min");
        pos_near(mx0, [6.0, 9.0, 12.0], 1e-3, "core max");
        pos_near(mn1, [1.0, 2.0, 3.0], 1e-3, "grown min");
        pos_near(mx1, [7.0, 10.0, 13.0], 1e-3, "grown max");
        for i in 0..3 {
            assert!(
                mn1[i] < mn0[i] && mx1[i] > mx0[i],
                "layer1 strictly larger on axis {i}"
            );
        }
    }

    #[test]
    fn fits_in_texture_at_wave5_sizes() {
        // Horse-scale part fits 128x128 exactly at the u edge
        // (64+64) but not 64x64 (unfold 64x48 at offset (64,64)).
        let horse = part(
            PART_BODY,
            [0.0; 3],
            [16.0, 32.0, 16.0],
            [64, 64],
            [0.0; 3],
            NO_ROT,
            false,
        );
        assert_eq!(unfold_rect(&horse), [64, 64, 64, 48]);
        assert!(fits_in_texture(&horse, 128, 128));
        assert!(!fits_in_texture(&horse, 64, 64));
        // Bat-scale part fits 64x64 but its unfold height exceeds 32.
        let bat = part(
            PART_BODY,
            [0.0; 3],
            [8.0, 16.0, 8.0],
            [20, 10],
            [0.0; 3],
            NO_ROT,
            false,
        );
        assert!(fits_in_texture(&bat, 64, 64));
        assert!(!fits_in_texture(&bat, 64, 32));
        // One texel past the 128 edge stays out.
        let over = part(
            PART_BODY,
            [0.0; 3],
            [16.0, 32.0, 16.0],
            [65, 64],
            [0.0; 3],
            NO_ROT,
            false,
        );
        assert!(!fits_in_texture(&over, 128, 128));
    }

    #[test]
    fn ears_and_mane_follow_head_pitch() {
        let head = part(
            PART_HEAD,
            [-4.0, 20.0, 0.0],
            [8.0, 8.0, 8.0],
            [0, 0],
            [0.0, 20.0, 4.0],
            NO_ROT,
            false,
        );
        let ear = part(
            PART_EAR_LEFT,
            [2.0, 28.0, 2.0],
            [2.0, 6.0, 4.0],
            [0, 0],
            [3.0, 28.0, 4.0],
            NO_ROT,
            false,
        );
        let mane = part(
            PART_MANE,
            [-1.0, 24.0, -6.0],
            [2.0, 6.0, 12.0],
            [0, 0],
            [0.0, 27.0, 0.0],
            NO_ROT,
            false,
        );
        let body = part(
            PART_BODY,
            [-4.0, 8.0, -4.0],
            [8.0, 8.0, 8.0],
            [28, 8],
            [0.0, 12.0, 0.0],
            NO_ROT,
            false,
        );
        let parts = [head, ear, mane, body];
        let rest = build(&parts, &PartPose::default());
        let pose = PartPose {
            head_pitch: core::f32::consts::FRAC_PI_2,
            ..PartPose::default()
        };
        let pitched = build(&parts, &pose);
        // Ear (slice 1) and mane (slice 2) ride the head pivot.
        for i in [1usize, 2] {
            assert!(
                pitched.vertices[i * 24..i * 24 + 24]
                    .iter()
                    .zip(rest.vertices[i * 24..i * 24 + 24].iter())
                    .any(|(a, b)| a.pos != b.pos),
                "part slice {i} follows head pitch"
            );
        }
        // Body slice (3) is not in the head group: unchanged.
        for k in 0..24 {
            assert_eq!(rest.vertices[72 + k].pos, pitched.vertices[72 + k].pos);
        }
    }

    #[test]
    fn wave6_mushroom_ids_texture_and_head_group_are_frozen() {
        assert_eq!(PART_COLLAR, 28);
        assert_eq!(PART_MUSHROOM_1, 29);
        assert_eq!(PART_MUSHROOM_2, 30);
        assert_eq!(PART_MUSHROOM_3, 31);
        assert_eq!(TEX_MOOSHROOM, "entity/cow/mooshroom");
        // Body-attached, not head group (spec §3.4): mushroom ids must
        // not route through the head pivot under yaw/pitch/scale, and
        // carry no leg-swing slot.
        for id in [PART_MUSHROOM_1, PART_MUSHROOM_2, PART_MUSHROOM_3] {
            assert!(!is_head_group(id), "id {id} not in head group");
            assert_eq!(leg_index(id), None, "id {id} has no leg swing slot");
        }
        assert!(is_head_group(PART_HEAD), "head itself stays in head group");
        // Representative cap boxes sampling the red body-top rect
        // (28,4) on the 64x32 mooshroom texture fit (spec §5
        // fits_in_texture check; the mooshroom part table is I5's).
        for (id, tex_offset) in [
            (PART_MUSHROOM_1, [28u16, 4]),
            (PART_MUSHROOM_2, [36, 4]),
            (PART_MUSHROOM_3, [44, 4]),
        ] {
            let cap = PartBox {
                id,
                offset: [0.0, 22.0, 0.0],
                size: [4.0, 2.0, 4.0],
                tex_offset,
                pivot: [0.0, 22.0, 0.0],
                rotation: NO_ROT,
                mirror: false,
                layer: 0,
                texture: TEX_MOOSHROOM,
            };
            assert_eq!(cap.texture, TEX_MOOSHROOM);
            assert_eq!(unfold_rect(&cap), [tex_offset[0], 4, 16, 6]);
            assert!(
                fits_in_texture(&cap, 64, 32),
                "cap id {id} unfold {:?} must fit 64x32",
                unfold_rect(&cap)
            );
        }
    }

    #[test]
    fn wave6_head_scale_defaults_to_one_in_pose_and_helpers() {
        assert_eq!(PartPose::default().head_scale, 1.0);
        assert_eq!(quadruped_pose(1.0, 0.1, 0.2, 0.3, 0.5).head_scale, 1.0);
        assert_eq!(chicken_pose(1.0, 0.1, 0.2, true, 7, 0.5).head_scale, 1.0);
    }

    #[test]
    fn head_scale_one_is_bit_identical_to_wave5_meshes() {
        // Explicit 1.0 (the Default) must not change a single f32: the
        // builder skips the scale stage exactly like body_pitch == 0,
        // so every Wave-4/5 zero-pose (and posed) mesh is unchanged.
        let posed = PartPose {
            head_yaw: 0.3,
            head_pitch: 0.4,
            graze_pitch: 0.1,
            leg_swing: [0.2, -0.2, 0.1, -0.1],
            wing_roll: 0.3,
            body_pitch: 0.15,
            tail_wag: 0.2,
            ..PartPose::default()
        };
        let explicit = PartPose {
            head_scale: 1.0,
            ..posed
        };
        for model in [
            pig_model(),
            sheep_model(false),
            cow_model(),
            chicken_model(),
        ] {
            assert_eq!(build(&model, &posed), build(&model, &explicit));
            assert_eq!(
                build(&model, &PartPose::default()),
                build(
                    &model,
                    &PartPose {
                        head_scale: 1.0,
                        ..PartPose::default()
                    }
                )
            );
        }
    }

    #[test]
    fn head_scale_guards_fall_back_to_one() {
        let parts = cow_model();
        let base_pose = PartPose {
            head_yaw: 0.3,
            head_pitch: 0.4,
            ..PartPose::default()
        };
        let base = build(&parts, &base_pose);
        for bad in [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            0.0,
            -0.0,
            -0.5,
            -1.0,
        ] {
            let pose = PartPose {
                head_scale: bad,
                ..base_pose
            };
            assert_eq!(
                build(&parts, &pose),
                base,
                "head_scale {bad} must read as 1.0"
            );
        }
    }

    #[test]
    fn head_scale_shrinks_and_grows_only_head_group_about_head_pivot() {
        // Head pivot (0,20,0)px; head box x[-4,4] y[16,24] z[0,8].
        let head = part(
            PART_HEAD,
            [-4.0, 16.0, 0.0],
            [8.0, 8.0, 8.0],
            [0, 0],
            [0.0, 20.0, 0.0],
            NO_ROT,
            false,
        );
        let body = part(
            PART_BODY,
            [-4.0, 8.0, -4.0],
            [8.0, 8.0, 8.0],
            [28, 8],
            [0.0, 12.0, 0.0],
            NO_ROT,
            false,
        );
        let cap = part(
            PART_MUSHROOM_1,
            [-2.0, 22.0, -2.0],
            [4.0, 2.0, 4.0],
            [28, 4],
            [0.0, 22.0, 0.0],
            NO_ROT,
            false,
        );
        let parts = [head, body, cap];
        fn slice(m: &Mesh, i: usize) -> Vec<Vertex> {
            m.vertices[i * 24..i * 24 + 24].to_vec()
        }
        let rest = build(&parts, &PartPose::default());
        let (mn, mx) = bbox_px(&Mesh::new(slice(&rest, 0), vec![]));
        pos_near(mn, [-4.0, 16.0, 0.0], 1e-3, "head rest min");
        pos_near(mx, [4.0, 24.0, 8.0], 1e-3, "head rest max");
        // 0.5 shrinks head-group verts about the head pivot:
        // x[-2,2] y[18,22] z[0,4].
        let shrunk_pose = PartPose {
            head_scale: 0.5,
            ..PartPose::default()
        };
        let shrunk = build(&parts, &shrunk_pose);
        let (mn, mx) = bbox_px(&Mesh::new(slice(&shrunk, 0), vec![]));
        pos_near(mn, [-2.0, 18.0, 0.0], 1e-3, "head 0.5 min");
        pos_near(mx, [2.0, 22.0, 4.0], 1e-3, "head 0.5 max");
        // Corner px (-4,24,8) -> rel (-4,4,8) -> *0.5 -> (-2,22,4)px.
        assert!(
            shrunk.vertices[..24].iter().any(|v| {
                (v.pos[0] + 0.125).abs() < 1e-4
                    && (v.pos[1] - 1.375).abs() < 1e-4
                    && (v.pos[2] - 0.25).abs() < 1e-4
            }),
            "head_scale 0.5 corner vertex"
        );
        // 1.35 grows only the head group about the same pivot:
        // x[-5.4,5.4] y[14.6,25.4] z[0,10.8].
        let grown_pose = PartPose {
            head_scale: 1.35,
            ..PartPose::default()
        };
        let grown = build(&parts, &grown_pose);
        let (mn, mx) = bbox_px(&Mesh::new(slice(&grown, 0), vec![]));
        pos_near(mn, [-5.4, 14.6, 0.0], 1e-3, "head 1.35 min");
        pos_near(mx, [5.4, 25.4, 10.8], 1e-3, "head 1.35 max");
        // Body (slice 1) and mushroom cap (slice 2) are bit-identical
        // under both scales; head normals are unchanged (uniform
        // scale rotates no direction).
        for scaled in [&shrunk, &grown] {
            for i in [1usize, 2] {
                for (a, b) in slice(scaled, i).iter().zip(slice(&rest, i).iter()) {
                    assert_eq!(a.pos, b.pos, "slice {i} untouched by head_scale");
                    assert_eq!(a.normal, b.normal, "slice {i} normal untouched");
                }
            }
            for (a, b) in slice(scaled, 0).iter().zip(slice(&rest, 0).iter()) {
                assert_eq!(a.normal, b.normal, "head normal unchanged by scale");
            }
            assert!(
                slice(scaled, 0)
                    .iter()
                    .zip(slice(&rest, 0).iter())
                    .any(|(a, b)| a.pos != b.pos),
                "head verts move under head_scale"
            );
        }
        // Scale applies before head pitch (about the same pivot):
        // corner rel scaled (-2,2,4), Rx(90deg) -> (-2,-4,2), +pivot
        // (0,20,0) => (-2,16,2)px = (-0.125, 1.0, 0.125) blocks.
        let pitched_pose = PartPose {
            head_pitch: core::f32::consts::FRAC_PI_2,
            head_scale: 0.5,
            ..PartPose::default()
        };
        let pitched = build(&parts, &pitched_pose);
        assert!(
            pitched.vertices[..24].iter().any(|v| {
                (v.pos[0] + 0.125).abs() < 1e-4
                    && (v.pos[1] - 1.0).abs() < 1e-4
                    && (v.pos[2] - 0.125).abs() < 1e-4
            }),
            "head_scale 0.5 composed with head pitch corner"
        );
    }

    #[test]
    fn mushroom_part_rotation_about_own_pivot() {
        // Mushroom cap pivot (0,22,0)px, box x[-2,2] y[20,24] z[0,4]
        // (rel own pivot y[-2,2], z[0,4]). Its base Rx(+90deg) must
        // rotate about its OWN pivot: (y,z)->(-z,y) sends the box to
        // x[-2,2] y[18,22] z[-2,2] — a rotation about the head or body
        // pivot would land it somewhere else entirely.
        let body = part(
            PART_BODY,
            [-4.0, 8.0, -4.0],
            [8.0, 8.0, 8.0],
            [28, 8],
            [0.0, 12.0, 0.0],
            NO_ROT,
            false,
        );
        let cap = part(
            PART_MUSHROOM_1,
            [-2.0, 20.0, 0.0],
            [4.0, 4.0, 4.0],
            [28, 4],
            [0.0, 22.0, 0.0],
            [core::f32::consts::FRAC_PI_2, 0.0, 0.0],
            false,
        );
        let parts = [body, cap];
        let rest = build(&parts, &PartPose::default());
        let (mn, mx) = bbox_px(&Mesh::new(rest.vertices[24..].to_vec(), vec![]));
        pos_near(mn, [-2.0, 18.0, -2.0], 1e-3, "cap own-pivot rotated min");
        pos_near(mx, [2.0, 22.0, 2.0], 1e-3, "cap own-pivot rotated max");
        // Corner px (2,24,4): rel own pivot (2,2,4) -> Rx90 (2,-4,2)
        // -> (2,18,2)px = (0.125, 1.125, 0.125) blocks; top-face
        // normal +Y rotates to +Z under the same base rotation.
        assert!(
            rest.vertices[24..].iter().any(|v| {
                (v.pos[0] - 0.125).abs() < 1e-4
                    && (v.pos[1] - 1.125).abs() < 1e-4
                    && (v.pos[2] - 0.125).abs() < 1e-4
            }),
            "cap corner rotated about own pivot"
        );
        assert_eq!(rest.vertices[24].normal, [0, 0, 127]);
        // Not head group: head yaw/pitch/scale leave the cap slice
        // (and the body slice) bit-identical.
        let head_pose = PartPose {
            head_yaw: 0.5,
            head_pitch: 0.7,
            head_scale: 2.0,
            ..PartPose::default()
        };
        let head_moved = build(&parts, &head_pose);
        for k in 0..48 {
            assert_eq!(
                rest.vertices[k].pos, head_moved.vertices[k].pos,
                "cap/body vert {k} untouched by head pose"
            );
            assert_eq!(rest.vertices[k].normal, head_moved.vertices[k].normal);
        }
        // Body-attached: the all-parts body_pitch stage still applies
        // (Rx(pi) about the body pivot (0,12,0): cap y[18,22] ->
        // y[2,6]); corner (2,18,2)px -> (2,6,-2)px.
        let body_pose = PartPose {
            body_pitch: core::f32::consts::PI,
            ..PartPose::default()
        };
        let flipped = build(&parts, &body_pose);
        let (mn, mx) = bbox_px(&Mesh::new(flipped.vertices[24..].to_vec(), vec![]));
        pos_near(mn, [-2.0, 2.0, -2.0], 1e-3, "cap body-pitch min");
        pos_near(mx, [2.0, 6.0, 2.0], 1e-3, "cap body-pitch max");
        assert!(
            flipped.vertices[24..].iter().any(|v| {
                (v.pos[0] - 0.125).abs() < 1e-4
                    && (v.pos[1] - 0.375).abs() < 1e-4
                    && (v.pos[2] + 0.125).abs() < 1e-4
            }),
            "cap corner under body_pitch stage"
        );
    }
}
