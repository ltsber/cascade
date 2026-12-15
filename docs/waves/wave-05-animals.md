# Wave 5 — Animals II reference / runbook (rabbit · horse family · wolf · ocelot · squid · bat)

Status: **REFERENCE compiled from spec + tree + Wave-5 verdicts, 2026-12-15.**
Counterpart to `docs/waves/wave-04-animals.md` (Wave-4 animals); this is
I8-doc's deliverable per `docs/waves/wave-05-spec.md` §11.3. Unlike the
Wave-4 doc (written before its implementers landed), every table below
transcribes **landed** tree state and flags where a verdict file corrects
the in-code doc (see §9 Mismatch Register — disagreement with code is an
R4 finding, spec §11.3).

Sources (all read this pass): canonical params
`crates/mc189-sim/src/animals.rs:397-668` (`RABBIT_PARAMS` …
`BAT_PARAMS`, single home per spec F8); schedulers
`crates/mc189-sim/src/animal_goals.rs:1303-1519`; sounds
`crates/mc189-sim/src/animal_sounds.rs:1-286`; model derivation headers
`crates/mc189-render/src/model_rabbit_squid_bat.rs:22-84` and
`crates/mc189-render/src/model_horse_wolf_ocelot.rs:13-81`, audited by
`docs/waves/wave-05-r3.md`; env hooks + showcase
`crates/mc189-game/src/play.rs:722-851,937-1090,2051-2117`; headless/live
evidence `docs/waves/wave-05-t2.md`; carried items
`docs/waves/wave-05-log.md` §3.10/§5. Breeding/interaction numbers are the
spec §3.5/§6 frozen candidates as landed (RECALL-grade where marked);
tests pin *our* table, not vanilla (spec F7/R-5).

Confidence key (spec usage): **HIGH** measured/pin-verified · **MED-HIGH /
MED** alpha-supported · **LOW** recalled/unresolved (Wave-6 arbiter) ·
**RECALL** from memory, not independently verified this pass.

---

## 1. Species table (Wave 5)

AABB width×height and spawn ids are the frozen `MOB_TABLE` sizes
(`entities.rs:453,501,507,528,540,546`) copied into the canonical
`SpeciesParams` consts (`animals.rs:397-668`) — spec §1.1 and tree agree.
Eye height = `height × 0.85` (`entities.rs:243-248`,
`with_computed_eye_height`), computed below. All W5 kinds:
`baby_scale=0.5`, `growth_ticks=24000`, `fall_clamp=0.0` (verified in
every const, `animals.rs:397-668`).

| Species | Spawn id | AABB W×H (blocks) | Eye* | Health | Tempt foods | Breed (love) foods | Heal (item→hp) | Tame | Texture(s) (runtime) | Core sounds† |
|---|---|---|---|---|---|---|---|---|---|---|
| Rabbit | 101 | 0.6 × 0.7 | 0.595 | 3 | 391, 396, 37 | 391, 396 | — | — | 64×32, 8 skins (§1.1) | `mob.rabbit.{idle,hurt,death}` |
| Horse | 100 | 1.4 × 1.6 | 1.36 | 20 | 396 | 296, 353, 260, 322, 396 | 296→1, 353→2, 260→3, 396→4, 322→10 | attempt roll §1.1 | 128×128, 7 coats (§1.1) | `mob.horse.{idle,hit,death}` |
| Donkey | 100 | 1.4 × 1.6 | 1.36 | 20 | 396, 322 | 322, 396 | as horse | as horse | 128×128 `entity/horse/donkey` | `mob.horse.donkey.{idle,hit,death}` |
| Mule | 100 | 1.4 × 1.6 | 1.36 | 20 | 396 | — (sterile) | as horse | as horse | 128×128 `entity/horse/mule` | shares plain horse (no mule keys) |
| Skeleton horse | 100 | 1.4 × 1.6 | 1.36 | 15 | — | — | — | not tameable | 128×128 `entity/horse/horse_skeleton` | `mob.horse.skeleton.{idle,hit,death}` |
| Zombie horse | 100 | 1.4 × 1.6 | 1.36 | 20 | — | — | — | not tameable | 128×128 `entity/horse/horse_zombie` | `mob.horse.zombie.{idle,hit,death}` |
| Wolf | 95 | 0.6 × 0.8 | 0.68 | 8 | — (no tempt goal) | — (wolves don't breed) | 363→2, 319→2, 365→1, 412→1, 367→1, 364/320/366/424/413→4 | bone 352, p=1/3 | 64×32 wolf/wolf_tame/wolf_angry + collar (§1.1) | `mob.wolf.bark`‡ / `hurt` / `death` |
| Ocelot | 98 | 0.6 × 0.8 | 0.68 | 10 | 349, 460 (sneak-gated) | 349, 460 (tamed only, spec §3.5) | 349→1, 460→1 | raw fish 349, p=1/3, sneaking | 64×32 cat skins (§1.1) | `mob.cat.{meow,hitt,hiss}`§ |
| Squid | 94 | 0.95 × 0.95 | 0.8075 | 10 | — | — | — | — | 64×32 `entity/squid` | **none — silent (HIGH)** |
| Bat | 65 | 0.5 × 0.9 | 0.765 | 6 | — | — | — | — | **64×64** `entity/bat` | `mob.bat.{idle,hurt,death}` |

\* Eye values are the `height×0.85` rule applied to the verified heights.
† Full Ambient/Hurt/Died + special-event mapping in §1.2
(`animal_sounds.rs` is normative; no audio playback — Wave 72 consumes,
§7). ‡ Wolf Ambient is a FALLBACK/MED row (no `mob.wolf.idle/say` key;
bark is the living sound). § Ocelot Died `mob.cat.hiss` is FALLBACK/LOW
(no `mob.cat.death` key). Key really is `mob.cat.hitt`.

Item ids (1.8.9 raw): carrot 391, golden carrot 396, dandelion 37,
wheat 296, sugar 353, apple 260, golden apple 322, bone 352, raw fish
349, raw salmon 460 (spec §3.5, HIGH). Horse heal table is the shared
living-family const `HORSE_HEAL_FOODS` (`animals.rs:389-390`); wolf heal
table `animals.rs:568-579`. Movers (`animals.rs`): rabbit/horse family/
wolf/ocelot `Land`, squid `Squid`, bat `Flight` (tex 64×64,
`animals.rs:666-667`).

Speeds are goal-native candidates (spec F7 — tests assert
direction/displacement/state, not exact vanilla speed): canonical
`walk_speed/panic_speed` — rabbit 0.20/0.45, horse family 0.22/0.35,
wolf 0.24/0.35, ocelot 0.24/0.38, squid 0.06/0.06 (mirrors SquidSwim),
bat 0.18/0.18 (mirrors BatFlutter) (`animals.rs:397-668`).

### 1.1 Variants, coats, markings, armor, states

**Rabbit skins** (`variant` 0..7, render order
`model_rabbit_squid_bat.rs:121-149`; one alpha-identical geometry,
variant selects only the texture):
0 brown, 1 white, 2 black, 3 white_splotched, 4 salt, 5 gold, 6 toast,
7 caerbannog. Out-of-range variants fall back to brown (never silently
caerbannog). Variant 7 + `entity.named` = killer bunny (§3.2).

**Horse family** (all spawn 100, distinguished by `AnimalKind`; one
geometry, texture/state parameterized): coats 0..6 =
black, brown, chestnut, creamy, darkbrown, gray, white
(`HORSE_COAT_TEXTURES`, `model_horse_wolf_ocelot.rs:126-134`; >6 clamps
to white). Markings (`markings` 0..4): 0 none, 1 white, 2 whitefield,
3 whitedots, 4 blackdots (`:169-179`) — duplicate-core-box `layer=2`
overlays. Armor tiers: 0 none, 1 iron (item 418), 2 gold (420),
3 diamond (419) (`:181-190`; item→tier pinned in sim, R3 §B4) — body/
head boxes only, legs bare. **Saddle is state-only:** no
`horse_saddle.png` exists on disk, `horse_model` accepts and ignores
`saddled` (`:240` per R3 §B1); a test pins saddled == unsaddled parts
over sampled coat/markings/armor combos. See §7.

**Horse tame (no riding in W5):** empty-hand/food attempt roll
`p = min(0.85, 0.25 + 0.05·tame_attempts)` (base 0.25,
`animals.rs:391-393`; `tame_attempts` increments per try, resets on
success; helpers in `animal_horse_wolf_ocelot.rs`, R3 §B4). Fail ⇒
`Bucked` event/outcome; success ⇒ tamed + `Tamed`. Skeleton/zombie
horses are `NotApplicable` (never tameable/saddled/armored — KD vs
vanilla quirks, spec §9.3). Player-driven riding (mount/passenger/
camera) is **deferred to Wave 39+** (spec D-b/§9.3).

**Wolf states:** one geometry; texture by state — angry wins over
tamed over wild (`wolf_texture`, `model_horse_wolf_ocelot.rs:194-202`).
Collar overlay (`PART_COLLAR`, `layer=2`, tex (28,0), 26 px — §2.5)
emitted iff tamed; `collar_color` defaults 14 (red) at spawn
(`animals.rs:957` doc). Sitting pose/tail-droop in §2.5.

**Ocelot morphs:** wild = `entity/cat/ocelot`; on tame the bridge draws
`next_int_bound(3)` → tamed morph black/red/siamese, wrapping mod 3
(`CAT_MORPH_TEXTURES`, `model_horse_wolf_ocelot.rs:161-162,206-212`;
R3 §B3). All four cat skins are alpha-identical (776 px, R3-verified).

### 1.2 Sounds mapping (condensed from `animal_sounds.rs:62-127`)

`sound_name(kind, event)` is a pure name mapper — **no playback** in
Wave 5 (I7 only logs names; Wave 72 consumes). Keys present in the
246-key 1.8.9 `sounds.json` (verified by key lookup in-module):
rabbit 4 (`mob.rabbit.{idle,hurt,hop,death}`) · horse 12
(`mob.horse.{angry,armor,breathe,death,gallop,hit,idle,jump,land,
leather,soft,wood}`) · donkey 4 · skeleton 3 · zombie 3 · **mule 0**
(no `mob.horse.mule.*`) · wolf 9 · cat 5 · bat 5 · **squid 0**.

| Species | Ambient | Hurt | Died | Tamed | Bucked | Notes |
|---|---|---|---|---|---|---|
| Rabbit | `mob.rabbit.idle` | `mob.rabbit.hurt` | `mob.rabbit.death` | — | — | all DIRECT/HIGH; `hop` key exists but no Hop event ⇒ unmapped |
| Horse | `mob.horse.idle` | `mob.horse.hit` | `mob.horse.death` | `mob.horse.idle` FALLBACK/MED | `mob.horse.angry` MED | DIRECT/HIGH core rows |
| Donkey | `mob.horse.donkey.idle` | `…donkey.hit` | `…donkey.death` | `…donkey.idle` FALLBACK/MED | `…donkey.angry` MED | own subfamily keys |
| Mule | `mob.horse.idle` | `mob.horse.hit` | `mob.horse.death` | `mob.horse.idle` | `mob.horse.angry` | all FALLBACK/MED (shares plain horse) |
| Skeleton/Zombie horse | `mob.horse.{skeleton,zombie}.idle` | `…hit` | `…death` | — None | — None | no `angry` key in subfamilies; never tameable |
| Wolf | `mob.wolf.bark` FALLBACK/MED | `mob.wolf.hurt` | `mob.wolf.death` | `mob.wolf.whine` FALLBACK/LOW | — | Hurt/Died DIRECT/HIGH |
| Ocelot | `mob.cat.meow` | `mob.cat.hitt` | `mob.cat.hiss` FALLBACK/LOW | `mob.cat.meow` FALLBACK/LOW | — | shares cat keys (no `mob.ocelot.*`) |
| Squid | — | — | — | — | — | **every event None, HIGH** (zero keys) |
| Bat | `mob.bat.idle` | `mob.bat.hurt` | `mob.bat.death` | — | — | all DIRECT/HIGH; `loop`/`takeoff` unmapped (no events) |

Derived rows (same table): `Attack` → attacker's Hurt key (including
killer bunny's player target); `Born` → Ambient key of the embedded
baby kind; `GrownUp` → Ambient key (both FALLBACK/MED assignments;
squid ⇒ None). `Milked` (cow only, `mob.cow.say` MED), `LayEgg`
(chicken only), `Shear` (sheep only) are Wave-4 rows unchanged. The
in-module full-grid test pins all 14×11 combinations plus
sounds.json-key existence (89 non-None cells, 36 distinct keys —
`animal_sounds.rs:834-837`).

### 1.3 Baby, growth, breeding numbers

- Baby AABB/render scale is now **continuous**: babies spawn at
  `baby_scale=0.5` and interpolate to 1.0 by `growth_progress`
  (`scale = 0.5 + 0.5·progress`; newborn progress 0 ⇒ exactly 0.5,
  `play.rs:859-870` render mirror; sim fills progress from
  `growth_left/growth_ticks`, `animals.rs:761-781`). Feeding a baby a
  breed food applies `Grew` (`growth_left -= growth_ticks/10`).
- `growth_ticks=24000` for every W5 kind; `growth_left` hits 0 ⇒ adult
  + `GrownUp` event.
- Love: feeding an adult breed food (cooldown 0, love 0) sets
  `love_ticks=600` (`BREED_LOVE_TICKS`, `animals.rs:106`); the breeding
  sweep (same kind, both adult, dist ≤2.0, neither sitting; ocelot
  pairs both tamed per spec §6.1.7) spawns one baby at the midpoint
  with `parent_id`, parents `love=0, cooldown=6000`
  (`BREED_COOLDOWN_TICKS`, `animals.rs:109`), emits `Born`. Horse foal
  coat/markings = two sweep draws `next_int_bound(7)`/`(4)`
  (T2 #17 pins seed-99 draws 4/1). Mule is sterile (no breed foods);
  skeleton/zombie horse, wolf, squid, bat never breed.

## 2. Model parts + confidence (per species)

Textures are runtime-only (spec F1). One entity atlas at **pitch 128**:
42-sprite allowlist (`ENTITY_ATLAS_ALLOWLIST`, `atlas.rs:270`, len
pinned 42 at `:1537`; 42 + `missingno` = 43 cells ⇒ 1024² canvas,
`:1543`). Per-mesh `tex_w/tex_h` handles mixed native sizes (horse
128×128, bat 64×64, rest 64×32) with native rects. `layer==1` grows
+1px/side (W4 wool); `layer>=2` is an overlay clone with **identical
geometry** (markings/armor/collar/pig-saddle — builder rule,
`model.rs:619-622` per R3 §A4/§B1). Placement pivots/offsets are
recalled values globally labelled **LOW** (rabbit header `:76-84`,
horse header `:75-81`); Wave-6 screenshot-compare is the arbiter for
every LOW row. Coordinate convention as Wave-4 §2 (ground-up px,
px/16→blocks).

### 2.1 Rabbit (`rabbit_model(variant)`, 13 boxes — I5)

One geometry for all 8 skins (alpha byte-identical, 898 opaque px,
R3 §A1-verified). Dims below are PIL-derived **HIGH** unless noted
(identities are the recalled-anatomy reading, MED; hind leg = shin +
haunch + foot sharing hip pivots `[±3.5,5,0.5]`):

| Part | Size px | Tex off | Conf. | Evidence |
|---|---|---|---|---|
| Body | 6×5×10 | (0,0) | HIGH | all faces 100%; no eye marker (spec's head-first candidate rejected) |
| Head | 5×4×5 | (32,0) | HIGH | all faces 100%; eye px on north rect (red on white skin) |
| Ears ×2 | 5×5×1 | (52,0) shared | HIGH dims / MED identity | end faces 80%, sides 100%; pink inner-ear px |
| Tail | 3×3×2 | (52,6) | HIGH | all faces 100% |
| Front legs ×2 | 2×7×2 | (0,15),(8,15) | HIGH | all faces 100% |
| Hind shins / haunches / feet ×2 ea. | 1×4×1 / 13×3×1 / 1×7×1 | (21,15)… / (16,20) / (15,24)… | dims HIGH, identity MED–MED-LOW | maximal tiling; placements LOW |
| Remnants omitted | — | — | LOW | **44 opaque px** in no unfold (R3 §A1 recount: 854/898 covered — the in-code header's 864/34 is the §9 M-2 correction) |

### 2.2 Squid (`squid_model()`, 9 boxes — I5)

| Part | Size px | Tex off | Conf. | Evidence |
|---|---|---|---|---|
| Mantle | 12×16×12 | (0,0) | HIGH | all faces 100%; painted eyes on north rect (no eye boxes) |
| Tentacles ×8 | 2×18×2 | (48,0) shared | HIGH | all faces 100%; ids `PART_TENTACLE_0..7`, ring pivots radius 4 at y=18, swing slots `(id−20)%4` |

Cleanest derivation in the wave: union coverage **1208/1208 exactly**
(R3 §A2). Placements LOW (global note above).

### 2.3 Bat (`bat_model()`, 6 boxes — I5)

64×64 texture (833 opaque px) — **not** 64×32.

| Part | Size px | Tex off | Conf. | Evidence |
|---|---|---|---|---|
| Head | 6×6×6 | (0,0) | HIGH | all faces 100% (black eyes, nose row) |
| Body | 6×12×6 | (0,16) | HIGH | all faces 100% |
| Ears ×2 | 3×4×1 | (24,0) shared | HIGH | all faces 100% |
| Wings ×2 | 4×11×1 | (43,1) shared | MED-HIGH | south 95%, **bottom 0%** (unpainted membrane underside) |
| Remnants omitted | — | — | LOW | **107 px** (wing taper, wedge, feet-like comp — no leg boxes emitted, spec §8.3) |

Union coverage 726/833 (R3 §A3 recount exact).

### 2.4 Horse family (`horse_model(...)`, 12 core boxes — I6)

One geometry (brown decode) for all coats/types; donkey/mule alphas
differ from brown by 276 px, zombie 228, skeleton 1968 (same boxes,
transparent faces — R3 §B1). Markings duplicate every core box and
armor duplicates body/head/snout as `layer=2` (vertex-identical,
test-pinned). **No horse part is HIGH** — the wave's biggest unknown
(spec R-1):

| Part | Size px | Tex off | Conf. | Evidence |
|---|---|---|---|---|
| Head (cranium) | 10×5×7 | (0,0) | MED | most faces 100%, bottom 0%, south 54% |
| Neck (2nd head-group box) | 8×8×8 | (0,12) | LOW-MED | bottom 0%, south 55% |
| Muzzle | 8×14×6 | (24,18) | LOW-MED | top-face pink nostril anomaly — W6 territory |
| Mane | 4×12×4 | (58,4) | MED-HIGH | all 100% except south 0% |
| Ears ×2 | 1×5×1 | (70,1)/(80,1) | LOW-MED | in-rect 100%; forelock bit unmodelled (LOW) |
| Body | 20×28×12 | (2,28) | MED | 76–95% per face on the crowded 128² sheet; unfold overlaps leg region (documented anomaly) |
| Legs ×4 | 8×12×8 | (16,34) shared | MED | west 53% / south 73%, rest 100% |
| Tail | 17×8×1 | (78,34) | LOW-MED | alpha HIGH, upright-ribbon anatomy LOW |
| (80,0) plate | — omitted — | (80,0) | LOW (absence) | fits a slab but no recalled part claims it; W6 arbiter |

Cross-cutting (R3 §B1): markings/armor alpha is a strict subset of
coat alpha (0 px outside, all 7 overlays). The header's "all 7 coats
alpha-identical (4620)" needs the chestnut correction — 4627 px,
+7 px at row 68 outside every unfold (§9 M-3).

### 2.5 Wolf + ocelot (I6)

| Species/part | Size px | Tex off | Conf. |
|---|---|---|---|
| Wolf head | 6×6×4 | (0,0) | HIGH (eyes painted, north face) |
| Wolf snout | 6×3×4 | (0,10) | MED-HIGH (1px+5px LOW leftover) |
| Wolf mane | 7×6×1 | (28,0) | MED-HIGH (colour boundary at face edge) |
| Wolf collar overlay | 7×6×1 (= mane, layer 2) | (28,0) on `wolf_collar` | MED-HIGH — the texture's entire 26 opaque px (x28–35, y0–6); tame texture is transparent at exactly those px (R3 §B2, exact) |
| Wolf body | 6×9×6 | (18,14) | MED (Rx-layout; top 0% = world rear) |
| Wolf tail | 13×4×2 | (21,7) | LOW-MED (splits alpha-identical; anatomy W6) |
| Wolf legs ×4 | 2×8×2 | (0,18)/(9,18) | HIGH (leg1 paw-pad anomaly LOW, 4px) |
| Ocelot head | 10×5×5 | (0,0) | MED (south 88% overlaps body paint; eye inset asymmetry LOW) |
| Ocelot ears ×2 | 2×4×2 | (26,0) shared | MED |
| Ocelot body | 6×12×4 | (20,6) | HIGH (all faces 100%) |
| Ocelot tail | 3×9×1 | (40,2) | HIGH (8px tip above unfold unmodelled, LOW) |
| Ocelot legs ×4 | 2×6×2 | (0,16)/(8,16) | MED, FL/BL HIGH (FR/BR rect solid only to row 20 — LOW anomaly) |
| Ocelot snout | — none — | — | LOW (absence; muzzle painted on head box, no box fits >~55%) |

Poses (render-side, R3 §B2): sitting wolf `body_pitch=-0.45`, hind
legs folded −1.9, head pitch compensated +0.45, gait suppressed;
tail droop by health fraction while sitting (healthiest −0.4 rad,
weakest −1.0 rad) — **LOW**, labelled in code.

## 3. AI summary

### 3.1 Scheduler tables (index 0 first, `species_scheduler`/`tamed_scheduler`)

Wild rows (`animal_goals.rs:1406-1417`) and tamed rows (`:1501-1519`);
counts are goal-list lengths (tempt expands per food):

| Kind(s) | Scheduler | n |
|---|---|---:|
| Rabbit | Swim, Panic, **KillerBunnyAttack**, MateNear, Tempt×3, FollowParent, HopMove, IdleLook, WatchClosest, Graze | 12 |
| Horse | Swim, Panic, MateNear, Tempt×1, FollowParent, WanderLand, IdleLook, WatchClosest, Graze | 9 |
| Donkey | as horse, Tempt×2 | 10 |
| Mule | horse row minus MateNear (sterile), Tempt×1 | 8 |
| Skeleton/Zombie horse | horse row minus MateNear, Tempt×0 | 7 |
| Wolf (wild) | Swim, AttackOnCollide, WanderLand, IdleLook, WatchClosest | 5 |
| Wolf (tamed) | Swim, AttackOnCollide, FollowOwner, WanderLand, IdleLook, WatchClosest | 6 |
| Ocelot (wild) | Swim, AvoidPlayer, Panic, Tempt×2, AttackOnCollide, WanderLand, IdleLook, WatchClosest | 9 |
| Ocelot (tamed) | Swim, AttackOnCollide, FollowOwner, MateNear, Tempt×2, WanderLand, IdleLook, WatchClosest | 9 |
| Squid | SquidSwim, WatchClosest{6} | 2 |
| Bat | BatFlutter, WatchClosest{6} | 2 |

(Wave-4 kinds keep their row with `MateNear` inserted — `build_scheduler`,
`animal_goals.rs:1270-1289`; sheep keep `Graze`.)

### 3.2 Killer-bunny amendment (R2 C2 / FIXKB — landed post-spec)

The spec §7.2 rabbit row (11 goals) was amended after R2 review: a
gated `KillerBunnyAttack` wrapper sits at **index 2** (HopMove shifts
7→8; row is 12 goals — transcribed from landed code, §9 M-4). The
inner `AttackOnCollide` is unchanged (≤2.0 melee, 20-tick cooldown);
the wrapper's `can_use` requires `ctx.killer_bunny` (bridge-set:
rabbit variant 7 + `entity.named` + player target, range ≤16 —
`KILLER_BUNNY_RANGE=16.0`, `animals.rs:119,1169`) **and** a target, so
normal rabbits never attack and probing is RNG-neutral. Damage
candidate 1.0 (`KILLER_BUNNY_ATTACK_DAMAGE`, `animal_goals.rs:1191`,
RECALL-LOW); a player target yields `Attack{target_id:None}` only —
**no player damage is applied in Wave 5** (event-only, spec §6.1.5).
T2 #14 (production scheduler): 9 player attacks, first tick 33;
controls (variant 6 named; variant 7 unnamed) zero attacks in 200 ticks.

### 3.3 Bridge essentials (spec §6.1, R2-verified)

- **Movers:** `Land` = Wave-4 path; `Squid` = land path in dry, liquid
  drag in water; `Flight` skips gravity/drag (goal owns velocity,
  collision still via the `move_entity` mirror).
- **Targets before scheduler (first hit wins):** killer bunny → player
  (≤16); hurt tamed wolf → attacker; else nearest prey within
  `aggro_range` (wolf prey sheep/rabbit/chicken, ocelot chicken/bat —
  RECALL lists, 16.0). Damage then resolves bridge-side
  (`Attack` event; wolf damage 4.0, ocelot 3.0 — RECALL-LOW consts,
  `animal_goals.rs:1293-1295`).
- **Sitting** tamed wolf/ocelot skip the scheduler (horizontal vel 0,
  gravity/collision still applied). **Teleport home:** tamed,
  non-sitting wolf/ocelot beyond `TELEPORT_DIST=32.0` blocks
  (`animals.rs:117`, strict >) teleport to a small offset around the
  player (2 documented draws). Tamed animals never despawn (no draw).
- **New goals:** `HopMove` (crouch rest 20–60t, hop bout on_ground
  `vel_y=0.42` + heading speed, air drift ×0.35; ahead-blocked
  turn-away); `AvoidPlayer` (flee <6.0 unless sneaking with fish);
  `FollowOwner` (>2.5); `MateNear` (live `mate_pos`, replaces
  any-species `Mate`); `SquidSwim` (rise 10–30t `vel_y=+0.08` /
  sink 20–60t `−0.06`, dry ⇒ unusable); `BatFlutter` (hang when
  `ceiling_dist<2.0` — bridge snaps to ceiling; provoked <4.0 ⇒ fly;
  re-hang only after ≥100t flight and `ceiling<1.2`, bout 40–120t).
- **Interact precedence** (spec §6.3, summary): shears→sheep shear ·
  bucket→cow milk · saddle 329→pig / tamed living horse · armor
  418/420/419→horse tiers · dye 351→tamed wolf collar cycle ·
  tame items (wolf 352; ocelot 349 sneaking else `Disturbed`) ·
  empty hand (tamed wolf/ocelot sit toggle; untamed horse ride
  attempt) · heal/breed foods (`FedLove`/`Grew`/`Healed`). Unknown
  combos ⇒ `None`/`NotApplicable`, no draws. Milk/wool “gives” are
  counted + logged only (§10.4 of spec: milk bucket 325 stays 325,
  wool 35 dropped — no item-entity/inventory system yet).

## 4. Environment hooks (play.rs integration, I7 — all landed)

All flags parse via `env_is_one` = exact `"1"` only (`play.rs:724-726`,
reads `:2051-2059`). Grep-verified in tree this pass:

| Env var | Semantics (verified) |
|---|---|
| `CASCADE_SPAWN_ANIMALS2=1` | Wave-5 showcase: 8 spawns — adult rabbit (brown 0, or caerbannog 7 under killer flag), baby rabbit (white 1), horse (coat/markings from env), donkey (inherits markings), wild wolf, wild ocelot, squid at surface, bat +6 above surface (`animal2_spawn_plan`, `play.rs:968-1043`). `spawn_with_variant`, species (or tamed) scheduler installed, `persistence_required=true`. Independent of the Wave-4 flag; both may run together (ids append). Spawn log: `cascade play: spawned 8 Wave-5 showcase animals (ids …, entity_atlas=…, variant=…, markings=…, killer_bunny=…)` (`play.rs:2106`). Note the log prints the **raw unclamped** variant (R4 cosmetic minor, §7). |
| `CASCADE_TEMPT_ITEM=<id>` | Held-item override (trimmed decimal u16; garbage ⇒ `None`, `play.rs:728-733`). Wins over the selected hotbar slot for both tempt and interact (`:739-774`); override items are **never spent** on consume outcomes (`:820`). Per-species follow shots: 391/396 rabbit, 396 horse, 352 wolf bone, 349 ocelot (spec §12 T2). |
| `CASCADE_ANIMAL_VARIANT=<u8>` | Rabbit skin / horse coat for the showcase (`parse_animal_variant`, `:840-844`; garbage ⇒ 0). Horse coat clamped 0..=6 in the plan (`:969`). |
| `CASCADE_ANIMAL_MARKINGS=<u8>` | Horse markings, parsed like variant then clamped 0..=4 (`:846-851`); donkey inherits it. |
| `CASCADE_KILLER_BUNNY=1` | Adult showcase rabbit gets variant 7 + `entity.named=true` — the §6.1.2 hostility gate (§3.2). Without it the adult is brown 0. |
| `CASCADE_ANIMALS_LOG=1` | Animal events logged (all variants; `Died` always) + 120-frame probe `cascade-animals: n=… tick=… pig0=… kinds=…` (per-kind counts additive suffix). |

Related facts (verified): entity atlas built beside the block atlas
at **pitch 128** (`play.rs:1947` field doc; I1 allowlist §2) — on
failure animals simply aren't drawn and the world still boots. Tick
rides the existing 20 Hz accumulator via `tick_with_input`
(player pos, held item, sneaking). Render cull 64 blocks as Wave 4.
**Env-off behaviour is an empty `AnimalWorld` only** (`play.rs:2050`) —
bit-identical to Wave 4 when no animal flag is set.

## 5. Live capture runbook (T2 evidence)

Activation (spec §12 T2; T2 ran own pid-resolved release windows only,
pre-existing user instances never touched — `wave-05-t2.md` Part 2):

```sh
CASCADE_SPAWN_ANIMALS2=1 CASCADE_ANIMALS_LOG=1 CASCADE_TEMPT_ITEM=352 \
  ./target/release/cascade --play --seed 7
```

(352 = bone for the wolf-tame attempt; swap per species per §4: rabbit
391/396, horse 396, ocelot 349.) Prerequisites: prepared runtime asset
tree present; missing entity assets ⇒ boots, no draws (valid
adversarial outcome, record it). Record per shot: species, pose, env
vars, seed. **Use own-window (pid-resolved) captures only** — never
activate/screenshot another instance's window (T2 discipline).

### 5.1 Per-species checklist + T2 live verdicts (exact labels)

| Species / behaviour | Capture | T2 live verdict |
|---|---|---|
| Rabbit adult+baby, hop | profile + airborne frame (legs tucked, off ground); baby white beside brown adult | **PASS** — brown adult + white baby airborne mid-hop (Run C t0), inter-frame movement (Runs B/C) |
| Bat flight | wings spread, two wing poses frames apart | **PASS** — silhouette + changed wing pose (Runs A/B) |
| Bat hanging | roosted inverted under a ceiling | **NOT VERIFIED live (LIMIT, by construction)** — showcase spawns bat +6 in open sky, nothing to hang from; hang/snap/re-hang proven headless (T2 #5) |
| Wolf tame (bone RMB) | wild wolf framed within reach, `CASCADE_TEMPT_ITEM=352`, held-RMB cycles; collar/sit after | **NOT VERIFIED live (LIMIT)** — wolf never visually located on seed-7 ridges, attempt never aimed, zero `interact` lines; seeded tame/sit/follow/teleport exact headless (T2 #7–#9) |
| Wolf prey chase | wild wolf closing on rabbit/sheep | **NOT VERIFIED live** — no predation in ~10k seed-7 ticks (ridge stall, §7); headless kill in 50 ticks (T2 #6) |
| Horse coat/markings; donkey | clean side profile, coat + markings identifiable | **PARTIAL** — horse-family presence at frame edge only (Run A t0); coat/markings not identifiable, no clean frame. (Log §3.10 separately credits I7's own captures with horse/donkey tame PASS live — different runs, both recorded.) |
| Ocelot | wild ocelot framed; flee / sneak+fish approach | **NOT VERIFIED live** — never located in sweeps; flee/sneak/tame proven headless (T2 #10–#11) |
| Squid | close-up in water, mantle + tentacles mid-swim | **PARTIAL / dry-LIMIT** — seed 7 is dry land: dry-stranded blob located in sweeps, no close-up; swim evidence is the headless pool (T2 #4) |
| Herd ticking | probe line `n=8 … kinds=Bat=1,Squid=1,Wolf=1,Ocelot=1,Horse=1,Donkey=1,Rabbit=2` | **PASS (log-level)** — 83 probe lines to tick 3465, zero despawns |
| Panic / graze live | hurt→flee frame; head-down graze on grass | **NOT VERIFIED live** — headless-proven (T2 #2 panic, #16 graze tick 257); no live frame exists (carried G33) |

Why close-ups failed (T2, recorded honestly): seed 7 is a steep alpine
ridge maze — animals disperse 10–40 blocks behind ridges within ~30 s
of sim time and render as 1–3 px specks. A flat/low-relief seed is the
obvious retry for the LIMIT rows above (log G33).

## 6. Headless test commands (per-species scenarios)

Repo discipline for every cargo run: `--offline`,
`CARGO_BUILD_JOBS=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`
(prepend to the commands below).

```sh
# Wave-5 Batch-C integration scenarios (18 tests, wave-05-t2.md Part 1)
cargo test -p mc189-sim --test animals_wave5 --offline

# Full sim suite (animals + all sim) and related crates
cargo test -p mc189-sim --offline
cargo test -p mc189-render --offline
cargo test -p mc189-game --offline
```

As executed by T2: `animals_wave5` **18 passed**; full sim
221 lib + 8 (`tests/animals.rs`) + 18 = **247 passed** (counts are
T2-run-stamped; the settled-tree workspace recount is the Verifier's,
log G36 — do not quote 247/803 as a fresh gate figure). Scenario
expectations (fixtures: flat y=64, deep pool, floor/ceiling slab,
3-high pen — `tests/animals_wave5.rs`):

| Scenario | Pass condition (measured, T2 Part 1) |
|---|---|
| Rabbit hop | airborne 191/197 ticks, apex +0.83, net 3.86/6.74 blocks/600t, grounds between hops |
| Rabbit panic / pen | flees ≥3 blocks in 30t window; ahead-blocked ⇒ vel 0, contained 600t |
| Squid swim / dry | rise 232 + sink 346 ticks, amplitude 6.72, head ≤71.67 < surface 80 (no pin); dry pos unchanged 60t |
| Bat hang/fly | tick-1 snap y=69.1 invariant 50t; provoked flight 5.388 xz/30t, never below floor; re-hang at flight tick 118 |
| Wolf prey / tame / sit / teleport | `Attack` tick 15, sheep died tick 50; seed 2024 exactly 3 bones (fail, fail, success); sit freezes 100t, follow closes to 2.80; teleport boundary exact at 32.0 |
| Ocelot flee/sneak/tame | flee vel = panic 0.38 tick 1; fish-without-sneak identical flee; sneak+fish band 1.90 in 27t; seed 777 morph variant 2 |
| Breeding (pig) | carrot ⇒ love 600 ⇒ `Born` at midpoint tick 1, cooldown 6000 blocks re-feed, `GrownUp` at timer end, continuous baby scale 0.5→0.75→1.0 |
| Baby follow-parent | live parent: first-tick speed 1.25, closes ≤3.5 in 30t (Wave-4 inert test still passes with `parent_id=None`) |
| Killer bunny | variant7+named: 9× `Attack{None,1.0}`, first tick 33; variant-6-named and variant-7-unnamed controls: zero attacks/200t |
| Horse tame/saddle/armor | seed 6: 3× `Bucked` then `Tamed`; saddle pre-tame `None`, post-tame `Saddled`; armor 418→1/420→2/419→3; skeleton-horse control all `NotApplicable` |
| Horse graze / foal | `head_pitch=0.85` at tick 257 (seed 42); seed-99 foal draws coat 4 / markings 1 replicated |
| Determinism | seeds 42 + 777 (rabbit/horse/bat/ocelot) bit-identical pos/yaw/walk_phase ×2 runs |

Full gate remains `scripts/gate.sh` (default + `--release`) per spec
§14 — numbers must be re-executed on the settled tree, not transcribed.

## 7. Known limitations (Wave 5)

- **Pig void-fall / wander-off-edge — Wave 6 owns the guard.** Animals
  (pig cited) can wander off edges into the void; brief-supplied
  observation (log G34 — no corroborating run in the R/T/PERF files),
  and **no Wave-5 goal/bridge edge guard exists** beyond the 1-block
  `ahead_blocked` probe. Wave-6 natural spawning owns the
  edge/height guard.
- **Horse saddle texture absent (state-only).** No `horse_saddle.png`
  on disk; `saddled` changes no geometry (test pins sampled combos,
  R3 §B1). Saddle equip is sim state + log only until a texture/arbiter
  pass supplies pixels.
- **Horse geometry LOW parts → Wave-6 arbiter.** Neck/muzzle/ears/
  tail anatomy LOW-MED, all placements LOW, (80,0) plate omitted,
  chestnut row-68 px outside unfolds (R3 §B1). Wave 5 claims
  *plausible* models, not pixel parity (spec R-1). Same for rabbit
  placements/hind identities + 44 remnant px, bat 107 remnant px,
  wolf tail-droop-by-health (LOW), ocelot snout absence + leg anomaly.
- **Wolf ridge-chase stall (live).** No wolf predation in ~10,000 live
  seed-7 ticks vs a 50-tick headless kill (T2 Part 2): multi-block
  ridge faces stall `move_towards` + 1-block jump-assist, or rabbit
  panic 0.45 > wolf attack speed keeps resetting the hunt. Not a
  headless-logic failure; do not claim live predation until re-shown
  on low-relief terrain.
- **Live frames still owed (LIMIT rows, §5.1):** wolf tame/sit/collar,
  ocelot, horse-coat close-up, bat hanging, live panic/graze. All are
  headless-proven through the same bridge; a flat-seed retry is the
  recorded remedy (log G33).
- **Showcase-fixture limits:** squid spawns dry (§4 plan comment —
  headless pool is the swim arbiter); bat spawns in open sky (headless
  ceiling fixture is the hang arbiter); squid phase durations give a
  net sink bias at spec constants (T2 #4 — sink settles it on the bed
  between rises), and dry suffocation damage is deferred.
- **Horse riding deferred to Wave 39+** (tame/buck/saddle/armor land;
  no mount/passenger/camera). **No item entities / real inventory:**
  milk/wool gives are log+counter only, thrown-egg hatch deferred,
  item-meta deferred (dye collar cycle `(c+1)%16`, milk-bucket meta,
  wool colour) — D2 owed list (log §5 #2/G28).
- **Model/stat minors:** bat floor-clamp omission is an open R2-C3
  KD-or-fix decision (collision-bounded descent; T2 never below
  floor); startup log prints raw unclamped `CASCADE_ANIMAL_VARIANT`
  (R4 cosmetic); seeded tests pin determinism/ranges rather than
  golden draw sequences (R3 §B4 nit). No audio playback (Wave 72);
  entity mipmaps off (NEAREST) as Wave 4.

## 8. Wave 6 preview (pointer only — not this wave)

Source: spec Decisions (D-c) + `wave-04-animals.md` §8.2 as carried by
`wave-05-log.md` §5 (the Wave-4 preview's donkey/mule/skeleton/zombie
rows are **superseded** — Wave 5 landed all horse-family kinds, §1).
Wave 6 owns:

- **Mooshroom** (spawn 96, AABB 0.9×1.3, `cow/mooshroom.png` — excluded
  from the Wave-5 allowlist, `atlas.rs:1568`): cow model + mushroom
  back boxes; shear ⇒ cow + red mushroom.
- **Natural spawning**: creature caps + per-species biome/light/Y
  rules (bat dark/high, squid water depth), chunk-eligibility counting,
  natural persistence — and the **edge/height guard** for §7's
  void-fall item. Wave-5 debug spawns remain `persistence_required`.
- **Screenshot-compare harness** as arbiter for every LOW row in §2
  (fixed camera adult+baby × 4 yaws, diff threshold + human-reviewed
  live shots) — including the live-frame retries in §5.1.
- Polish carried forward: sheep wool colours by metadata, hurt-flash
  curve, death poof with particles.

## 9. Mismatch register (spec vs tree vs tasking)

| # | Item | Finding |
|---|---|---|
| M-1 | Tasking referenced `wave-05-perf2.md` §6 for the runbook G4 wording | **File absent in tree** (glob-verified: waves 05 has r1–r4/t1/t2/spec/perf1/log only). The exact recommended wording lives in **`wave-04-perf2.md` §6**; the Wave-5 I8-doc runbook edit transcribes that, confirmed by `wave-05-perf1.md` §0/§2.1/§5 (both radii reproduced exactly) and spec §11.2. |
| M-2 | Rabbit pixel coverage | In-code header (`model_rabbit_squid_bat.rs:35,48`) claims 864/898 covered, 34 remnant px. **R3 §A1 PIL recount: 854/898, 44 remnant** (10 bounding-corner px at rows 15/20/24 omitted from the header list). This doc transcribes the R3-corrected figures (§2.1); header correction owed (log G35 #13). No geometry impact. |
| M-3 | Horse coat alpha identity | Header (`model_horse_wolf_ocelot.rs:27-28`) claims all 7 coats alpha-identical (4620 px). **R3 §B1: chestnut is 4627 px, +7 px at row 68 cols {2,3,4,51–54}**, outside every unfold (6 coats identical). One-geometry decision unaffected. Also "`horse/` holds 18 files" is a recursive count (15 top-level + 3 armor). |
| M-4 | Rabbit scheduler goal count | Spec §7.2 row has 11 goals; R3 §A5 (pre-amendment review) asserts 11. **Landed code is 12** with `KillerBunnyAttack` at index 2 (R2 C2/FIXKB, `animal_goals.rs:1303-1307,1412`). This doc transcribes landed code (§3.1–3.2). |
| M-5 | Live-verdict shorthand | Tasking/log shorthand says "wolf tame LIMIT / hang LIMIT". T2's exact labels are **NOT VERIFIED live** (wolf tame — target never framed, zero interact lines; bat hang — impossible by showcase construction) and squid **PARTIAL/dry-LIMIT**. §5.1 uses T2's exact labels with LIMIT noted, so no PASS is overstated. |
| M-6 | Classifier clause coverage (runbook adjacency) | Spec §11.2 loosely says the classifier encodes "G1–G3/D1–D2"; the classifier header + PERF reports verify **G1–G3/D1 only**, G4/G5/G6/D2 hand-checked (`tools/stream_classify.py:5-6,511-516`). The runbook edit states the verified form. |
| M-7 | Squid/bat showcase spawns | The live showcase cannot show squid swimming (dry spawn) or bat hanging (open-sky +6 spawn) **by construction** (plan comments `play.rs:1019-1032`). Not defects — headless pool/ceiling fixtures are the arbiters (T2 #4/#5). |
