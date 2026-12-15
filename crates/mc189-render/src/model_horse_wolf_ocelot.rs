//! Wave-5 I6 — horse family + wolf + ocelot/cat model tables and pose
//! helpers (spec `docs/waves/wave-05-spec.md` §9).
//!
//! Reuses the frozen builder ([`crate::model::build_part_mesh`],
//! [`PartBox`]/[`PartPose`], face table, painted-front `Ry(pi)` rule,
//! `layer==1` growth / `layer>=2` no-growth overlay semantics, and the
//! Wave-5 `body_pitch`/`tail_wag`/`PART_TAIL`/`PART_EAR_*`/`PART_MANE`/
//! `PART_COLLAR` additions from I2) — nothing here forks the builder.
//! Horse textures are 128x128, wolf/ocelot 64x32; the builder takes
//! per-call `tex_w`/`tex_h`, so horse meshes pass 128x128 (I7 owns the
//! call-site mapping, spec §4).
//!
//! # Derivation evidence (own python/PIL decode, 2026-12-15)
//!
//! Method: alpha occupancy per row + per-face-rect occupancy for every
//! candidate unfold + colour markers (eyes, nostrils, mane darkness,
//! collar/tame alpha diffs, tail ring stripes), over the runtime PNGs
//! in `local-assets/vanilla-1.8.9/assets/minecraft/textures/entity/`.
//! Face rects use the spec §4 unfold (size `(dx,dy,dz)`, origin
//! `(u,v)`); "occ" = opaque share of the face rect. Horse is the wave's
//! biggest derivation unknown (spec R-1): its 128x128 texture packs
//! neighbouring parts into touching solid blocks, so several horse
//! rows are MED/LOW by the W4 precedent (labelled, never dressed as
//! confirmed) and Wave-6 screenshot-compare is the pixel arbiter.
//!
//! Cross-cutting measurements (all HIGH):
//! - Six of 7 horse coats are alpha-identical (4620 opaque px; black
//!   vs brown alpha diff = 0); chestnut differs — **4627 px, +7 px at
//!   row 68 cols {2,3,4,51–54}** (alpha 1–2; W6 I6 PIL re-decode
//!   2026-12-15, spec §1.7) — still one geometry, coat = texture swap.
//!   Donkey/mule differ from brown by 276 alpha px, zombie horse by
//!   228, skeleton horse by 1968 (bone gaps — same boxes, transparent
//!   faces) — same geometry, own texture file, is the right model.
//! - Markings (514/580/399/1296 px) and armor (1639/1615/1605 px)
//!   alpha is a strict subset of the coat alpha (0 px outside) —
//!   overlays duplicate core boxes at the same tex offsets.
//! - **No saddle texture exists on disk** (`horse/` holds 15 files
//!   + 3 armor files = 18 recursive, none saddle): saddle is
//!     state-only (spec §9.1/§9.3). The `saddled` parameter below is
//!     accepted and deliberately adds no parts; a test pins
//!     saddled == unsaddled geometry.
//! - Wolf angry vs wild: alpha identical (941 px), colour-only diff
//!   (837 px) — texture swap by state, one geometry.
//! - Wolf tame vs wild: alpha diff is exactly 26 px at cols28-35
//!   rows0-6 (full rows 0/6, edge columns rows1-5) — pixel-identical
//!   in shape/position to `wolf_collar.png`'s entire opaque set, and
//!   colour diff is only the eye sclera at (5,5),(8,5). The collar
//!   band therefore lives on the mane box faces at tex (28,0).
//! - Cat skins (ocelot/black/red/siamese, 776 px each) share one
//!   alpha shape (spec §1.3 measurement) — one geometry, morph =
//!   texture swap.
//!
//! | Part | Size (dx,dy,dz) | Tex off | Conf | Pixel evidence (measured) |
//! |---|---|---|---|---|
//! | Horse head (cranium) | 10,5,7 | (0,0) horse_* | MED | top/west/north/east faces 100%, bottom 0% (neck attachment), south 54% (back against neck box). Top face cols7-16 rows0-6, side strip cols0-23 rows7-11. |
//! | Horse neck (2nd head-group box) | 8,8,8 | (0,12) horse_* | LOW-MED | top/west/north/east 100% (top face cols8-15 rows12-19), bottom 0%, south 55%. Modelled as a second `PART_HEAD` box so graze pitch carries it. |
//! | Horse muzzle (snout) | 8,14,6 | (24,18) horse_* | LOW-MED | top face 100% (cols30-37 rows18-23, pink nostril cluster A (34..37,18..21) inside it), north face 96% (pink cluster B (29..32,27..30) inside), bottom 0%. Pink on the top face is the anomaly — muzzle-front assignment is W6-arbiter territory. |
//! | Horse mane | 4,12,4 | (58,4) horse_* | MED-HIGH | all faces 100% except south 0% (against neck). Near-black mane colour ~(15,8,6) over cols58-69 rows4-19. Dark px cols62-65 rows0-3 above the unfold left unmodelled (LOW leftover). |
//! | Horse ears x2 | 1,5,1 | (70,1) / (80,1) horse_* | LOW-MED | 4x6 rects cols70-73 / 80-83 rows1-6, all faces 100% in-rect; dark ear-tip pairs (71,72),(81,82) at row0-1 and the (76,77) middle pair (forelock bit, unmodelled LOW). |
//! | Horse body | 20,28,12 | (2,28) horse_* | MED | Rx(-90deg) quadruped layout (world 20 wide x 12 tall x 28 long): face occ top 83% bottom 76% west 92% north 89% east 95% south 76% on the crowded 128x128 sheet (neighbouring unfolds touch, depressing every candidate). Unfold 64x40 cols2-65 rows28-67 texturally overlaps the leg rect region — documented MED anomaly. |
//! | Horse legs x4 | 8,12,8 | (16,34) horse_* shared | MED | top/bottom/north/east faces 100%, west 53% / south 73% (gaps where the neighbouring body tex paint thins). One shared rect for all four legs (quadruped pattern). |
//! | Horse tail | 17,8,1 | (78,34) horse_* | LOW-MED | all faces 100% (36x9 slab cols78-113 rows34-42, bbox-exact). Slab split is alpha-unique for the rect; the 17-wide stored dx is read as a flat tail ribbon rotated upright (Rz) at the rear — anatomy LOW, alpha HIGH. |
//! | Horse (80,0) plate | — omitted — | (80,0) | LOW (absence) | cols80-115 rows0-11 (36x12) also fits a (10,1,8) slab at 100% per face, but no recalled part claims it (forelock plate? tail-top?) and it texturally overlaps the ear rects. Omitted + flagged; W6 arbiter. |
//! | Wolf head | 6,6,4 | (0,0) wolf* | HIGH | all faces 100%; eyes near-black (18,20,22) at (5,6),(8,6) inside the north face cols4-9 rows4-9 (painted front, `Ry(pi)`). |
//! | Wolf snout | 6,3,4 | (0,10) wolf* | MED-HIGH | top/west/north/east 100%, bottom 0% (against head), south 78% (cols16-21 rows15-16 block covers most of it; 1px gap col15 rows14-16 + 5px at cols20-21 rows14-16 fall outside every unfold — LOW leftover). Nose px (5,14) on the north face top row; angry-mouth colour diffs land in rows11-16 here. |
//! | Wolf mane (ruff plate) | 7,6,1 | (28,0) wolf* | MED-HIGH | all faces 100% (unfold cols28-43 rows0-6). Sharp colour boundary at col36 in rows0-6 (dark ~140-160 cols28-35 vs light ~200-214 cols36-43) sits exactly on the north\|east face edge of this split. |
//! | Wolf collar overlay | 7,6,1 (= mane) | (28,0) wolf_collar, layer 2 | MED-HIGH | duplicate of the mane box; the 26px band (rows0/6 full cols28-35, cols28/35 rows1-5) maps onto its top/west/north-bottom faces — tame texture has exactly those 26px transparent, collar texture paints exactly those 26px. |
//! | Wolf body | 6,9,6 | (18,14) wolf* | MED | Rx(-90deg): world 6 wide x 6 tall x 9 long. bottom/west/north/east/south faces 100%, top face 0% — under Rx(-90deg) the local top face is the world rear (against tail), the one unpainted face. Alternative (6,3,6)@(18,20)+tail-split rejected: 3px body length is anatomically impossible. |
//! | Wolf tail | 13,4,2 | (21,7) wolf* | LOW-MED | all faces 100% (30x6 cols21-50 rows7-12, bbox-exact, smooth dark-to-light row gradient = underside shading). Splits (12,3,3)/(14,5,1) are alpha-identical; (13,4,2) chosen, anatomy W6-arbiter. |
//! | Wolf legs x4 | 2,8,2 | (0,18) FL/BL, (9,18) FR/BR wolf* | HIGH | all faces 100% including top/bottom strips (rows18-19 cols2-5 / 11-14). Anomaly LOW: leg1 bottom-face 2x2 is uniform tan (161,120,91) where leg2's is mixed grey — paw-pad vs tongue-paint ambiguity in 4px, unresolved. |
//! | Ocelot head | 10,5,5 | (0,0) cat/* | MED | top/west/north/east 100%, bottom 0% (neck attachment), south 88% — the south rect texturally overlaps the body unfold region (cols20-29 rows6-9 are body paint): documented anomaly (back face hidden against the body either way). Green eyes (31,111,50) at (6,6),(8,6) inside the north face cols5-14 rows5-9; inset asymmetry (1px left / 6px right) LOW. |
//! | Ocelot ears x2 | 2,4,2 | (26,0) shared cat/* | MED | all faces 100% (8x6 cols26-33 rows0-5, bbox-exact); inner-ear pink-tan px (33,1),(33,2),(29,4),(31,4). One shared rect, two box instances (legs pattern). |
//! | Ocelot body | 6,12,4 | (20,6) cat/* | HIGH | Rx(-90deg): world 6 wide x 4 tall x 12 long; all faces 100% (unfold 20x16 cols20-39 rows6-21, bbox-exact). |
//! | Ocelot tail | 3,9,1 | (40,2) cat/* | HIGH | all faces 100% (8x10 cols40-47 rows2-11); dark ring bands at rows3 and 6 = tail stripes. Tail-tip px cols42-45 rows0-1 (8px) above the unfold unmodelled LOW. |
//! | Ocelot legs x4 | 2,6,2 | (0,16) FL/BL, (8,16) FR/BR cat/* | MED (FL/BL HIGH) | (0,16) rect: all faces 100%. (8,16) rect: solid only to row20 (cols8-15 rows21-23 transparent in texture) — FR/BR lower side faces sample transparent texels (LOW anomaly; boxes keep dy=6 so feet reach the ground plane of the shared body). |
//! | Ocelot snout | — none — | — | LOW (absence) | No candidate box fits the jagged cols0-15 rows10-15 tex region (~48px) at better than ~55% per face; muzzle is painted on the head box (cow precedent). Region left unmodelled, W6 arbiter. |
//!
//! ## W6 arbiter disposition (Batch-C2, evidence-gated §9.5 — I6)
//!
//! Re-decoded 2026-12-15 (own PIL pass over the runtime PNGs);
//! outcome is **doc-only, no geometry change** — before/after
//! zero-pose extents are identical, pinned by
//! `w6_arbiter_zero_pose_extents_pinned`:
//! - Horse neck/muzzle/ears/tail placements stay RECALL LOW-MED:
//!   texture pixels pin box sizes/UVs (table above) but cannot
//!   discriminate placement pivots. Zero-pose extents (pinned in
//!   the test below: horse front/side .56/1.11, wolf .73/1.18,
//!   ocelot .53/1.03) exceed the §11.3 RECALL-LOW ±15% tripwire
//!   for horse/wolf — a flag for the I8 capture arbiter, not
//!   proof against the HIGH PIL box evidence, so no placement is
//!   moved on the tripwire alone. The (80,0) plate stays omitted:
//!   cols80–115 rows0–11
//!   are 296/432 opaque in brown, the ear-right unfold (80,1)
//!   already claims cols80–83 rows1–6, and no recalled part claims
//!   the remainder — a plate box would double-sample claimed
//!   texels.
//! - Wolf body/tail split stays (6,9,6)+(13,4,2): the tail rect
//!   cols21–50 rows7–12 is 180/180 opaque and the candidate splits
//!   are alpha-identical over the same union, so extents cannot
//!   discriminate (§9.5 condition) — KD stands. Tail droop is
//!   already parameterised by `health_frac` in [`wolf_model`]
//!   (play-side wiring is I7 §10.4, not geometry here).
//! - Ocelot snout stays omitted (cols0–15 rows10–15 re-decodes to
//!   40 jagged opaque px; no candidate box fits). FR/BR leg anomaly
//!   stands as modelled: the (8,16) rect is opaque rows16–20 and
//!   fully transparent rows21–23 (re-verified), while FL/BL (0,16)
//!   is opaque throughout — dy=6 is kept so feet reach the ground
//!   plane and the transparent lower texels discard at render.
//!
//! ## W7 I3 horse extent revisit (evidence-gated, wave-07 spec §6)
//!
//! Before (W6 pin): zero-pose horse 20 x 36 x 39.84px (W x H x D),
//! front 20/36 = .556 (+24% vs the RECALL-LOW .45 table row), side
//! 39.84/36 = 1.107 (−26% vs 1.50). Re-derivation (own PIL pass over
//! `horse_brown.png`: 4620 opaque px, alpha bbox cols0–115 rows0–67;
//! per-face rects re-verified — cranium 100/0/100/100/100/54%,
//! neck 100/0/100/100/100/55%, muzzle top 100%/north 96%/bottom 0%,
//! mane all 100% except south 0%, ears 100% in-rect, body
//! 83/76/92/89/95/76%, legs top/bottom/north/east 100%, tail all
//! 100% on the 36x9 slab) pins sizes/UVs exactly as tabled above and
//! finds **no axis-assignment or x-offset error**: body `Rx(-90deg)`
//! maps stored dy28→world z ±14 / dz12→world y 11..23, head-group
//! `Ry(pi)` maps the painted north face to world +z (muzzle front),
//! and every head-group box is x-centred (cranium ±5, neck/muzzle
//! ±4, mane ±2, ears centred ±2.5) — front width 20px is the HIGH
//! body box (forbidden here), so the +24% front error is a *height*
//! shortfall: max y is the mane top at 36px. Texture pixels cannot
//! discriminate absolute pivots (they pin sizes/UVs and, via 0%
//! attachment faces, which neighbours must overlap), so only the
//! §6 candidate moves were tried, in order, offsets/pivots only:
//! - (a) Tail rotation: Rx 0.35→0.55 (+0.2) extends min-z
//!   −14.84→−15.52 (side 1.107→1.125 standalone, front unchanged) —
//!   **kept**. Rx −0.2 worsens min-z (−14.09); Rz ±0.2 leaves the
//!   extent unchanged (in-plane spin) — both rejected. Pixel basis:
//!   none discriminates Rx (all tail faces 100%); the dock pivot
//!   (0,16,−13) stays embedded in the body rear, so rotation about
//!   the dock preserves attachment while the bottom tip swings
//!   rearward — direction corroborated by the W6-T2 side shot (~1.15).
//! - (b) Mane +3px y (24→27 offset, 30→33 pivot): height 36→39,
//!   front .556→.513 standalone but side 1.125→1.022 (−7.7% rel,
//!   fails the <2% other-aspect rule standalone) — **kept only as
//!   part of the (a)+(b)+(c) package** below. Ears +y **rejected**:
//!   ear bases sit exactly on the cranium top (y29 == 29, a clean
//!   seat at the pinned sizes) and ears drive no extent (mane top
//!   is higher), so raising them only breaks the seat. Mane-neck
//!   joint under +3: mane bottom 27 still embeds 2px into the neck
//!   top (29), satisfying the mane south-face-0% (against-neck)
//!   attachment evidence; the dark texels at cols62–65 rows0–3
//!   directly above the mane top face (rows4–7) are the previously
//!   noted LOW leftover, consistent with — not proof of — a taller
//!   crest.
//! - (c) Neck/cranium/muzzle +3px z (offset+pivot, the §6 bound),
//!   with mane/ears carried +3px z as a seat-preserving
//!   accompaniment (permitted mane/ear offsets; whole head-group
//!   translation leaves every internal overlap/seat invariant and
//!   changes no extent — mane/ears stay inside the depth span):
//!   muzzle front 25→28, depth +3 standalone. Cost, recorded: the
//!   neck-body embed (3px in z) becomes a face-touch at z14 (no
//!   gap; neck back face against the body front face over the
//!   x±4 × y21..23 strip). Kept for the depth that compensates (b).
//!
//! Package result (before → after): 20x36x39.84 → **20x39x43.52**,
//! front .556→**.513** (+23.5% → +14.0% vs .45: inside the ±15%
//! tripwire — front FIXED-by-tripwire, h=39 being the spec §6
//! threshold; the .45 row itself stays RECALL-LOW/suspect), side
//! 1.107→**1.116** (+0.8% rel, both aspects strictly improve, other
//! move <2%). Side vs 1.50 remains **OPEN-KD**: reaching 1.50 at
//! h39 needs depth ≈58.5px, but the HIGH body pins depth to ±14px
//! and sizes are forbidden — unreachable in-gate (W6-T2 screenshot
//! side ~1.15 likewise corroborates ~1.11, not 1.50; the table row
//! is uncorroborated). Feet (y=0), body and leg pins are untouched;
//! part counts, sizes, tex offsets, ids/layers/textures unchanged.
//!
//! Placement pivots/offsets (px) are recalled vanilla-style values
//! constrained by the measured dims and the AABB heights (horse
//! 1.4x1.6, wolf/ocelot 0.6x0.8; model-over-AABB overhang is
//! vanilla-like, KD-noted): horse body top 23px + head/ears to 34px
//! and the mane crest to 39px after the W7 +3y above (~2.4 blocks
//! vs 1.6 AABB — vanilla horse heads overhang likewise),
//! wolf top 14px (~0.88 vs 0.8), ocelot head top 15px + ears 19px
//! (~1.19 vs 0.8 with ears — cat ears overhang in vanilla too).

use crate::model::{
    quadruped_pose, PartBox, PartPose, PART_BODY, PART_COLLAR, PART_EAR_LEFT, PART_EAR_RIGHT,
    PART_HEAD, PART_LEG_BL, PART_LEG_BR, PART_LEG_FL, PART_LEG_FR, PART_MANE, PART_SNOUT,
    PART_TAIL,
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

// ---------------------------------------------------------------------------
// Texture names (entity-atlas allowlist names, spec §4; I1 landed the
// 42-sprite allowlist with exactly these strings).
// ---------------------------------------------------------------------------

/// Horse coat textures by variant 0..=6 (order = spec §1.3 listing:
/// black, brown, chestnut, creamy, darkbrown, gray, white). Variants
/// above 6 clamp to 6 (white).
pub const HORSE_COAT_TEXTURES: [&str; 7] = [
    "entity/horse/horse_black",
    "entity/horse/horse_brown",
    "entity/horse/horse_chestnut",
    "entity/horse/horse_creamy",
    "entity/horse/horse_darkbrown",
    "entity/horse/horse_gray",
    "entity/horse/horse_white",
];
/// Brown coat texture (the derivation-reference coat; variant 1).
pub const TEX_HORSE_BROWN: &str = "entity/horse/horse_brown";
/// Donkey texture (own file; geometry = horse geometry, alpha differs
/// by 276px — same boxes).
pub const TEX_DONKEY: &str = "entity/horse/donkey";
/// Mule texture (no dedicated mule sounds; texture file exists).
pub const TEX_MULE: &str = "entity/horse/mule";
/// Skeleton horse texture (bone-gap alpha on the horse geometry).
pub const TEX_SKELETON_HORSE: &str = "entity/horse/horse_skeleton";
/// Zombie horse texture.
pub const TEX_ZOMBIE_HORSE: &str = "entity/horse/horse_zombie";
/// Wolf wild texture.
pub const TEX_WOLF: &str = "entity/wolf/wolf";
/// Wolf tamed texture (collar band texels transparent; collar overlay
/// paints them).
pub const TEX_WOLF_TAME: &str = "entity/wolf/wolf_tame";
/// Wolf angry texture (colour-only variant of wild).
pub const TEX_WOLF_ANGRY: &str = "entity/wolf/wolf_angry";
/// Wolf collar overlay texture (26 opaque px, greyscale band; tint by
/// collar colour is Wave-39+ item-meta scope, KD).
pub const TEX_WOLF_COLLAR: &str = "entity/wolf/wolf_collar";
/// Ocelot wild texture.
pub const TEX_OCELOT: &str = "entity/cat/ocelot";
/// Tamed cat morph textures by tame variant 0..=2 (black/red/siamese;
/// set at tame time by an `next_int_bound(3)` draw in the bridge,
/// spec §9.2). Variants wrap modulo 3.
pub const CAT_MORPH_TEXTURES: [&str; 3] =
    ["entity/cat/black", "entity/cat/red", "entity/cat/siamese"];

/// Coat texture for a horse `variant` (0..=6; clamps above 6).
pub fn horse_coat_texture(coat: u8) -> &'static str {
    HORSE_COAT_TEXTURES[(coat.min(6)) as usize]
}

/// Markings overlay texture for `markings` (spec §3.2: 0 none, 1 white,
/// 2 whitefield, 3 whitedots, 4 blackdots). Out-of-range ⇒ `None`.
pub fn horse_markings_texture(markings: u8) -> Option<&'static str> {
    match markings {
        1 => Some("entity/horse/horse_markings_white"),
        2 => Some("entity/horse/horse_markings_whitefield"),
        3 => Some("entity/horse/horse_markings_whitedots"),
        4 => Some("entity/horse/horse_markings_blackdots"),
        _ => None,
    }
}

/// Armor overlay texture for `armor` tier (spec §3.2: 0 none, 1 iron,
/// 2 gold, 3 diamond). Out-of-range ⇒ `None`.
pub fn horse_armor_texture(armor: u8) -> Option<&'static str> {
    match armor {
        1 => Some("entity/horse/armor/horse_armor_iron"),
        2 => Some("entity/horse/armor/horse_armor_gold"),
        3 => Some("entity/horse/armor/horse_armor_diamond"),
        _ => None,
    }
}

/// Wolf base texture by state: angry wins over tamed (vanilla
/// `RenderWolf` texture precedence), then tamed, then wild.
pub fn wolf_texture(tamed: bool, angry: bool) -> &'static str {
    if angry {
        TEX_WOLF_ANGRY
    } else if tamed {
        TEX_WOLF_TAME
    } else {
        TEX_WOLF
    }
}

/// Cat texture: wild ocelot skin when untamed; tamed morph by
/// `variant` (0 black, 1 red, 2 siamese, wrapping modulo 3).
pub fn cat_texture(tamed: bool, variant: u8) -> &'static str {
    if tamed {
        CAT_MORPH_TEXTURES[(variant % 3) as usize]
    } else {
        TEX_OCELOT
    }
}

// ---------------------------------------------------------------------------
// Horse family (128x128; one geometry, texture-parameterized)
// ---------------------------------------------------------------------------

/// Horse-family part table on `base_texture` (one of the coat files,
/// donkey/mule/skeleton/zombie) plus state overlays:
///
/// - core boxes (layer 0) on `base_texture`: body, cranium head,
///   second head-group neck box, muzzle snout, mane, 2 ears, 4 legs,
///   tail (12 boxes; see module derivation table for confidence);
/// - markings overlay (spec §9.1): every core box duplicated at
///   `layer=2` (no growth, same geometry/UVs) on the markings texture
///   when `markings` is 1..=4 — markings alpha is a strict subset of
///   coat alpha, so unpainted faces discard cleanly;
/// - armor overlay: body + head-group boxes duplicated at `layer=2`
///   on the tier texture when `armor` is 1..=3 (armor alpha likewise
///   subsets the coat);
/// - `saddled`: **state-only** — there is no saddle texture on disk
///   (15 files + 3 armor files in `horse/`, none saddle; spec
///   §1.3/§9.1 KD), so the
///   flag intentionally adds no parts (pinned by test).
pub fn horse_model(
    base_texture: &'static str,
    markings: u8,
    saddled: bool,
    armor: u8,
) -> Vec<PartBox> {
    let _ = saddled; // state-only, no saddle texture on disk (see docs)
                     // Body: stored (20,28,12) with Rx(-90deg) quadruped layout — local
                     // box centred on the pivot (offset = pivot - size/2, W4 rule);
                     // world x +/-10, y 11..23, z +/-14.
    let core: Vec<PartBox> = vec![
        pb(
            PART_BODY,
            [-10.0, 3.0, -6.0],
            [20.0, 28.0, 12.0],
            [2, 28],
            [0.0, 17.0, 0.0],
            BODY_ROT,
            false,
            0,
            base_texture,
        ),
        // Cranium head: world y 24..29, z 16..23 (local z 19..26
        // under Ry(pi) about z21); pivot at the neck joint. W7 I3:
        // head-group +3px z (see module docs).
        pb(
            PART_HEAD,
            [-5.0, 24.0, 19.0],
            [10.0, 5.0, 7.0],
            [0, 0],
            [0.0, 26.0, 21.0],
            FRONT_PI,
            false,
            0,
            base_texture,
        ),
        // Neck box (second head-group box): world y 21..29, z 14..22
        // (W7 I3 head-group +3px z; back face now face-touches the
        // body front at z14 instead of embedding 3px — see docs).
        pb(
            PART_HEAD,
            [-4.0, 21.0, 14.0],
            [8.0, 8.0, 8.0],
            [0, 12],
            [0.0, 25.0, 18.0],
            FRONT_PI,
            false,
            0,
            base_texture,
        ),
        // Muzzle/snout box: world y 18..32, z 22..28 (long front
        // column; W7 I3 head-group +3px z puts the front at z28).
        pb(
            PART_SNOUT,
            [-4.0, 18.0, 22.0],
            [8.0, 14.0, 6.0],
            [24, 18],
            [0.0, 25.0, 25.0],
            FRONT_PI,
            false,
            0,
            base_texture,
        ),
        // Mane crest slab behind the neck: y 27..39, z 15..19 (W7 I3:
        // +3px y for the front aspect, +3px z carried with the
        // head-group translation; bottom still embeds 2px into the
        // neck top at y29 — see module docs).
        pb(
            PART_MANE,
            [-2.0, 27.0, 15.0],
            [4.0, 12.0, 4.0],
            [58, 4],
            [0.0, 33.0, 17.0],
            NO_ROT,
            false,
            0,
            base_texture,
        ),
        // Ears: y unchanged (bases seat exactly on the cranium top
        // y29 — W7 I3 rejected the +y candidate for ears); z +3px
        // carried with the head-group translation (see module docs).
        pb(
            PART_EAR_LEFT,
            [2.0, 29.0, 18.0],
            [1.0, 5.0, 1.0],
            [70, 1],
            [2.5, 29.0, 18.5],
            NO_ROT,
            false,
            0,
            base_texture,
        ),
        pb(
            PART_EAR_RIGHT,
            [-3.0, 29.0, 18.0],
            [1.0, 5.0, 1.0],
            [80, 1],
            [-2.5, 29.0, 18.5],
            NO_ROT,
            true,
            0,
            base_texture,
        ),
        pb(
            PART_LEG_FL,
            [1.0, 0.0, 5.0],
            [8.0, 12.0, 8.0],
            [16, 34],
            [5.0, 12.0, 9.0],
            NO_ROT,
            false,
            0,
            base_texture,
        ),
        pb(
            PART_LEG_FR,
            [-9.0, 0.0, 5.0],
            [8.0, 12.0, 8.0],
            [16, 34],
            [-5.0, 12.0, 9.0],
            NO_ROT,
            false,
            0,
            base_texture,
        ),
        pb(
            PART_LEG_BL,
            [1.0, 0.0, -13.0],
            [8.0, 12.0, 8.0],
            [16, 34],
            [5.0, 12.0, -9.0],
            NO_ROT,
            false,
            0,
            base_texture,
        ),
        pb(
            PART_LEG_BR,
            [-9.0, 0.0, -13.0],
            [8.0, 12.0, 8.0],
            [16, 34],
            [-5.0, 12.0, -9.0],
            NO_ROT,
            false,
            0,
            base_texture,
        ),
        // Tail ribbon: stored (17,8,1) slab rotated upright at the
        // rear (Rz tilts the long axis vertical, Rx tilts it back);
        // pivot at the dock (body rear top). W7 I3: Rx 0.35→0.55
        // (+0.2 candidate bound) swings the bottom tip rearward,
        // min-z −14.84→−15.52 about the unchanged dock pivot.
        pb(
            PART_TAIL,
            [-8.5, 12.0, -13.5],
            [17.0, 8.0, 1.0],
            [78, 34],
            [0.0, 16.0, -13.0],
            [0.55, 0.0, 1.35],
            false,
            0,
            base_texture,
        ),
    ];
    let mut parts = core.clone();
    if let Some(tex) = horse_markings_texture(markings) {
        // Markings overlay: duplicate every core box (spec §9.1).
        for p in &core {
            let mut o = *p;
            o.layer = 2;
            o.texture = tex;
            parts.push(o);
        }
    }
    if let Some(tex) = horse_armor_texture(armor) {
        // Armor overlay: body + head-group boxes only (blanket +
        // chanfron + neck guard; legs/tail/ears stay bare).
        for p in &core {
            if matches!(p.id, PART_BODY | PART_HEAD | PART_SNOUT) {
                let mut o = *p;
                o.layer = 2;
                o.texture = tex;
                parts.push(o);
            }
        }
    }
    parts
}

/// Plain-horse model by coat variant (0..=6; see [`horse_model`]).
pub fn horse_coat_model(coat: u8, markings: u8, saddled: bool, armor: u8) -> Vec<PartBox> {
    horse_model(horse_coat_texture(coat), markings, saddled, armor)
}

/// Donkey model (own texture, horse geometry).
pub fn donkey_model(markings: u8, saddled: bool, armor: u8) -> Vec<PartBox> {
    horse_model(TEX_DONKEY, markings, saddled, armor)
}

/// Mule model (own texture, horse geometry; sterile in sim).
pub fn mule_model(markings: u8, saddled: bool, armor: u8) -> Vec<PartBox> {
    horse_model(TEX_MULE, markings, saddled, armor)
}

/// Skeleton-horse model (bone-gap texture on the horse geometry).
pub fn skeleton_horse_model(markings: u8, saddled: bool, armor: u8) -> Vec<PartBox> {
    horse_model(TEX_SKELETON_HORSE, markings, saddled, armor)
}

/// Zombie-horse model (own texture, horse geometry).
pub fn zombie_horse_model(markings: u8, saddled: bool, armor: u8) -> Vec<PartBox> {
    horse_model(TEX_ZOMBIE_HORSE, markings, saddled, armor)
}

/// Horse-family idle tail sway in radians (spec §9.1 candidate
/// `sin(tick*0.12)*0.25`); feeds `PartPose::tail_wag` (I2 field,
/// `Ry` about the tail pivot). Non-finite-safe (tick is an integer).
pub fn horse_tail_wag(tick: u64) -> f32 {
    ((tick as f64) * 0.12).sin() as f32 * 0.25
}

/// Horse pose: diagonal quadruped gait + graze head pitch + tail sway
/// (see [`horse_tail_wag`]). `graze_pitch` is folded into
/// `head_pitch` by the builder; pass the sim Graze goal value (0.85)
/// here when the caller did not already fold it in.
pub fn horse_pose(
    walk_phase: f64,
    head_yaw: f32,
    head_pitch: f32,
    graze_pitch: f32,
    tick: u64,
    scale: f32,
) -> PartPose {
    let mut pose = quadruped_pose(walk_phase, head_yaw, head_pitch, graze_pitch, scale);
    pose.tail_wag = horse_tail_wag(tick);
    pose
}

// ---------------------------------------------------------------------------
// Wolf (64x32; one geometry, texture swap by state + collar overlay)
// ---------------------------------------------------------------------------

/// Wolf sitting `body_pitch` (radians, I2 field): rotates every part
/// `Rx` about the `PART_BODY` pivot — negative pitches the front up
/// (haunches down, chest raised).
pub const WOLF_SIT_BODY_PITCH: f32 = -0.45;
/// Wolf sitting hind-leg fold in `leg_swing[2..=3]` (radians):
/// negative swing folds the hind feet forward under the haunches.
pub const WOLF_SIT_HIND_FOLD: f32 = -1.9;
/// Head-pitch compensation while sitting (cancels `body_pitch` on the
/// head group so the head stays level): `head_pitch += 0.45`.
pub const WOLF_SIT_HEAD_COMP: f32 = 0.45;

/// Wolf part table by state (spec §9.2):
/// - base texture from [`wolf_texture`] (`wolf` / `wolf_tame` /
///   `wolf_angry`) on every core box — one geometry, swap only;
/// - collar overlay when `tamed`: the mane box duplicated at
///   `layer=2` (no growth) on `wolf_collar` as `PART_COLLAR` — the
///   26px band maps to the mane faces at tex (28,0) (see module docs);
/// - `sitting` + `health_frac` (0..=1, clamped): tail base rotation
///   droops with the sit ∝ health (vanilla behaviour, render-side;
///   healthy wolves hold the tail higher). Body pitch and the hind-leg
///   fold are pose-side ([`wolf_pose`]), not baked here.
pub fn wolf_model(tamed: bool, angry: bool, sitting: bool, health_frac: f32) -> Vec<PartBox> {
    let tex = wolf_texture(tamed, angry);
    let hf = if health_frac.is_finite() {
        health_frac.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let tail_rx = if sitting {
        // Droop toward the ground, healthier wolves less so (LOW).
        -1.0 + 0.6 * hf
    } else {
        0.5
    };
    let mane = pb(
        PART_MANE,
        [-3.5, 8.0, 3.0],
        [7.0, 6.0, 1.0],
        [28, 0],
        [0.0, 11.0, 3.5],
        NO_ROT,
        false,
        0,
        tex,
    );
    let mut parts = vec![
        pb(
            PART_HEAD,
            [-3.0, 8.0, 4.0],
            [6.0, 6.0, 4.0],
            [0, 0],
            [0.0, 11.0, 5.0],
            FRONT_PI,
            false,
            0,
            tex,
        ),
        pb(
            PART_SNOUT,
            [-3.0, 7.0, 8.0],
            [6.0, 3.0, 4.0],
            [0, 10],
            [0.0, 8.5, 10.0],
            FRONT_PI,
            false,
            0,
            tex,
        ),
        mane,
        // Body: stored (6,9,6) Rx(-90deg) (world 6w x 6h x 9l,
        // y 8..14, z +/-4.5), centred on the pivot.
        pb(
            PART_BODY,
            [-3.0, 6.5, -3.0],
            [6.0, 9.0, 6.0],
            [18, 14],
            [0.0, 11.0, 0.0],
            BODY_ROT,
            false,
            0,
            tex,
        ),
        pb(
            PART_TAIL,
            [-6.5, 12.0, -9.0],
            [13.0, 4.0, 2.0],
            [21, 7],
            [0.0, 13.0, -4.5],
            [tail_rx, 0.0, 0.0],
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_FL,
            [1.0, 0.0, 1.0],
            [2.0, 8.0, 2.0],
            [0, 18],
            [2.0, 8.0, 2.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_FR,
            [-3.0, 0.0, 1.0],
            [2.0, 8.0, 2.0],
            [9, 18],
            [-2.0, 8.0, 2.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_BL,
            [1.0, 0.0, -3.0],
            [2.0, 8.0, 2.0],
            [0, 18],
            [2.0, 8.0, -2.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_BR,
            [-3.0, 0.0, -3.0],
            [2.0, 8.0, 2.0],
            [9, 18],
            [-2.0, 8.0, -2.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
    ];
    if tamed {
        let mut collar = mane;
        collar.id = PART_COLLAR;
        collar.layer = 2;
        collar.texture = TEX_WOLF_COLLAR;
        parts.push(collar);
    }
    parts
}

/// Wolf tail-wag angle (radians, `PartPose::tail_wag`): eager wag
/// while following the owner (amplitude scales with health —
/// RECALL-LOW), gentle idle sway otherwise, still while sitting
/// (the sitting droop is the model's tail base rotation).
pub fn wolf_tail_wag(tick: u64, following: bool, sitting: bool, health_frac: f32) -> f32 {
    if sitting {
        return 0.0;
    }
    let hf = if health_frac.is_finite() {
        health_frac.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if following {
        ((tick as f64) * 0.35).sin() as f32 * 0.35 * (0.4 + 0.6 * hf)
    } else {
        ((tick as f64) * 0.08).sin() as f32 * 0.06
    }
}

/// Wolf pose: diagonal gait, or the sitting pose when `sitting`
/// (`body_pitch` front-up about the body pivot + hind-leg fold +
/// head-level compensation; front legs straight, gait suppressed).
#[allow(clippy::too_many_arguments)] // pose-input bundle, mirrors build_part_mesh style
pub fn wolf_pose(
    walk_phase: f64,
    head_yaw: f32,
    head_pitch: f32,
    tick: u64,
    following: bool,
    sitting: bool,
    health_frac: f32,
    scale: f32,
) -> PartPose {
    let mut pose = quadruped_pose(walk_phase, head_yaw, head_pitch, 0.0, scale);
    pose.tail_wag = wolf_tail_wag(tick, following, sitting, health_frac);
    if sitting {
        pose.leg_swing = [0.0, 0.0, WOLF_SIT_HIND_FOLD, WOLF_SIT_HIND_FOLD];
        pose.body_pitch = WOLF_SIT_BODY_PITCH;
        pose.head_pitch += WOLF_SIT_HEAD_COMP;
    }
    pose
}

// ---------------------------------------------------------------------------
// Ocelot / cat (64x32; one geometry, wild skin or tamed morph)
// ---------------------------------------------------------------------------

/// Ocelot/cat part table (spec §9.2): wild `cat/ocelot` skin when
/// untamed, tamed morph ([`cat_texture`]) when tamed — one geometry.
/// No snout box (muzzle painted on the head box; see module docs).
/// Tail base rotation curls it up-back; the curl sway is pose-side
/// ([`ocelot_tail_wag`]).
pub fn ocelot_model(tamed: bool, variant: u8) -> Vec<PartBox> {
    let tex = cat_texture(tamed, variant);
    vec![
        pb(
            PART_HEAD,
            [-5.0, 10.0, 6.0],
            [10.0, 5.0, 5.0],
            [0, 0],
            [0.0, 12.5, 8.0],
            FRONT_PI,
            false,
            0,
            tex,
        ),
        pb(
            PART_EAR_LEFT,
            [2.0, 15.0, 7.0],
            [2.0, 4.0, 2.0],
            [26, 0],
            [3.0, 15.0, 8.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
        pb(
            PART_EAR_RIGHT,
            [-4.0, 15.0, 7.0],
            [2.0, 4.0, 2.0],
            [26, 0],
            [-3.0, 15.0, 8.0],
            NO_ROT,
            true,
            0,
            tex,
        ),
        // Body: stored (6,12,4) Rx(-90deg) (world 6w x 4h x 12l,
        // y 6..10, z +/-6), centred on the pivot.
        pb(
            PART_BODY,
            [-3.0, 2.0, -2.0],
            [6.0, 12.0, 4.0],
            [20, 6],
            [0.0, 8.0, 0.0],
            BODY_ROT,
            false,
            0,
            tex,
        ),
        pb(
            PART_TAIL,
            [-1.5, 8.0, -7.0],
            [3.0, 9.0, 1.0],
            [40, 2],
            [0.0, 12.0, -6.0],
            [-0.6, 0.0, 0.0],
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_FL,
            [1.0, 0.0, 3.0],
            [2.0, 6.0, 2.0],
            [0, 16],
            [2.0, 6.0, 4.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_FR,
            [-3.0, 0.0, 3.0],
            [2.0, 6.0, 2.0],
            [8, 16],
            [-2.0, 6.0, 4.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_BL,
            [1.0, 0.0, -5.0],
            [2.0, 6.0, 2.0],
            [0, 16],
            [2.0, 6.0, -4.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
        pb(
            PART_LEG_BR,
            [-3.0, 0.0, -5.0],
            [2.0, 6.0, 2.0],
            [8, 16],
            [-2.0, 6.0, -4.0],
            NO_ROT,
            false,
            0,
            tex,
        ),
    ]
}

/// Ocelot tail sway (radians, `PartPose::tail_wag`): the curled tail
/// sways gently at idle and a little more while following the owner
/// (spec §9.2 candidate; RECALL-LOW).
pub fn ocelot_tail_wag(tick: u64, following: bool) -> f32 {
    if following {
        ((tick as f64) * 0.2).sin() as f32 * 0.12
    } else {
        ((tick as f64) * 0.06).sin() as f32 * 0.04
    }
}

/// Ocelot pose: diagonal gait + tail sway (see [`ocelot_tail_wag`]).
/// Head pitch/yaw pass through (a sneaking-approach head dip is the
/// caller's `head_pitch`).
pub fn ocelot_pose(
    walk_phase: f64,
    head_yaw: f32,
    head_pitch: f32,
    tick: u64,
    following: bool,
    scale: f32,
) -> PartPose {
    let mut pose = quadruped_pose(walk_phase, head_yaw, head_pitch, 0.0, scale);
    pose.tail_wag = ocelot_tail_wag(tick, following);
    pose
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{build_part_mesh, fits_in_texture, unfold_rect};

    fn rects_any(_name: &str) -> Option<[u16; 4]> {
        Some([0, 0, 128, 128])
    }

    fn build128(parts: &[PartBox], pose: &PartPose) -> crate::Mesh {
        build_part_mesh(
            parts, pose, &rects_any, 128, 128, 128, 128, [0.0; 3], 0.0, false,
        )
    }

    fn build64(parts: &[PartBox], pose: &PartPose) -> crate::Mesh {
        build_part_mesh(
            parts, pose, &rects_any, 128, 128, 64, 32, [0.0; 3], 0.0, false,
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

    #[test]
    fn horse_parts_fit_128_including_overlays() {
        for coat in 0..=6u8 {
            for markings in 0..=4u8 {
                for armor in 0..=3u8 {
                    for p in horse_coat_model(coat, markings, true, armor) {
                        assert!(
                            fits_in_texture(&p, 128, 128),
                            "horse part id {} tex {} size {:?} off {:?} unfold {:?} must fit 128x128",
                            p.id,
                            p.texture,
                            p.size,
                            p.tex_offset,
                            unfold_rect(&p)
                        );
                    }
                }
            }
        }
        for p in donkey_model(4, true, 3) {
            assert!(fits_in_texture(&p, 128, 128), "donkey part {p:?}");
        }
        for p in mule_model(2, false, 1) {
            assert!(fits_in_texture(&p, 128, 128), "mule part {p:?}");
        }
        for p in skeleton_horse_model(0, false, 0) {
            assert!(fits_in_texture(&p, 128, 128), "skeleton part {p:?}");
        }
        for p in zombie_horse_model(3, false, 2) {
            assert!(fits_in_texture(&p, 128, 128), "zombie part {p:?}");
        }
        // Resolved dims pinned (module derivation table).
        let parts = horse_coat_model(1, 0, false, 0);
        let body = only(&parts, PART_BODY)[0];
        assert_eq!(body.size, [20.0, 28.0, 12.0]);
        assert_eq!(body.tex_offset, [2, 28]);
        assert_eq!(unfold_rect(&body), [2, 28, 64, 40]);
        let leg = only(&parts, PART_LEG_FL)[0];
        assert_eq!(leg.size, [8.0, 12.0, 8.0]);
        assert_eq!(leg.tex_offset, [16, 34]);
    }

    #[test]
    fn wolf_ocelot_parts_fit_64x32() {
        let wolf = wolf_model(true, true, true, 0.5);
        let wolf2 = wolf_model(false, false, false, 1.0);
        let cat = ocelot_model(true, 2);
        let cat2 = ocelot_model(false, 0);
        for p in wolf.iter().chain(&wolf2).chain(&cat).chain(&cat2) {
            assert!(
                fits_in_texture(p, 64, 32),
                "part id {} tex {} size {:?} off {:?} unfold {:?} must fit 64x32",
                p.id,
                p.texture,
                p.size,
                p.tex_offset,
                unfold_rect(p)
            );
        }
        // Resolved dims pinned (module derivation table).
        let head = only(&wolf2, PART_HEAD)[0];
        assert_eq!(head.size, [6.0, 6.0, 4.0]);
        assert_eq!(head.tex_offset, [0, 0]);
        let body = only(&wolf2, PART_BODY)[0];
        assert_eq!(body.size, [6.0, 9.0, 6.0]);
        assert_eq!(body.tex_offset, [18, 14]);
        let mane = only(&wolf2, PART_MANE)[0];
        assert_eq!(mane.size, [7.0, 6.0, 1.0]);
        assert_eq!(mane.tex_offset, [28, 0]);
        let cat_body = only(&cat2, PART_BODY)[0];
        assert_eq!(cat_body.size, [6.0, 12.0, 4.0]);
        assert_eq!(cat_body.tex_offset, [20, 6]);
        let cat_tail = only(&cat2, PART_TAIL)[0];
        assert_eq!(cat_tail.size, [3.0, 9.0, 1.0]);
        assert_eq!(cat_tail.tex_offset, [40, 2]);
        assert_eq!(unfold_rect(&cat_tail), [40, 2, 8, 10]);
    }

    #[test]
    fn horse_family_counts_and_texture_names() {
        // Core = body + 2 head-group (cranium+neck) + snout + mane +
        // 2 ears + 4 legs + tail = 12.
        let bare = horse_coat_model(1, 0, false, 0);
        assert_eq!(bare.len(), 12);
        assert_eq!(only(&bare, PART_HEAD).len(), 2);
        assert_eq!(only(&bare, PART_SNOUT).len(), 1);
        assert_eq!(only(&bare, PART_MANE).len(), 1);
        assert_eq!(only(&bare, PART_EAR_LEFT).len(), 1);
        assert_eq!(only(&bare, PART_EAR_RIGHT).len(), 1);
        assert_eq!(only(&bare, PART_TAIL).len(), 1);
        for id in [PART_LEG_FL, PART_LEG_FR, PART_LEG_BL, PART_LEG_BR] {
            assert_eq!(only(&bare, id).len(), 1, "leg id {id}");
        }
        assert!(bare
            .iter()
            .all(|p| p.layer == 0 && p.texture == TEX_HORSE_BROWN));
        // Coat order 0..6 per HORSE_COAT_TEXTURES; clamp above 6.
        assert_eq!(horse_coat_texture(0), "entity/horse/horse_black");
        assert_eq!(horse_coat_texture(6), "entity/horse/horse_white");
        assert_eq!(horse_coat_texture(200), "entity/horse/horse_white");
        for (coat, tex) in HORSE_COAT_TEXTURES.iter().enumerate() {
            assert_eq!(horse_coat_texture(coat as u8), *tex);
        }
        // Family wrappers swap only the base texture.
        assert_eq!(donkey_model(0, false, 0)[0].texture, TEX_DONKEY);
        assert_eq!(mule_model(0, false, 0)[0].texture, TEX_MULE);
        assert_eq!(
            skeleton_horse_model(0, false, 0)[0].texture,
            TEX_SKELETON_HORSE
        );
        assert_eq!(zombie_horse_model(0, false, 0)[0].texture, TEX_ZOMBIE_HORSE);
        assert_eq!(
            donkey_model(0, false, 0).len(),
            bare.len(),
            "donkey geometry == horse geometry"
        );
    }

    #[test]
    fn markings_armor_overlay_layer_semantics() {
        // Markings: every core box duplicated at layer>=2, geometry
        // identical to layer 0 (builder no-growth rule), markings tex.
        let marked = horse_coat_model(1, 1, false, 0);
        assert_eq!(marked.len(), 24);
        let overlays: Vec<_> = marked.iter().filter(|p| p.layer >= 2).collect();
        assert_eq!(overlays.len(), 12);
        assert!(overlays
            .iter()
            .all(|p| p.texture == "entity/horse/horse_markings_white"));
        // Per-box geometry equality: layer-2 clone vs its layer-0 core
        // must build identical vertex positions (no growth).
        let core_only = horse_coat_model(1, 0, false, 0);
        let core_mesh = build128(&core_only, &PartPose::default());
        let overlay_only: Vec<PartBox> = overlays.iter().map(|p| **p).collect();
        let overlay_mesh = build128(&overlay_only, &PartPose::default());
        assert_eq!(core_mesh.vertices.len(), overlay_mesh.vertices.len());
        for (a, b) in core_mesh.vertices.iter().zip(&overlay_mesh.vertices) {
            assert_eq!(a.pos, b.pos, "layer>=2 overlay must not grow geometry");
        }
        // Markings texture mapping (spec §3.2 order).
        assert_eq!(horse_markings_texture(0), None);
        assert_eq!(
            horse_markings_texture(1),
            Some("entity/horse/horse_markings_white")
        );
        assert_eq!(
            horse_markings_texture(2),
            Some("entity/horse/horse_markings_whitefield")
        );
        assert_eq!(
            horse_markings_texture(3),
            Some("entity/horse/horse_markings_whitedots")
        );
        assert_eq!(
            horse_markings_texture(4),
            Some("entity/horse/horse_markings_blackdots")
        );
        assert_eq!(horse_markings_texture(9), None);
        // Armor: body + head-group boxes only (body, head x2, snout
        // = 4 boxes), layer>=2, tier textures 1 iron / 2 gold / 3 diamond.
        for (tier, tex) in [
            (1u8, "entity/horse/armor/horse_armor_iron"),
            (2, "entity/horse/armor/horse_armor_gold"),
            (3, "entity/horse/armor/horse_armor_diamond"),
        ] {
            let armored = horse_coat_model(1, 0, false, tier);
            assert_eq!(armored.len(), 16, "tier {tier}: 12 core + 4 armor");
            let armor_parts: Vec<_> = armored.iter().filter(|p| p.layer >= 2).collect();
            assert_eq!(armor_parts.len(), 4);
            assert!(armor_parts.iter().all(|p| p.texture == tex && p.layer == 2));
            let ids: Vec<u8> = armor_parts.iter().map(|p| p.id).collect();
            assert!(ids.contains(&PART_BODY));
            assert_eq!(ids.iter().filter(|&&i| i == PART_HEAD).count(), 2);
            assert!(ids.contains(&PART_SNOUT));
            assert!(!ids.contains(&PART_LEG_FL), "legs stay bare under armor");
        }
        assert_eq!(horse_armor_texture(0), None);
        assert_eq!(horse_armor_texture(4), None);
    }

    #[test]
    fn saddle_is_state_only_no_parts() {
        // No saddle texture exists on disk (spec §1.3): the flag must
        // not change geometry or add parts.
        for coat in [0u8, 3, 6] {
            for markings in [0u8, 2] {
                for armor in [0u8, 2] {
                    assert_eq!(
                        horse_coat_model(coat, markings, true, armor),
                        horse_coat_model(coat, markings, false, armor),
                        "saddled must be visual no-op (coat {coat} markings {markings} armor {armor})"
                    );
                }
            }
        }
        assert!(horse_coat_model(1, 4, true, 3)
            .iter()
            .all(|p| !p.texture.contains("saddle")));
    }

    #[test]
    fn wolf_texture_swap_and_collar_by_state() {
        // Model-fn state → texture mapping (spec §9.2).
        assert_eq!(wolf_texture(false, false), TEX_WOLF);
        assert_eq!(wolf_texture(true, false), TEX_WOLF_TAME);
        assert_eq!(wolf_texture(false, true), TEX_WOLF_ANGRY);
        assert_eq!(wolf_texture(true, true), TEX_WOLF_ANGRY, "angry wins");
        // Every core box carries the state texture.
        for (tamed, angry, tex) in [
            (false, false, TEX_WOLF),
            (true, false, TEX_WOLF_TAME),
            (false, true, TEX_WOLF_ANGRY),
            (true, true, TEX_WOLF_ANGRY),
        ] {
            let parts = wolf_model(tamed, angry, false, 1.0);
            for p in parts.iter().filter(|p| p.id != PART_COLLAR) {
                assert_eq!(p.texture, tex, "tamed={tamed} angry={angry} part {}", p.id);
            }
            // Same geometry in every state (texture swap only): the
            // sitting/tail-rotation aside, dims/offsets identical.
            let wild = wolf_model(false, false, false, 1.0);
            assert_eq!(parts.len(), wild.len() + usize::from(tamed));
        }
        // Collar overlay present iff tamed, mane-box duplicate at
        // layer>=2 on the collar texture at tex (28,0).
        let wild = wolf_model(false, false, false, 1.0);
        assert!(only(&wild, PART_COLLAR).is_empty());
        assert_eq!(wild.len(), 9, "head+snout+mane+body+tail+4 legs");
        let tamed = wolf_model(true, false, false, 1.0);
        let collars = only(&tamed, PART_COLLAR);
        assert_eq!(collars.len(), 1);
        let mane = only(&tamed, PART_MANE)[0];
        let collar = collars[0];
        assert_eq!(collar.layer, 2);
        assert_eq!(collar.texture, TEX_WOLF_COLLAR);
        assert_eq!(collar.tex_offset, [28, 0]);
        assert_eq!(collar.size, mane.size);
        assert_eq!(collar.offset, mane.offset);
        assert_eq!(collar.pivot, mane.pivot);
        assert_eq!(collar.rotation, mane.rotation);
    }

    #[test]
    fn wolf_sit_pose_vertex_check() {
        let parts = wolf_model(true, false, true, 1.0);
        let standing = wolf_model(true, false, false, 1.0);
        let idx = |ps: &[PartBox], id: u8| ps.iter().position(|p| p.id == id).unwrap();
        let sit_pose = wolf_pose(0.0, 0.0, 0.0, 0, false, true, 1.0, 1.0);
        assert_eq!(sit_pose.body_pitch, WOLF_SIT_BODY_PITCH);
        assert_eq!(sit_pose.leg_swing[2], WOLF_SIT_HIND_FOLD);
        assert_eq!(sit_pose.leg_swing[3], WOLF_SIT_HIND_FOLD);
        assert_eq!(sit_pose.leg_swing[0], 0.0);
        assert_eq!(sit_pose.leg_swing[1], 0.0);
        assert_eq!(sit_pose.head_pitch, WOLF_SIT_HEAD_COMP);
        let m_sit = build64(&parts, &sit_pose);
        let m_stand = build64(
            &standing,
            &wolf_pose(0.0, 0.0, 0.0, 0, false, false, 1.0, 1.0),
        );
        // Body front (max local z = chest face) rises under the sit
        // body_pitch: same vertex index, strictly higher y.
        let bi = idx(&parts, PART_BODY);
        let s_slice = &m_sit.vertices[bi * 24..bi * 24 + 24];
        let t_slice = &m_stand.vertices[bi * 24..bi * 24 + 24];
        let front = t_slice
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.pos[2].partial_cmp(&b.1.pos[2]).unwrap())
            .unwrap()
            .0;
        assert!(
            s_slice[front].pos[1] > t_slice[front].pos[1] + 0.02,
            "sitting must raise the chest: stand {:?} sit {:?} (blocks)",
            t_slice[front].pos,
            s_slice[front].pos
        );
        // Hind legs fold: BL verts move substantially vs standing.
        let li = idx(&parts, PART_LEG_BL);
        let mut moved = false;
        for k in 0..24 {
            let a = m_sit.vertices[li * 24 + k].pos;
            let b = m_stand.vertices[li * 24 + k].pos;
            if (a[0] - b[0]).abs() > 1e-4
                || (a[1] - b[1]).abs() > 1e-4
                || (a[2] - b[2]).abs() > 1e-4
            {
                moved = true;
            }
        }
        assert!(moved, "sitting hind-leg fold must move BL vertices");
        // Front legs stay planted (swing 0 in sit pose, same model
        // rotations): FL verts identical between sit/stand meshes
        // except for the shared body_pitch — they rotate about the
        // body pivot, so compare sit-vs-sit at different walk phases
        // instead: gait must not move front legs while sitting.
        let m_sit2 = build64(
            &parts,
            &wolf_pose(
                core::f64::consts::FRAC_PI_2,
                0.0,
                0.0,
                0,
                false,
                true,
                1.0,
                1.0,
            ),
        );
        assert_eq!(m_sit.vertices, m_sit2.vertices, "sitting suppresses gait");
        // Sitting tail droop is model-side: sitting tail verts differ
        // from standing at equal pose.
        let ti = idx(&parts, PART_TAIL);
        assert_ne!(
            &m_sit.vertices[ti * 24..ti * 24 + 24],
            &m_stand.vertices[ti * 24..ti * 24 + 24],
            "sitting tail base rotation must move tail verts"
        );
    }

    #[test]
    fn tail_wag_rotates_only_tail() {
        // Builder: tail_wag = Ry about the tail's own pivot; other
        // parts unchanged.
        let parts = wolf_model(false, false, false, 1.0);
        let ti = parts.iter().position(|p| p.id == PART_TAIL).unwrap();
        let hi = parts.iter().position(|p| p.id == PART_HEAD).unwrap();
        let p0 = PartPose::default();
        let p1 = PartPose {
            tail_wag: 0.5,
            ..PartPose::default()
        };
        let m0 = build64(&parts, &p0);
        let m1 = build64(&parts, &p1);
        assert_eq!(
            &m0.vertices[hi * 24..hi * 24 + 24],
            &m1.vertices[hi * 24..hi * 24 + 24],
            "head must not move under tail_wag"
        );
        assert_ne!(
            &m0.vertices[ti * 24..ti * 24 + 24],
            &m1.vertices[ti * 24..ti * 24 + 24],
            "tail must rotate under tail_wag"
        );
        // Wag scalar helpers: eager while following, still sitting.
        assert_eq!(wolf_tail_wag(10, true, true, 1.0), 0.0);
        assert!(wolf_tail_wag(10, true, false, 1.0).abs() > 0.1);
        assert!(wolf_tail_wag(10, false, false, 1.0).abs() <= 0.06 + 1e-6);
        assert!((horse_tail_wag(0)).abs() < 1e-6);
        assert!(horse_tail_wag(13).abs() > 0.2, "sin(13*0.12)*0.25");
        assert!(ocelot_tail_wag(5, true).abs() <= 0.12 + 1e-6);
        assert!(ocelot_tail_wag(5, false).abs() <= 0.04 + 1e-6);
    }

    #[test]
    fn cat_texture_morph_by_state() {
        assert_eq!(cat_texture(false, 0), TEX_OCELOT);
        assert_eq!(cat_texture(false, 2), TEX_OCELOT, "wild ignores variant");
        assert_eq!(cat_texture(true, 0), "entity/cat/black");
        assert_eq!(cat_texture(true, 1), "entity/cat/red");
        assert_eq!(cat_texture(true, 2), "entity/cat/siamese");
        assert_eq!(cat_texture(true, 3), "entity/cat/black", "wraps mod 3");
        // One geometry: same dims/offsets in every skin.
        let wild = ocelot_model(false, 0);
        assert_eq!(wild.len(), 9, "head+2 ears+body+tail+4 legs");
        for v in 0..3u8 {
            let tame = ocelot_model(true, v);
            assert_eq!(tame.len(), wild.len());
            for (a, b) in wild.iter().zip(&tame) {
                assert_eq!(a.id, b.id);
                assert_eq!(a.size, b.size);
                assert_eq!(a.tex_offset, b.tex_offset);
                assert_eq!(b.texture, CAT_MORPH_TEXTURES[v as usize]);
            }
        }
        assert!(wild.iter().all(|p| p.texture == TEX_OCELOT && p.layer == 0));
    }

    #[test]
    fn horse_pose_gait_graze_and_wag() {
        let p = horse_pose(core::f64::consts::FRAC_PI_2, 0.1, 0.2, 0.85, 0, 1.0);
        assert!((p.leg_swing[0] - 0.65).abs() < 1e-5, "FL {p:?}");
        assert_eq!(p.leg_swing[0], p.leg_swing[3], "diagonal FL==BR");
        assert_eq!(p.leg_swing[1], p.leg_swing[2], "diagonal FR==BL");
        assert_eq!(p.graze_pitch, 0.85);
        assert_eq!(p.body_pitch, 0.0);
        // Graze pitches the head front down (vertex check, head slice).
        let parts = horse_coat_model(1, 0, false, 0);
        let hi = parts.iter().position(|p| p.id == PART_HEAD).unwrap();
        let neutral = build128(&parts, &horse_pose(0.0, 0.0, 0.0, 0.0, 0, 1.0));
        let grazed = build128(&parts, &horse_pose(0.0, 0.0, 0.0, 0.85, 0, 1.0));
        let n_head = &neutral.vertices[hi * 24..hi * 24 + 24];
        let g_head = &grazed.vertices[hi * 24..hi * 24 + 24];
        assert!(
            g_head.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max)
                < n_head.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max)
                || g_head != n_head,
            "graze must move head verts"
        );
        assert_ne!(neutral.vertices, grazed.vertices);
        // Wolf standing pose = plain quadruped gait (no sit fields).
        let wp = wolf_pose(
            core::f64::consts::FRAC_PI_2,
            0.0,
            0.0,
            3,
            false,
            false,
            1.0,
            1.0,
        );
        assert_eq!(wp.body_pitch, 0.0);
        assert!((wp.leg_swing[0] - 0.65).abs() < 1e-5);
        // Baby scale passes through.
        assert_eq!(
            wolf_pose(0.0, 0.0, 0.0, 0, false, false, 1.0, 0.5).scale,
            0.5
        );
        assert_eq!(ocelot_pose(0.0, 0.0, 0.0, 0, false, 1.0).scale, 1.0);
        let _ = bbox_px(&neutral); // bbox helper exercised
    }

    #[test]
    fn w6_arbiter_zero_pose_extents_pinned() {
        // W6 §9.5/§11.3b characterization: zero-pose (default
        // PartPose, scale 1) projected extents in model px for the
        // bare adult horse/wolf/ocelot. W6 outcome was doc-only
        // (before == after); W7 I3 then shipped offset/pivot-only
        // horse moves (tail Rx +0.2, mane +3px y, head-group +3px z
        // — derivation in the module W7 section), so the horse rows
        // below are the W7 *after* extents and the wolf/ocelot rows
        // are unchanged. Extents are (min, max) per axis from the
        // built meshes; front aspect = width/height, side aspect =
        // depth/height. Values execution-pinned below.
        let extents = |mesh: &crate::Mesh| -> ([f32; 3], [f32; 3]) { bbox_px(mesh) };
        let horse = build128(&horse_coat_model(1, 0, false, 0), &PartPose::default());
        let wolf = build64(&wolf_model(false, false, false, 1.0), &PartPose::default());
        let ocelot = build64(&ocelot_model(false, 0), &PartPose::default());
        let (h_min, h_max) = extents(&horse);
        let (w_min, w_max) = extents(&wolf);
        let (o_min, o_max) = extents(&ocelot);
        // Sanity invariants that must hold regardless of the pinned
        // numbers: ground contact at y=0, positive extents, horse
        // strictly the largest silhouette.
        for (name, mn, mx) in [
            ("horse", h_min, h_max),
            ("wolf", w_min, w_max),
            ("ocelot", o_min, o_max),
        ] {
            assert_eq!(mn[1], 0.0, "{name} feet must touch y=0");
            assert!(
                mx[0] > mn[0] && mx[1] > mn[1] && mx[2] > mn[2],
                "{name} positive extents"
            );
        }
        assert!(h_max[1] > w_max[1] && h_max[1] > o_max[1]);
        // Execution-pinned zero-pose extents (model px, tolerance
        // 0.01 for rotated-part float dust). Horse before/after
        // (W7 I3, module docs): 20x36x39.84 front .556 / side 1.107
        // → 20x39x43.52 front .513 (within the ±15% tripwire vs the
        // RECALL-LOW .45 row) / side 1.116 (still OPEN-KD vs 1.50 —
        // unreachable at the HIGH-pinned body depth). Wolf/ocelot
        // rows unchanged since W6.
        let close = |got: f32, want: f32, what: &str| {
            assert!((got - want).abs() <= 0.01, "{what}: got {got}, want {want}");
        };
        close(h_min[0], -10.0, "horse min x");
        close(h_max[0], 10.0, "horse max x");
        close(h_max[1], 39.0, "horse max y (mane top, W7 +3px y)");
        close(
            h_min[2],
            -15.517011,
            "horse min z (tail ribbon, W7 Rx 0.55)",
        );
        close(h_max[2], 28.0, "horse max z (muzzle front, W7 +3px z)");
        close(w_min[0], -6.5, "wolf min x (tail ribbon width)");
        close(w_max[0], 6.5, "wolf max x");
        close(w_min[1], 0.0, "wolf min y");
        close(w_max[1], 17.790163, "wolf max y (raised tail tip)");
        close(w_min[2], -8.928547, "wolf min z");
        close(w_max[2], 12.0, "wolf max z (snout front)");
        close(o_min[0], -5.0, "ocelot min x");
        close(o_max[0], 5.0, "ocelot max x");
        close(o_max[1], 19.0, "ocelot max y (ear tips)");
        close(o_min[2], -9.648548, "ocelot min z (curled tail)");
        close(o_max[2], 10.0, "ocelot max z (head front)");
    }
}
