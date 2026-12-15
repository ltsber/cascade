# Wave 5 — R3 independent audit: I5 rabbit/squid/bat + I6 horse/wolf/ocelot

Reviewer: R3 (spec `docs/waves/wave-05-spec.md` §R3/§I5/§I6/§8/§9).
Mode: read-only code audit; only this verdict file written. No commit.
All cargo runs: `CARGO_BUILD_JOBS=2 TMPDIR=/home/ltsber/.cache/mc189-tmp … --offline`.

## Execution evidence

| Command | Result |
|---|---|
| `cargo test -p mc189-render --offline -- model_rabbit_squid_bat model_horse_wolf_ocelot` | **19 passed, 0 failed** (9 I5 + 10 I6 in-module tests; 79 filtered out in render lib) |
| `cargo test -p mc189-sim --offline -- animal_rabbit_squid_bat animal_horse_wolf_ocelot` | **9 passed, 0 failed** (4 I5 + 5 I6; 210 filtered out in sim lib) |
| `cargo test -p mc189-render --offline -- pig_saddle_overlay_is_body_box_layer2` | **1 passed** |
| `cargo test -p mc189-sim --offline -- try_shear_item_gates_on_shears` | **1 passed** |
| `cargo clippy -p mc189-render -p mc189-sim --offline --all-targets -- -D warnings` | **clean, exit 0** |

Independent PIL spot-checks below were re-run by R3 against
`local-assets/vanilla-1.8.9/assets/minecraft/textures/entity/` (runtime-only, F1;
nothing quoted here embeds pixels). Face rects use the §4 unfold
`[top,bottom,west,north,east,south] = [(u+dz,v,dx,dz),(u+dz+dx,v,dx,dz),
(u,v+dz,dz,dy),(u+dz,v+dz,dx,dy),(u+dz+dx,v+dz,dz,dy),(u+2dz+dx,v+dz,dx,dy)]`.

---

# A. I5 — rabbit / squid / bat (+ pig_saddle / shear edits)

Files: `crates/mc189-render/src/model_rabbit_squid_bat.rs`,
`crates/mc189-sim/src/animal_rabbit_squid_bat.rs`,
`model_pig_sheep.rs` §8.4, `animal_pig_sheep.rs` §8.4.

## A1. Rabbit: one geometry / 8 skins; part table vs pixels — **PASS-WITH-EXCEPTION (minor doc arithmetic)**

**One-geometry claim — verified true.** PIL (brown + 7 others):
all 8 skins are 64×32, 898 opaque px each, and alpha-byte-identical
(SHA-256 of alpha channel prefix `369d2f4a3536a694` for every skin).
So `rabbit_model(variant)` differing only by texture name is sound.
Code: `RABBIT_TEXTURES[8]` (`model_rabbit_squid_bat.rs:140-149`),
`rabbit_texture_name` falls back to brown out of range (`:153-158`,
never caerbannog). Test `rabbit_one_geometry_all_skin_variants`
asserts id/offset/size/tex_offset/pivot/rotation/mirror/layer equal
across variants 0..7, only `texture` differs. Passes.

**Spot-checked parts (R3 PIL, `rabbit/brown.png`) — dims match doc table exactly:**

| Part (size, tex off) | R3 face occupancy | Doc claim |
|---|---|---|
| Body (6,5,10)@(0,0) | top 60/60, bottom 60/60, west 50/50, north 30/30, east 50/50, south 30/30 — all 100% | HIGH, all faces 100% ✓ |
| Head (5,4,5)@(32,0) | 25/25, 25/25, 20/20 ×4 — all 100% | HIGH, all faces 100% ✓ |
| Ear (5,5,1)@(52,0) | top 4/5 (80%), bottom 4/5 (80%), west 5/5, north 25/25, east 5/5, south 25/25 | HIGH dims, end faces 80% ✓ |
| Tail (3,3,2)@(52,6) (extra check) | all faces 100% (6/6, 6/6, 6/6, 9/9, 6/6, 9/9) | HIGH, 100% ✓ |

Part count: 13 boxes (body, head, 2 ears, tail, 2 front legs,
2 shin + 2 haunch + 2 foot sharing hip pivots `[±3.5,5,0.5]`).
Deviation from spec §8.1 candidate is documented in-module
(`:50-56`): hind leg = 3 boxes/side on `PART_LEG_BL/BR`, identities
MED / placements LOW, dims HIGH. Honest labelling; no RECALL dressed
as CONFIRMED. Placements globally labelled LOW (`:76-84`).

**Finding R3-A1 (LOW, documentation arithmetic):** module doc claims
"tiling covers 864/898 px … 34 opaque px in no unfold" (`:35-36,48`).
R3 union-of-face-rects recount over the 11 unique unfolds gives
**854/898 covered, 44 uncovered** (no inter-unfold overlap texels).
Breakdown of the 44: rows 9–10 cols 32–35 = 6 px (as documented),
row 31 strip = 28 px (as documented), **plus 10 px the doc omits**:
row 15 cols {21,24,35,38}, row 20 cols {16,43}, row 24 cols
{15,18,33,36} — the bounding-box corners of the shin/haunch/foot
unfolds, which lie in none of their face rects. The doc's 864 appears
to sum bounding-rect areas (854 + 2×2 shin + 2 haunch + 2×2 foot = 864).
The omitted-remnant conclusion (LOW, W6 arbiter) is unchanged; the
numbers 864/34 should be corrected to 854/44.

Verdict A1: **PASS-WITH-EXCEPTION** — geometry, dims and alpha-identity
verified; coverage arithmetic in the doc table is off by 10 px.

## A2. Squid: mantle + 8 tentacles, ring pivots, swing slots — **PASS**

- Parts: `squid_model()` = 1 mantle (12,16,12)@(0,0) + 8 tentacles
  (2,18,2)@(48,0) shared unfold, ids `PART_TENTACLE_0..7` = 20..27
  (`model_rabbit_squid_bat.rs:374-405`; `PART_TENTACLES` array `:98-107`).
  Test `squid_mantle_and_eight_tentacles` pins count 9, id set exactly
  `{PART_BODY} ∪ PART_TENTACLES` (no eye boxes — eyes painted).
- Ring: pivot `[4·sin(i·π/4), 18, 4·cos(i·π/4)]` — radius-4 ring at
  mantle bottom y=18, base rotation `[0.25, π+θ, 0]`. Test asserts
  `pivot_x²+pivot_z² = 16`, distinct pivots (8 unique). ✓
- Swing slots: builder `leg_index` maps tentacle `id → (id−20)%4`
  (staggered pairs 0/4, 1/5, 2/6, 3/7; `model.rs:365-370`); pose
  `squid_pose` sets slots `sin(tick·0.25 + slot·π/2)·0.35` per spec §8.2.
  Test `squid_pose_tentacle_slots_and_body_pitch` pins tick-0 slots
  `[0, 0.35, ~0, −0.35]`, `squid_body_pitch = clamp(−vel_y·2, −0.4, 0.4)`
  incl. NaN→0, and vertex-level tentacle motion with static mantle. ✓
- Pixels (R3): `squid.png` 64×32, 1208 opaque; mantle faces all 100%,
  tentacle faces all 100%; union coverage **1208/1208 exactly** —
  matches doc "mantle 1056px + one shared tentacle unfold 152px =
  1208/1208" (`:58-59`). Cleanest derivation in I5.

Verdict A2: **PASS** (no exceptions).

## A3. Bat: 64×64, wing parts, hang pose via `body_pitch = π` — **PASS**

- Texture: `bat.png` is **64×64** (R3 PIL: 833 opaque px, alpha bbox
  x0–52 y0–40 inclusive), not 64×32. `BAT_PARAMS.tex_w/tex_h = 64/64`
  (`animals.rs:666-667`); `TEX_BAT = "entity/bat"`; `bat_model()`
  returns 6 boxes: body (6,12,6)@(0,16), head (6,6,6)@(0,0),
  ears ×2 (3,4,1)@(24,0), wings ×2 `PART_WING_LEFT/RIGHT`
  (4,11,1)@(43,1) shared — no leg boxes, per spec §8.3 alpha reading.
- Pixels (R3): head and body faces all 100%; wing top 4/4, west 11/11,
  north 44/44, east 11/11, **south 42/44 (95.5%), bottom 0/4** — matches
  doc "south 95%, bottom 0% (unpainted membrane underside)" (`:73`).
  Union coverage 726/833, uncovered **107 px — exactly the doc's
  remnant figure** (`:74`). Honest MED-HIGH wing row.
- Hang pose: `bat_body_pitch(hanging) = π if hanging else 0`
  (`:584-590`); `bat_pose` sets `body_pitch` from it and
  `wing_roll = hanging ? 0 : sin(tick·0.9)·0.8` (`:596-608`), the spec
  §8.3 formulas verbatim. **Builder applies it**: `pose_point`
  applies `Rx(body_pitch)` about the (first) `PART_BODY` pivot after
  the part-local stage, skipped only at exactly 0 (`model.rs:420-428`,
  pivot selection `:580-586`); directions get the same Rx
  (`model.rs:656-662`). Test `bat_hang_pose_inversion` proves it at
  vertex level: head span y 11..17px flying → 3..9px hanging about the
  10px body pivot, head entirely below pivot. `bat_wing_flap_*` proves
  wings-only motion under roll. ✓

Verdict A3: **PASS** (no exceptions).

## A4. pig_saddle layer-2 geometry; `try_shear_item` gate; wool-regrow re-export — **PASS**

- `pig_saddle_parts()` (`model_pig_sheep.rs:324-334`) finds the
  `PART_BODY` box in `pig_model()` and clones it with only
  `layer=2`, `texture="entity/pig/pig_saddle"` changed — geometry
  equality by construction. Test `pig_saddle_overlay_is_body_box_layer2`
  asserts offset/size/tex_offset/pivot/rotation equal to the core body
  and built vertex positions identical (24 verts). Builder rule
  `layer==1` grows, `layer>=2` does not (`model.rs:619-622`). ✓
  Pixel mapping claim also spot-checked: `pig_saddle.png` 64×32,
  106 opaque px, bbox x28–63 y20–28, all 106 inside the body unfold
  (28,8,36×24) — R3 count 106/106 inside. Emitted (not omitted+KD),
  consistent with §8.4's "unfold-mapped, else omit".
- `try_shear_item(state, item)` (`animal_pig_sheep.rs:98-104`):
  delegates to `shear()` iff `item == Some(ITEM_SHEARS)`,
  `ITEM_SHEARS = 359` (`:86`); `shear()` itself gates
  `kind == Sheep && !sheared` (`:73-83`). Test
  `try_shear_item_gates_on_shears` covers wrong item / empty hand /
  pig+shears / sheep+shears / repeat — all correct, sets `sheared` +
  `pending_shear`. ✓
- `pub use crate::animals::WOOL_REGROW_TICKS;` (`:91`), canonical
  `WOOL_REGROW_TICKS = 6000` (`animals.rs:111`); test pins 6000. ✓

Verdict A4: **PASS** (no exceptions).

## A5. Params canonical equality; scheduler counts rabbit 11 / squid 2 / bat 2 — **PASS**

- Single home (F8): `animal_rabbit_squid_bat.rs` re-exports
  `RABBIT_PARAMS/SQUID_PARAMS/BAT_PARAMS` from `crate::animals`
  (`:22-23`) — no duplicate consts. Canonical values read in
  `animals.rs:397-419` (rabbit), `:619-641` (squid, mover Squid),
  `:646-668` (bat, mover Flight, tex 64×64).
- Test `species_sizes_match_mob_table_and_canonical` pins spawn ids
  101/94/65, sizes vs frozen `mob_size`, health 3/10/6, walk/panic,
  tempt/breed foods `391,396,37` / `391,396`, and `Kind::params()`
  routing. ✓
- Schedulers are thin delegations to the I4 factory
  (`rabbit_scheduler/squid_scheduler/bat_scheduler`, `:144-205` →
  `species_scheduler(&…_PARAMS)`). Test `scheduler_shapes_pinned`
  asserts goals.len() **11 / 2 / 2**, matching §7.2 rows
  (rabbit: Swim, Panic, MateNear, Tempt×3, FollowParent, HopMove,
  IdleLook, WatchClosest, Graze). Executed green above. ✓

Verdict A5: **PASS** (no exceptions).

## I5 overall — **PASS-WITH-EXCEPTIONS**

All functional claims verified by code read, R3 PIL recount, and green
tests (render 9 I5 tests included in the 19). Sole exception is
documentation arithmetic (R3-A1: 854/44, not 864/34); it does not
affect any emitted geometry, dims, or texture choice. Squid and bat
derivation tables recount **exactly** (1208/1208; 107 remnant px).

---

# B. I6 — horse family / wolf / ocelot

Files: `crates/mc189-render/src/model_horse_wolf_ocelot.rs`,
`crates/mc189-sim/src/animal_horse_wolf_ocelot.rs`.

## B1. Horse geometry confidence honesty; markings/armor layer-2; saddle no-op — **PASS-WITH-EXCEPTION (minor doc claim)**

**Confidence labelling — honest overall.** The module table
(`model_horse_wolf_ocelot.rs:50-73`) labels horse rows MED /
LOW-MED / MED-HIGH, explicitly "several horse rows are MED/LOW …
Wave-6 screenshot-compare is the pixel arbiter" (`:21-24`), placements
LOW (`:75-81`). No horse part is dressed HIGH. R3 spot-checks:

| Check | R3 measurement | Doc claim |
|---|---|---|
| Mane (4,12,4)@(58,4) faces | top/bottom/west/north/east 100%, **south 0/48** | "all faces 100% except south 0%" (`:55`) ✓ MED-HIGH fair |
| Body (20,28,12)@(2,28) faces | top 82.9%, bottom 75.8%, west 92.0%, north 89.1%, east 94.6%, south 75.9% | "top 83% bottom 76% west 92% north 89% east 95% south 76%" (`:57`) ✓ exact |
| Legs (8,12,8)@(16,34) faces | top/bottom/north/east 100%, west 53.1%, south 72.9% | "west 53% / south 73%" (`:58`) ✓ exact |
| Donkey/mule vs brown alpha diff | 276 px both (and donkey≡mule alpha) | "differ by 276 alpha px" (`:29`) ✓ |
| Zombie / skeleton vs brown diff | 228 / 1968 px (symmetric diff) | "228" / "1968" (`:30-31`) ✓ |
| Markings 514/580/399/1296, armor 1639/1615/1605 | exact opaque counts; **0 px outside coat alpha** for all 7 overlays | "strict subset of coat alpha (0 px outside)" (`:32-34`) ✓ |

**Finding R3-B1 (LOW, documentation):** "All 7 horse coats are
alpha-identical (4620 opaque px)" (`:27-28`) is **false for chestnut**:
`horse_chestnut.png` has 4627 opaque px, differing from brown by
exactly 7 px at row 68, cols {2,3,4,51,52,53,54} (the other six coats
are mutually alpha-identical at 4620). Row 68 sits one pixel below the
claimed body unfold (rows 28–67), so no emitted part samples those
texels and the one-geometry decision is unaffected (α-difference
0.15%, outside every claimed unfold). But the sentence as written
overstates a "HIGH" cross-cutting measurement — the spec itself only
claimed "4620 (brown/black sampled)" (§1.3). Correct to "6 of 7 coats
alpha-identical; chestnut +7px at row 68, outside all unfolds".
Related wording nit: "`horse/` holds 18 files" (`:36`, echoed `:231`)
is 15 top-level PNGs + 3 under `horse/armor/` = 18 recursive; there is
no saddle file either way, so the state-only conclusion stands.

**Markings/armor layer-2 no-growth — verified.** `horse_model`
duplicates every core box for markings and body/head/snout boxes for
armor as `o.layer=2; o.texture=…` clones (`:386-406`). Builder grows
only `layer==1` (`model.rs:619-622`). Test
`markings_armor_overlay_layer_semantics` builds core-only vs
markings-overlay-only meshes and asserts **identical vertex
positions** for all 12 overlays; armor tiers 1/2/3 → iron/gold/diamond
textures and the 4-box armor subset (body, head×2, snout; legs bare)
are pinned. Nit: armor's geometry==core is proven by the same clone
code path + builder rule rather than a separate armor vertex assert —
sufficient, but the markings vertex test is the only mesh-level proof.

**Saddle no-op pin — true by construction, sampled in test.**
`horse_model` does `let _ = saddled;` (`:240`) and never branches on
it; there is no saddle texture on disk (verified above). Test
`saddle_is_state_only_no_parts` assert
`saddled == unsaddled` part vectors over coats {0,3,6} × markings
{0,2} × armor {0,2} (12 combos) plus "no texture contains saddle".
The doc phrase "a test pins saddled == unsaddled geometry" (`:37-38`)
is accurate for the sample; universality over all 7×5×4 combos follows
from the flag being ignored, not from exhaustive test enumeration.
All five family wrappers (coat/donkey/mule/skeleton/zombie,
`:411-433`) route through the same function.

Verdict B1: **PASS-WITH-EXCEPTION** — geometry choices and occupancy
numbers recount exactly (mane/body/legs/diffs/subsets); the
alpha-identical sentence needs the chestnut correction above.

## B2. Wolf: collar rect (28,0) 26px; texture swap; sit pose; tail droop — **PASS**

- **Collar 26px — verified exactly.** R3 PIL: `wolf_collar.png`
  64×32, **26 opaque px**, x28–35 y0–6 (full rows 0/6 cols28–35,
  edge cols 28/35 rows1–5). Wild (941px) vs tame (915px) alpha diff
  is precisely those 26 px — i.e. tame texture is transparent exactly
  where the collar paints. Wild vs angry alpha diff = 0 (colour-only),
  matching docs `:39-45`.
- **Rect/mapping:** collar part = mane box clone at tex **(28,0)**,
  size (7,6,1), `layer=2`, id `PART_COLLAR`, emitted iff `tamed`
  (`:497-507,601-607`). R3: wolf mane faces at (28,0) all 100%;
  collar's 26px lie inside its unfold cols28–43 rows0–6. Test
  `wolf_texture_swap_and_collar_by_state` pins tex_offset [28,0],
  size/offset/pivot/rotation == mane. ✓
- **Texture swap param:** `wolf_texture(tamed, angry)` — angry wins
  over tamed over wild (`:194-202`); `wolf_model` applies the chosen
  texture to every core box (collar overlay independent, present
  whenever tamed). Test covers all 4 state combos. ✓
- **Sit pose:** `wolf_pose` sitting branch (`:647-651`): `body_pitch
  = WOLF_SIT_BODY_PITCH = −0.45`, `leg_swing[2..3] = WOLF_SIT_HIND_FOLD
  = −1.9`, front legs 0, `head_pitch += 0.45` compensation; gait
  suppressed (test: sitting mesh identical across walk phases, chest
  vertex rises, BL verts move, tail verts differ). ✓
- **Tail droop by health:** model-side `tail_rx = sitting ?
  −1.0 + 0.6·clamp(health_frac,0,1) : 0.5` (`:491-496`; non-finite → hf
  1.0) — healthiest sitting wolf −0.4 rad, weakest −1.0 rad; labelled
  LOW in code. Wag (`wolf_tail_wag`) is 0 while sitting, health-scaled
  while following, per spec §9.2's render-side behaviour. ✓

Verdict B2: **PASS** (no exceptions).

## B3. Ocelot morphs share geometry; no-snout omission documented — **PASS**

- **Alpha-identical morphs — verified.** R3 PIL: `cat/{ocelot,black,
  red,siamese}.png` each 64×32, **776 opaque px**, alpha hashes all
  identical (`af9b083f3881f557`). One-geometry claim true.
- **Code/test:** `ocelot_model(tamed, variant)` builds one 9-box table
  (head, 2 ears, body, tail, 4 legs) with texture from
  `cat_texture`: wild ignores variant; tamed wraps `variant % 3` →
  black/red/siamese (`:206-212,664-769`). Test `cat_texture_morph_by_state`
  pins texture mapping incl. mod-3 wrap and equal id/size/tex_offset
  across skins. (Offset/pivot/rotation equality is by single
  construction with only `tex` varying, not separately asserted.)
- **No-snout:** documented twice — module table "Ocelot snout — none —
  LOW (absence) … muzzle painted on head box" (`:73`) and fn doc
  (`:661`). R3 spot-check consistent: head faces top/west/north/east
  100%, bottom 0%, south 88% (doc's exact figures); body faces all
  100%; FR/BR leg rect (8,16) opaque only to row 20, cols8–15 rows
  21–23 transparent while cols0–7 remain opaque — exactly the doc's
  LOW leg anomaly (`:72`). `PART_SNOUT` exists in `model.rs` and is
  used by wolf/horse, but ocelot emits none. Honest omission. ✓

Verdict B3: **PASS** (no exceptions).

## B4. Sim helpers: tame curves, draw counts, HorseStats, heal/armor tables — **PASS-WITH-EXCEPTION (minor test-pin strength)**

- **Horse tame chance:** `horse_tame_chance(a) =
  (HORSE_PARAMS.tame_chance + 0.05·a).min(0.85)` (`:249-251`) with
  canonical base `HORSE_TAME_BASE_CHANCE = 0.25` (`animals.rs:393,440`)
  ⇒ `min(0.85, 0.25 + 0.05a)` exactly per §9.3; cap reached at a=12.
  Test pins a ∈ {0,1,11,12,1000}. ✓
- **Draw counts (API-level, as coded):** `roll_horse_tame` = one
  `next_float()` (`:256-258`); `roll_tame` = one `next_float()`
  (`:263-265`); `roll_cat_morph` = one `next_int_bound(3)` (`:271-273`).
  All three are documented mirrors of the bridge `interact` rolls
  (§6.3) on the world's single stream (`:12-17`) — the actual bridge
  wiring is I3/R2 scope; these helpers are used only within this file
  and its tests (grep-verified), which the module docs state openly.
- **HorseStats::roll draw order + ranges — code-verified:**
  speed `0.7+0.6·f₁`, jump `0.4+0.6·f₂`, health `15+15·f₃`, three
  successive `next_float()` in that order (`:298-307`) ⇒ ranges
  [0.7,1.3), [0.4,1.0), [15,30) (doc inclusive notation; `f<1`).
  Test `horse_stats_ranges_and_determinism` (seed 2024 ×200) pins
  determinism, per-stat ranges, variance, seed-1≠seed-2.
  **Nit (R3-B4):** that seeded test asserts *no golden values*, so it
  would not catch afuture draw-order permutation — order is verified
  here by code read, not by the test. Same style nit in
  `horse_tame_chance_curve_and_seeded_rolls`: seed 42 tames within
  40 tries and re-runs deterministically, but the exact try count is
  captured in a variable rather than pinned. Neither weakens the
  shipped formulas; both are test-strength notes for the integrator.
  `HorseStats` being an unwired standalone helper is already flagged
  in-module as a noted deviation (`:19-24`); ranges labelled RECALL.
- **Heal tables — verified against §3.5:** `HORSE_HEAL_FOODS =
  [(296,1),(353,2),(260,3),(396,4),(322,10)]` (`animals.rs:390`),
  shared by horse/donkey/mule; wolf table
  `363→2, 319→2, 365→1, 412→1, 367→1, 364/320/366/424/413→4`
  (`animals.rs:568-579`); ocelot `349→1, 460→1`. Test
  `reexported_params_match_canonical_and_mob_table` pins horse heal
  array exhaustively, wolf `heal_for(364)=4 / (389)=None`, ocelot
  sneak flag and foods, undead tame exclusions. ✓
- **Armor tiers:** item ids `418 iron / 420 gold / 419 diamond`
  (`:58-63`); `armor_tier_for_item` → tiers **1 / 2 / 3** respectively
  (`:217-224`), matching render `horse_armor_texture` and §3.2/§3.5.
  Test pins all three mappings + non-armor `None`. Classification
  helpers exclude undead horse kinds from saddle/armor (§9.3 KD). ✓
- Scheduler wrappers (context): horse 9 / donkey 10 / mule 8 /
  skeleton 7 / zombie 7 / wolf 5, tamed 6 / ocelot 9, tamed 9 —
  test-asserted against the I4 factories, green. ✓

Verdict B4: **PASS-WITH-EXCEPTION** — every formula, table and tier
above recounts exactly; exception is only that the seeded tests pin
determinism+ranges rather than golden sequences/draw order.

---

# Findings register (all LOW / documentation-level; none blocks geometry)

| ID | Severity | Location | Finding | R3 evidence |
|---|---|---|---|---|
| R3-A1 | LOW (doc) | `model_rabbit_squid_bat.rs:35,48` | Rabbit coverage "864/898, 34 remnant px" should be **854/898, 44 px** (10 bounding-corner px at rows 15/20/24 omitted from remnant list) | R3 PIL face-rect union = 854; zero inter-unfold overlap |
| R3-B1 | LOW (doc) | `model_horse_wolf_ocelot.rs:27-28` | "All 7 coats alpha-identical (4620)" false for chestnut: **4627 px, +7 at row 68 cols {2,3,4,51–54}**, outside all unfolds | R3 PIL per-coat alpha hashes; other 6 coats identical |
| R3-B1b | nit (wording) | `:36,231` | "`horse/` holds 18 files" = 15 top-level + 3 in `horse/armor/` (recursive count) | R3 `os.walk` listing |
| R3-B4 | nit (test strength) | `animal_horse_wolf_ocelot.rs` tests | Seeded tests pin determinism/ranges, not golden values — draw-order permutation would pass | Test read (`:432-510`): no exact-sequence asserts |

Suggested disposition: integrator applies the two one-line doc
corrections (R3-A1, R3-B1) when convenient; no code/geometry change
indicated. Remnant/LOW rows remain W6 screenshot-arbiter territory as
the implementers labelled them.

# Overall verdicts

- **I5 (rabbit/squid/bat + pig saddle/shear): PASS-WITH-EXCEPTIONS**
  (A1 exception only; A2–A5 clean PASS). 9/9 module tests green;
  rabbit/squid/bat pixel tables recount, with squid exact 1208/1208
  and bat remnant exact 107.
- **I6 (horse/wolf/ocelot): PASS-WITH-EXCEPTIONS**
  (B1 chestnut doc claim, B4 seeded-test pin strength; B2–B3 clean
  PASS). 10/10 render + 5/5 sim module tests green; mane/body/leg
  occupancies, overlay subsets, collar 26px, cat alpha-identity, tame
  curves and heal/armor tables all recount exactly. Confidence
  labelling is honest throughout: horse rows stay MED/LOW, placements
  LOW, RECALL candidates flagged — the two exceptions above are
  small overstatements in otherwise measured tables, not guessed
  geometry.

Clippy `-D warnings` clean on both crates. No code was modified by R3.
