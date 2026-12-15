# Wave 5 — Animals II: rabbit · horse family · wolf · ocelot · squid · bat · breeding · interactions

Status: **SPEC — blocks implementers until integrator launches.** Plan:
`docs/PLAN_100_WAVES.md:57-66` (Waves 4–6 = ALL 1.8.9 animals; Wave 5 =
rabbit/horse family/wolf/ocelot/squid/bat, breeding, feeding/shearing/
milking/egg interactions, tempt/follow/panic goals). Expands the Wave-5
sketch in `docs/waves/wave-04-spec.md` §12 + `wave-04-log.md` §7.
Template = plan §Per-wave (21 roles: S1, I1–I8, R1–R4, T1–T2, PERF1–2,
D1–D2, Safety, Verifier). Mooshroom + natural spawning + screenshot-compare
stay **Wave 6** (plan §13 sketch) — not pulled in, even where trivial.

Hard gates: **I7 (`play.rs`) is Batch C serialized** — starts only after
I1/I2/I5/I6 render+sim land and the integrator confirms no in-flight
`play.rs` work. Batches A–B never touch `play.rs`. No agent commits; no
parallel cargo; `CARGO_BUILD_JOBS<=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`,
`--offline`. Concurrency cap ~6 (plan §4).

**Decisions frozen here (rationale in-line):** (D-a) ONE entity atlas at
pitch **128** (§4) — no second atlas/upload path. (D-b) **Horse riding
control deferred to Wave 39+** (§9.3) — tame/saddle/armor/stand/follow land
now. (D-c) Natural spawning deferred to Wave 6 — debug spawn hooks only.
(D-d) Milk/wool "gives" are event+log only in W5 (§10.4) — no item-entity/
inventory-slot system exists yet. (D-e) Thrown-egg hatch deferred (no
projectile system; `LayEgg` event already live since W4).

## 1. Inventory of the current tree (verified 2026-12-15, specifier reads)

### 1.1 Sim framework (`crates/mc189-sim/src/{animals,animal_goals,entities}.rs`)

- `AnimalKind {Pig,Sheep,Cow,Chicken}` (spawn 90–93, `animals.rs:89-126`),
  canonical `SpeciesParams` consts in `animals.rs` (value-pinned duplicates
  in `animal_pig_sheep.rs`/`animal_cow_chicken.rs`), `AnimalState` wrapper
  (love_ticks already present, counted down, copied to ctx — breeding is
  inert only because nothing sets it and `parent_pos=None` is hardcoded at
  `animals.rs:489`), `AnimalWorld::{new,spawn,hurt,tick,render_states}`
  frozen W4 signatures, `tick(world,player_pos,held_item)`.
- Bridge (`animals.rs:407-618`): probes → scheduler → temp-`PlayerBody`
  mirror into frozen `collision::move_entity`; dry gravity pre-move
  `(vy−0.08)·0.98`, liquid post-move `vy·0.8−0.02`, jump assist 0.42,
  `walk_phase += dist·5.2`, panic window 30, chicken egg timer, despawn via
  untouched `can_despawn` (one `next_int_bound(800)` draw iff
  `!persistent && 32<d≤128`, spawn order — **load-bearing, §2 F2**).
  Fresh spawns have an **empty scheduler**; caller installs
  `species_scheduler(params)` (`animal_goals.rs:547`).
- `AiContext` (`entities.rs:881-906`): `target`, `nearby_entities`
  (positions-only, other animals — never the player, R2 ticket),
  `parent_pos`, `is_baby`, `love_ticks`, `held_item`, `damage_dealt`
  (accumulated, **dropped by the bridge today**), `rng`, + W4 additive
  `ahead_blocked/standing_on_grass/head_yaw_add/head_pitch`.
- Existing goals to reuse: `Swim` (stub `vel_y=0.12`), `Panic`, `Tempt`
  (single food, `stop_dist`), `Mate` (love>0 + nearest *any* ≤8),
  `FollowParent` (baby + parent>3), `AvoidEntity` (nearest any),
  `AttackOnCollide` (target→move, ≤2.0 melee, 20t cd, `damage_dealt`),
  `LeapAtTarget`, `WatchClosest`, targets `HurtByTarget`/`NearestAttackable`
  (LOS stub true). W4 additions: `WanderLand`, `IdleLook`, `Graze`.
- `MOB_TABLE` sizes (verified `entities.rs:452-550`, frozen F2):
  Bat 65 = 0.5×0.9 · Squid 94 = 0.95×0.95 · Wolf 95 = 0.6×0.8 ·
  MushroomCow 96 = 0.9×1.3 (W6) · Ocelot 98 = 0.6×0.8 · Horse 100 = 1.4×1.6 ·
  Rabbit 101 = 0.6×0.7. Donkey/mule/skeleton/zombie horse share spawn id
  100 (vanilla horse *type* variants — §9.1). Eye = height·0.85.
- Tests on disk: `crates/mc189-sim/tests/animals.rs` (8 Batch-C scenarios,
  landed W4) — incl. `baby_pig_halved_aabb_follow_parent_inert_wave4`,
  which **W5 breeding intentionally breaks** (I4 Batch-C updates it, §7.3).

### 1.2 Render (`crates/mc189-render/src/{atlas,model,glow_renderer}.rs`)

- `build_entity_atlas(dir,tile_size)` (atlas.rs:286): second canvas, pitch
  is a call-site arg; W4 allowlist = 5 sprites @64×32
  (`ENTITY_ATLAS_ALLOWLIST`, atlas.rs:260); oversize ⇒ `Skip`+record;
  missing ⇒ soft-skip + synthesized `missingno`. Packer: fixed-pitch grid,
  cols=`ceil_sqrt(cells)`, pow2 canvas (atlas.rs:901-918). Rects store
  native sprite w/h (`copy_w/copy_h`).
- `model.rs`: frozen `PartBox{id,offset,size,tex_offset,pivot,rotation,
  mirror,layer,texture}` (model px, ground-up, px/16→blocks), `PartPose{
  head_yaw,head_pitch,leg_swing[4],wing_roll,graze_pitch,scale}`,
  `build_part_mesh(parts,pose,rects,atlas_w,atlas_h,tex_w,tex_h,origin,
  yaw_deg,hurt)` — **single tex_w/tex_h per call**; `layer==1` ⇒ geometry
  +1px/side (wool growth), any other layer ⇒ no growth. Painted-front =
  unfold north rect, head parts carry base `Ry(π)`; pose rotates head
  group (`is_head_group` id list, model.rs:289), legs by `leg_index`,
  wings by `wing_roll`. Species tables duplicated: canonical in
  `model.rs`, §7/§8 copies in `model_pig_sheep.rs`/`model_cow_chicken.rs`
  pinned value-equal by `tables_match_model_rs` tests.
- Binding (FIXBIND landed W4): `Renderer::set_entity_atlas` default no-op
  (lib.rs:599); `GlowRenderer.entity_texture` on TEXTURE0 for
  `RenderLayer::Entity` draws only, NEAREST/no-mip, rebind every draw.
  **No second texture unit is free** (TEXTURE1 = lightmap) — §4 decision.
- W4 derivation gate precedent (R3-verified): alpha occupancy + colour
  markers per face rect, unfold must fit the sprite or the resolution is
  written down; LOW rows deferred to W6 screenshot arbiter. W5 repeats it.

### 1.3 Texture inventory on disk (IHDR + PIL alpha, specifier-run 2026-12-15)

Root `local-assets/vanilla-1.8.9/assets/minecraft/textures/entity/` — 142
PNGs, runtime-only (F1). W5-relevant (all present):

| File | Dims | Opaque px / alpha bbox (measured) | Wave |
|---|---|---|---|
| `rabbit/{black,brown,caerbannog,gold,salt,toast,white,white_splotched}.png` | 64×32 ×8 | 898 each; identical alpha shape (same model, recolours) | 5 |
| `horse/horse_{black,brown,chestnut,creamy,darkbrown,gray,white}.png` | 128×128 ×7 coats | 4620 (brown/black sampled); bbox x0–115 y0–67 | 5 |
| `horse/{donkey,mule}.png` | 128×128 | 4436; same bbox | 5 |
| `horse/horse_{skeleton,zombie}.png` | 128×128 | 2684 / 4498; y0–68 | 5 |
| `horse/horse_markings_{white,blackdots,whitedots,whitefield}.png` | 128×128 ×4 | 514/1296/399/580, sparse overlays | 5 |
| `horse/armor/horse_armor_{iron,gold,diamond}.png` | 128×128 ×3 | iron 1639; same bbox | 5 |
| *(no `horse_saddle.png` on disk — 18 files total in `horse/`)* | — | saddle visual = state-only, KD (§9.3) | 5 |
| `wolf/{wolf,wolf_tame,wolf_angry}.png` | 64×32 ×3 | 941/915/941; bbox x0–50 y0–28 | 5 |
| `wolf/wolf_collar.png` | 64×32 | **only 26 opaque px**, x28–35 y0–6 (neck band overlay) | 5 |
| `cat/{ocelot,black,red,siamese}.png` | 64×32 ×4 | 776 each; identical alpha, recolours | 5 |
| `squid.png` | 64×32 | 1208; bbox x0–55 y0–27 (mantle rows0–11, tentacles rows12–27) | 5 |
| `bat.png` | **64×64** | 833; bbox x0–52 y0–40 (not 64×32 — W4 R-4 correction stands) | 5 |
| `pig/pig_saddle.png` | 64×32 | 106 px, x28–63 y20–28 (body-box saddle strip) | 5 |
| `cow/mooshroom.png` | 64×32 | — | **6** |

W5 allowlist = W4's 5 + 37 above = **42 sprites** (count includes
`pig_saddle`). At pitch 128: 43 cells ⇒ 7×7 grid ⇒ 896×896 raw ⇒
1024×1024 pow2 canvas. Fits one upload comfortably.

### 1.4 Sounds inventory (`assets/minecraft/sounds.json`, 246 keys, verified)

Rabbit 4 (`mob.rabbit.{idle,hurt,hop,death}`) · Horse 22
(`mob.horse.{idle,hit,death,angry,…}`, `donkey.*`, `skeleton.*`,
`zombie.*` subfamilies; **no mule keys**) · Wolf 9
(`mob.wolf.{bark,growl,whine,hurt,death,…}`) · Cat 5
(`mob.cat.{meow,hitt,purr,purreow,hiss}` — key really is `hitt`; ocelot
shares cat sounds, no `mob.ocelot.*`) · Bat 5
(`mob.bat.{idle,hurt,death,loop,takeoff}`) · **Squid: zero keys** (silent
in 1.8.9 — every squid row maps `None`, HIGH). §11 table.

### 1.5 `play.rs` facts constraining I7 (§10)

- Showcase: `ANIMAL_SPAWNS` 5 entries (§1.1 W4), `CASCADE_SPAWN_ANIMALS=1`,
  `CASCADE_TEMPT_ITEM=<id>` override wins over selected hotbar food,
  `CASCADE_ANIMALS_LOG=1`; tick inside the 20 Hz accumulator
  (`tick_animals` → `animals.tick(world,player.pos,held)`); render via
  `build_animal_mesh` with **hardcoded tex 64×32** (play.rs:838-891) after
  chunk draws, cull 64 blocks. Env-off = empty world, bit-identical.
- `HOTBAR` = 13 fixed slots (10 blocks + bread 297/apple 260/steak 364),
  counts parallel array; eating-place dispatch on RMB `use_pressed`
  (play.rs:2383-2415) with block raycast only — **no animal picking, no
  item-consume/give plumbing**. W5 interactions therefore ride (a) real
  slots (apple 260 = horse food/heal), (b) the `CASCADE_TEMPT_ITEM`
  override as a debug held-item (consumption suppressed under override),
  (c) empty hand. No HOTBAR change in W5 (would break pinned HUD tests);
  real inventory = Wave 39+.

### 1.6 Wave-4 gate state carried in (wave-04-log banner)

Gate = **PASS-WITH-EXCEPTIONS** (693 tests, zero-lost; `gate.sh` +
`--release` exit 0). Exceptions owed into W5: bound certification blocked
by competitor (perf process 50795; RD=3 oracle exact, radius-6 settle
169/1137728 exact) → **runbook §8.2 G4 radius-parameterization is I8's
first docs task (§11.2)**; §15.3 live PARTIAL (tempt partial; baby/graze
visuals + live panic NOT VERIFIED — no hurt path existed in W4; I7's 120-
frame probe + T2 captures close these in W5 where the paths now exist).

## 2. Frozen invariants (whole wave)

- **F1** No Mojang assets committed; textures runtime-only. **F2** `Vertex`
  32B, existing `Renderer` signatures, `Mesh`, block-atlas layout,
  `can_despawn` RNG contract (draw count/order per living animal per tick
  unchanged for non-W5 behaviours), `MOB_TABLE` sizes, `move_entity`
  signature — unchanged. Additive-only: trait default methods (none needed
  in W5), new `AiContext`/`AnimalState`/`SpeciesParams`/`PartPose`/
  `AnimalRenderState` fields (all defaulted in constructors), new files,
  new `AnimalEvent` variants (I7/I8 exhaustive matches updated by owners).
- **F3** No f64-order change in existing worldgen/noise/player paths.
  **F4** MSRV 1.74 (no `is_none_or`), no new deps, no threads.
  **F5** One `JavaRandom` per `AnimalWorld`; W5 draws (tame rolls, teleport
  offsets, foal coat, baby variant) happen in documented spawn-order spots
  in the same single stream — same seed+inputs ⇒ same outcomes, tests pin.
  **F6** Entity sampling NEAREST, no mip. **F7** Goal speeds remain
  goal-native blocks/tick candidates (walk ≈0.20–0.24); new numbers below
  are RECALL candidates — tests assert direction/displacement/state, not
  exact vanilla speeds. **F8** Single-home params: W5 species params live
  **only** in `animals.rs` canonical consts (no W4-style duplicates for new
  species); W4 duplicate files keep value-equal tests updated by owners.

## 3. Frozen cross-agent types (implement before merge against this section)

### 3.1 `SpeciesParams` additive fields (I3 owns `animals.rs`; order appended)

```rust
pub enum Mover { Land, Squid, Flight }            // default Land
// appended fields on SpeciesParams:
pub mover: Mover,
pub breed_foods: &'static [u16],                  // love/growth foods (§3.4)
pub prey_kinds: &'static [AnimalKind],            // [] except wolf/ocelot/killer-rabbit
pub aggro_range: f32,                             // 0 = never aggros prey
pub heal_foods: &'static [(u16, f32)],            // (item, hp restored)
pub tame_item: Option<u16>,                       // wolf 352 / ocelot 349
pub tame_chance: f32,                             // per-attempt roll
pub tempt_requires_sneak: bool,                   // ocelot only
pub growth_ticks: u32,                            // baby→adult timer (24000)
pub tex_w: u32, pub tex_h: u32,                   // sprite dims for play.rs
```
W4 consts updated by I3 (`mover:Land, breed_foods = tempt_foods, prey:[],
aggro:0, heal:[], tame:None/0.0, sneak:false, growth:24000, tex:64×32`);
`animal_pig_sheep.rs`/`animal_cow_chicken.rs` duplicates updated by
I5/I6 owners to stay value-equal (F8). New canonical consts (§8–9 tables):
`RABBIT_PARAMS, HORSE_PARAMS, DONKEY_PARAMS, MULE_PARAMS, SKELETON_HORSE_PARAMS,
ZOMBIE_HORSE_PARAMS, WOLF_PARAMS, OCELOT_PARAMS, SQUID_PARAMS, BAT_PARAMS`.

### 3.2 `AnimalState` additive fields (I3; all pub, defaulted at spawn)

```rust
pub tamed: bool, pub sitting: bool, pub angry_ticks: u32,
pub variant: u8,        // rabbit skin 0..7 / horse coat 0..6 / cat morph 0..3 (ocelot 0)
pub markings: u8,       // horse 0 none,1 white,2 whitefield,3 whitedots,4 blackdots
pub saddled: bool, pub armor: u8,          // armor 0 none,1 iron,2 gold,3 diamond
pub collar_color: u8,   // wolf, default 14 (red)
pub breed_cooldown_ticks: u32, pub growth_left_ticks: u32,
pub parent_id: Option<u32>, pub tame_attempts: u32,
pub wool_regrow_ticks: u32, pub hanging: bool,   // bat roost state (goal↔bridge via ctx)
```
`effective_width/height` scale becomes continuous for babies:
`scale = baby_scale + (1−baby_scale)·(1 − growth_left/growth_ticks)`
(growth 0 ⇒ exactly `baby_scale`, W4 tests unaffected at spawn).

### 3.3 `AiContext` additive fields (I3 owns `entities.rs` diff — insertions + constructor defaults only)

```rust
pub player_pos: Option<[f64;3]>, pub player_sneaking: bool,
pub sitting: bool, pub hanging: bool,            // hanging: goal writes, bridge copies back
pub mate_pos: Option<[f64;3]>,                   // nearest adult same-kind in love ≤8
pub prey_pos: Option<[f64;3]>,                   // nearest prey_kinds animal ≤aggro_range
pub ceiling_dist: f32,                           // bat probe: solid above head, cap 16.0
```
Bridge fills all per tick (§6.1); goals may read/write `hanging` only.

### 3.4 Events + interact (I3) — exhaustive-match owners: I7 (play), I8 (sounds)

```rust
pub enum AnimalEvent { /* W4 five, plus: */
  Attack { id:u32, target_id:Option<u32>, amount:f32 }, // target None = player (killer bunny)
  Bucked { id:u32 }, Tamed { id:u32 }, Born { id:u32, kind:AnimalKind },
  Milked { id:u32 }, GrownUp { id:u32 },
}
pub enum InteractOutcome { None, FedLove{consume:bool}, Healed{consume:bool},
  Grew{consume:bool}, TameRoll{success:bool,consume:bool}, SitToggled{sitting:bool},
  Milked, Sheared{consume:bool}, Saddled{consume:bool}, Armored{consume:bool},
  Collared{consume:bool}, Bucked, Disturbed, NotApplicable }
pub struct AnimalTickInput { pub player_pos:[f64;3], pub held_item:Option<u16>, pub sneaking:bool }
impl AnimalWorld {
  pub fn tick_with_input(&mut self, world:&dyn BlockWorld, input:AnimalTickInput)->Vec<AnimalEvent>; // NEW
  pub fn tick(&mut self, world:&dyn BlockWorld, player_pos:[f64;3], held:Option<u16>)->Vec<AnimalEvent>; // kept, sneaking=false
  pub fn spawn_with_variant(&mut self, params:&'static SpeciesParams, pos:[f64;3], baby:bool, variant:u8, markings:u8)->u32; // NEW; spawn() delegates (0,0)
  pub fn interact(&mut self, id:u32, item:Option<u16>, sneaking:bool)->InteractOutcome; // NEW, §6.3 precedence
  pub fn debug_set_growth_left(state:&mut AnimalState, t:u32); pub fn debug_set_variant(state:&mut AnimalState, v:u8, m:u8);
}
```
`AnimalRenderState` additive: `variant,markings,tamed,sitting,angry,saddled,
armor,collar_color,hanging,love_ticks,vel_y,growth_progress` (I3 fills;
I7 consumes). No-arg `sound_name(kind,&ev)` signature unchanged (I8).

### 3.5 Food/heal/tame tables (RECALL-MED unless noted; I3 encodes, I5/I6 test)

| Kind | Tempt | Breed (love) | Heal (item→hp) | Tame |
|---|---|---|---|---|
| Rabbit 101 | 391,396,37 | 391,396 | — | — |
| Horse 100 | 396 | 296,353,260,322,396 | 296→1,353→2,260→3,396→4,322→10 | empty-hand/food roll §9.3 |
| Donkey 100 | 396,322 | 322,396 | as horse | as horse |
| Mule 100 | 396 | — (sterile) | as horse | as horse |
| Skeleton/Zombie horse 100 | — | — | — | not tameable |
| Wolf 95 | — (no tempt goal) | — (wolves don't breed) | 363→2,319→2,365→1,412→1,367→1,364/320/366/424/413→4 | bone 352, p=1/3 |
| Ocelot 98 | 349,460 (sneak) | 349,460 (tamed only) | 349→1,460→1 | raw fish 349 p=1/3, sneak-gated |
| Squid 94 / Bat 65 | — | — | — | — |
| W4 kinds (unchanged) | = W4 | = tempt foods | — | — |

Health (RECALL): rabbit 3, horse/donkey/mule 20, skeleton 15, zombie 20,
wolf 8, ocelot 10, squid 10, bat 6. Item ids HIGH (1.8.9): wheat 296,
seeds 295, sugar 353, apple 260, golden apple 322, golden carrot 396,
carrot 391, dandelion 37, bone 352, raw fish 349, raw salmon 460, bucket
325, saddle 329, shears 359, dye 351, horse armor iron 418/diamond 419/
gold 420, wool 35, hay… (none). Horse tempt/breed split and heal amounts
are candidates — KD-note them, tests pin *our* table, not vanilla.

## 4. I1 — Entity atlas pitch 128 · Owns `crates/mc189-render/src/atlas.rs` ONLY

- Extend `ENTITY_ATLAS_ALLOWLIST` to the frozen 42 sprites (§1.3; sorted,
  names `"entity/<rel-no-ext>"` exactly; `pig_saddle` included,
  `mooshroom` excluded). `build_entity_atlas` signature + `Skip` policy +
  soft-skip unchanged (W4 contract). Production call-site change to
  `tile_size=128` is **I7's** (play.rs:817).
- **Why one atlas at 128, not two atlases / per-entity uploads:** W4 spec
  §3 already decided pitch is a call-site raise; a second atlas needs a
  second texture binding (TEXTURE1 is the lightmap; TEXTURE2 is outside
  the frozen glow unit contract) or per-species re-upload swaps in
  `draw_mesh` — both churn the verified FIXBIND path for zero gain:
  42 sprites at pitch 128 = a 1024² canvas (§1.3), one upload, block UVs
  untouched. 64×32 sprites waste cell space but keep native rects.
- `build_part_mesh` already takes per-call `tex_w/tex_h`; mixed sizes are
  per-*mesh* (one species per mesh), so horse meshes pass 128×128, bat
  64×64, others 64×32 — **no builder signature change** (I7 owns mapping).
- Tests: synthetic tree (names, 128-pitch non-overlap, oversize-skip,
  missing⇒`missingno` fallback); real-tree soft-skip test extended to all
  42 names at native dims. Accept: `cargo test -p mc189-render atlas`
  green; block-atlas tests untouched (layout bit-identical, R1 diffs).

## 5. I2 — Model core extension · Owns `crates/mc189-render/src/model.rs` + `lib.rs` mod line ONLY

Additive-only changes to the frozen W4 types:
- `PartPose` gains **appended** fields `body_pitch: f32` (Rx about the
  PART_BODY pivot applied to *all* parts after part-local pose, before
  scale/yaw — bat hang π, squid tilt, rabbit hop lean) and `tail_wag: f32`
  (Ry about each tail part's own pivot). `Default` = 0.0. I2 updates
  `quadruped_pose`/`chicken_pose` literals; I5/I6 update every other
  `PartPose{…}` literal in their files (R2/R3 grep-audit).
- New part ids (appended consts, values frozen): `PART_TAIL=16`,
  `PART_EAR_LEFT=17`, `PART_EAR_RIGHT=18`, `PART_MANE=19`,
  `PART_TENTACLE_0..=7 = 20..=27` (swing slot `(id−20)%4` via extended
  `leg_index` mapping — 8 tentacles share 4 swing slots in staggered
  pairs), `PART_COLLAR=28`. `is_head_group` extended: ears, mane.
  Bat wings reuse `PART_WING_LEFT/RIGHT` + `wing_roll` (no new ids).
- `layer` semantics pinned by test: `layer==1` growth (W4 wool),
  `layer>=2` ⇒ **identical geometry to layer 0, UVs from stored size**
  (horse markings/armor, wolf collar, pig saddle overlays duplicate the
  core box with a different texture). Document in module docs.
- Tests: body_pitch π flips a box about body pivot; tail_wag rotates only
  tail ids; tentacle slot mapping; layer-2 geometry == layer-0 geometry;
  `fits_in_texture` at 128×128/64×64. Accept: `cargo test -p mc189-render`
  green; `Vertex`/builder signature untouched.

## 6. I3 — Sim framework II · Owns NEW-code in `crates/mc189-sim/src/animals.rs`, additive `entities.rs` fields (§3.3) + `lib.rs` line

### 6.1 Bridge changes (frozen behaviour, tick order otherwise W4)

1. Probes += `ceiling_dist` (scan up from head top ≤16 blocks, first solid;
   16.0 if none) and ctx fills (§3.3): `player_pos`, `player_sneaking`,
   `sitting`; `mate_pos` = nearest other **adult same-kind** with
   `love_ticks>0`, dist ≤8; `prey_pos` = nearest other whose kind ∈
   `params.prey_kinds`, dist ≤ `aggro_range` (0 ⇒ None); `parent_pos` =
   live parent's pos via `parent_id` (dead/missing ⇒ None — FollowParent
   goes live); tempt target only if `held ∈ tempt_foods` **and**
   (!`tempt_requires_sneak` || sneaking).
2. Target assignment before scheduler (first hit wins): killer-bunny
   (rabbit variant 7 && `entity.named`) → player if dist ≤16; tamed wolf
   hurt (`hurt_recently && attacker_pos`) → attacker; else `prey_pos` if
   `aggro_range>0 && !sitting`. Tempt sets target only when still None.
3. Sitting animals skip the scheduler: horizontal vel := 0 (gravity/
   collision still applied — they settle, don't float).
4. Movers: `Land` = W4 path verbatim. `Squid` = land path in dry, liquid
   drag in water (its goal owns `vel_y`; no extra branch). `Flight` = skip
   gravity pre-move *and* liquid drag; goal owns all velocity; collision
   still via `move_entity` mirror (no tunneling at goal speeds ≤0.3/t).
5. Damage application: after scheduler, if `ctx.damage_dealt>0`: target =
   nearest other animal within 1.0 of `ctx.target` (prey/attacker case) →
   `hurt(target, dmg, attacker=self.pos)` + `Attack{id,target_id:Some}`;
   if `ctx.target` is the player (killer bunny) → `Attack{target_id:None}`
   only (no player damage in W5, KD). Never self-damage.
6. Post-move (spawn order, after timers, before despawn): tamed && !sitting
   ∈ {Wolf,Ocelot} && dist(player)>**32.0** (candidate RECALL-LOW; W4
   sketch said >48 — 32 frozen here, KD) ⇒ teleport to
   `player_pos + [rng∈(−2,2), 0, rng∈(−2,2)]` (2 draws, order documented).
   Growth: babies `growth_left−1` ⇒ 0 ⇒ adult + `GrownUp`. Wool regrow:
   sheared sheep `wool_regrow_ticks−1` (set 6000 at shear) ⇒ 0 ⇒
   `sheared=false` (graze-eat regrow deferred, KD). `angry_ticks−1`.
7. Breeding sweep (after the per-animal loop): pairs i<j, same kind, both
   adult, `love>0`, `breed_cooldown==0`, dist ≤2.0, tamed-required kinds
   (ocelot) both tamed, neither sitting ⇒ spawn baby at midpoint
   (`spawn_with_variant` + install `species_scheduler`), baby
   `parent_id`=i, inherited rabbit/cat variant (horse: coat/marks = 2 rng
   draws `next_int_bound(7)/(4)`), parents `love=0, cooldown=6000`, emit
   `Born`. One baby per pair per tick (pairs consumed in scan order).
8. Despawn: tamed animals never despawn (skip draw — documented stream
   change: previously non-persistent tamed didn't exist; W4 animals
   unaffected). All other draw order/counts verbatim W4.

### 6.2 `hurt()` extension

Wolf/ocelot hurt with attacker → `angry_ticks=100` (render-state `angry`
while >0; tamed retaliation via §6.1.2). Other kinds unchanged.

### 6.3 `interact()` precedence (first match wins; consume ⇒ play decrements)

Shears 359+unsheared sheep → `Sheared{false}` (sets sheared, regrow timer,
event via W4 pending path) · bucket 325+adult cow → `Milked` (consume) ·
saddle 329+pig (unsaddled) → `Saddled` · saddle 329+tamed horse-family
non-undead → `Saddled` · armor 418/420/419+horse-family non-undead →
`Armored` (tier 1/2/3) · dye 351+tamed wolf → `Collared` (consume;
`collar_color=(c+1)%16` — meta-less deterministic cycle, KD) · tame item
(wolf 352 any; ocelot 349 requires sneaking else `Disturbed` no-consume)
untamed → roll `rng.next_float()<tame_chance` (consume either way;
success: tamed, sitting=true for wolf/ocelot, install tamed scheduler,
`Tamed` event) · empty hand: tamed wolf/ocelot → `SitToggled`; untamed
rideable horse → attempt (§9.3, `Bucked` event on fail) · heal/breed
foods: heal applied if `heal_foods` hit; adult breedable (cooldown 0,
love 0, tamed-gate for ocelot) → love=600 `FedLove{consume}`; baby →
`growth_left −= growth_ticks/10` `Grew{consume}`; heal-only → `Healed`.
Anything else → `None`/`NotApplicable`. Dead/missing/squid/bat →
`NotApplicable`, no draws, no state change.

Accept: `cargo test -p mc189-sim animals` green (W4 in-file tests updated
only where §3 fields force it — R2 diffs; `can_despawn` byte-unchanged).

## 7. I4 — Goals II · Owns NEW `crates/mc189-sim/src/animal_goals.rs` additions, `lib.rs` line; Batch C: `crates/mc189-sim/tests/animals.rs` (one test) + NEW `tests/animals_wave5.rs`

### 7.1 New goals (all in `animal_goals.rs`; existing structs untouched)

- `HopMove{speed}` MOVE/rabbit: bout cycle — crouch rest 20–60t (vel 0),
  then hop bout: on_ground ticks set `vel_y=0.42` + horizontal
  `heading_velocity(speed)`; airborne: horizontal ×0.35 (air drift).
  Heading re-pick like WanderLand + `ahead_blocked` turn-away. Exposes
  airborne phases through ordinary bridge gravity (no mover change).
- `AvoidPlayer{range,flee_speed,fish:&'static[u16]}` MOVE/ocelot-wild:
  usable iff player dist <6.0 && !(sneaking && held∈fish); flees player.
  (Existing `AvoidEntity` unusable here: nearest is any-species.)
- `FollowOwner{speed,stop_dist}` MOVE/tamed wolf+ocelot: usable iff
  `player_pos` dist >2.5; `move_towards(player, speed)`. Teleport is
  bridge-side (§6.1.6), not a goal.
- `MateNear` MOVE|LOOK: usable iff `love>0 && mate_pos.is_some()`;
  moves toward `mate_pos` (replaces any-species `Mate` for animals;
  `entities::Mate` itself untouched for hostiles/Wave 39).
- `SquidSwim` MOVE: phases via ctx rng — *rise* 10–30t (`vel_y=+0.08`,
  heading speed 0.06), *sink* 20–60t (`vel_y=−0.06`, speed 0.03); dry ⇒
  unusable (gravity settles it). No surface-seeking term.
- `BatFlutter` MOVE|LOOK: states — *Hang*: usable when `ceiling_dist<2.0`
  and not provoked; writes `hanging=true`, vel 0; bridge snaps hanging
  bats: `pos_y := ceiling_bottom − eff_height` (bridge §6.1, goal only
  flags). *Fly*: `hanging=false`; heading turns ±0.06 rad/t, horizontal
  0.18, `vel_y = sin(tick·0.3)·0.06` clamped to keep
  `floor+0.5 ≤ y ≤ ceiling−eff_h−0.5` via `ceiling_dist`; provoked
  (player <4.0) ⇒ Fly; Fly→Hang when `ceiling_dist<1.2` after ≥100t
  flight, probability by rng bout timer (40–120t). Deterministic.

### 7.2 `species_scheduler` tables (factory match extended; index-pinned tests)

| Kind(s) | Scheduler (index 0 first) |
|---|---|
| Pig/Sheep/Cow/Chicken | Swim, Panic, MateNear, Tempt×n, FollowParent, WanderLand, IdleLook, WatchClosest{6}, Graze(sheep) |
| Rabbit | Swim, Panic, MateNear, Tempt×3, FollowParent, HopMove, IdleLook, WatchClosest, Graze |
| Horse/Donkey/Mule/Skeleton/Zombie | Swim, Panic, MateNear(horse/donkey), Tempt×n, FollowParent, WanderLand, IdleLook, WatchClosest, Graze |
| Wolf wild | Swim, AttackOnCollide(prey/attacker), WanderLand, IdleLook, WatchClosest |
| Wolf tamed | Swim, AttackOnCollide, FollowOwner, WanderLand, IdleLook, WatchClosest |
| Ocelot wild | Swim, AvoidPlayer, Panic, Tempt×2, AttackOnCollide, WanderLand, IdleLook, WatchClosest |
| Ocelot tamed | Swim, AttackOnCollide, FollowOwner, MateNear, Tempt×2, WanderLand, IdleLook, WatchClosest |
| Squid | SquidSwim, WatchClosest{6} |
| Bat | BatFlutter, WatchClosest{6} |

`species_scheduler(p)` returns the wild table; new
`tamed_scheduler(p)` (wolf/ocelot rows) installed by bridge on tame.
Graze flag: sheep + horse-family + rabbit. Existing W4 scheduler tests
updated by I4 for the MateNear insertion (indices shift — pinned, R2).

### 7.3 Batch-C integration file (serialized, after I3)

`tests/animals_wave5.rs` (fixtures mirror W4: flat y=64, pool, + ceiling
fixture solid y≥70, + dark cave box for bat): per-species spawn/settle/
wander; rabbit airborne-hop phases + panic-flee ≥3 blocks/30t window;
horse graze pitch + seeded tame/internal-state; wolf bone-tame seeded
(success within ≤30 attempts, deterministic seed pinned), sit-freeze
(pos unchanged 100t sitting, player 40 away), follow closes to ≤3,
teleport ≤1 tick at 40 blocks, hurt→angry render flag, prey damage to
sheep; ocelot flee-not-sneaking vs approach-sneaking+fish, seeded tame,
chicken damage; squid rise/sink amplitude >0.8 with max_y below surface
after settle (no surface pinning); bat hang (y invariant, vel 0) →
provoked flight displacement >2, never below floor; breeding pig pair:
feed 391 ⇒ love 600, proximity ⇒ `Born` baby, parents cooldown 6000,
`debug_set_growth_left(1)` ⇒ adult; determinism ×2 seeds with new kinds.
Plus update W4's `follow_parent_inert` test → baby follows live parent.
Accept: `cargo test -p mc189-sim` green incl. both integration files.

## 8. I5 — Rabbit + squid + bat · Owns NEW `crates/mc189-render/src/model_rabbit_squid_bat.rs`, NEW `crates/mc189-sim/src/animal_rabbit_squid_bat.rs`; edits `model_pig_sheep.rs` + `animal_pig_sheep.rs` ONLY for §8.4

### 8.1 Rabbit (101, 0.6×0.7, health 3, panic 0.45 candidate)

Render: `rabbit_model(variant:u8)->Vec<PartBox>` — 8 skins are one alpha
shape (§1.3) so geometry is derived **once** (brown decode) and variant
selects the texture name (`entity/rabbit/{brown,…}`; variant 7 =
`caerbannog`). Parts candidate (RECALL-LOW, derivation decides): head,
2 ears (long, `PART_EAR_*`, head-group so pitch follows), body, 4 legs,
tail puff. Pose: `rabbit_pose(walk_phase,vel_y/head…,tick,scale)` —
ears swept back while airborne/hopping (ear base rotation composed in
table? No: pose via head_pitch on ear pivots + `body_pitch` lean
`−0.3·sin(hop phase)` while `vel_y>0`). Killer bunny: variant 7 +
named ⇒ hostile (§6.1.2) — render is the caerbannog skin; W6 arbiter.
Sim: consts re-exported from canonical (§3.5), `rabbit_scheduler()`,
variant consts `RABBIT_BROWN..RABBIT_CAERBANNOG`, hop speed table.

### 8.2 Squid (94, 0.95×0.95, health 10, mover Squid)

Render: `squid_model()` — mantle box + 8 tentacles
(`PART_TENTACLE_0..7`, spread base rotations) + eyes painted on mantle
(paint-derived, no eye boxes unless alpha demands). `squid_pose(tick,
vel_y,scale)`: tentacle slots `sin(tick·0.25 + slot·π/2)·0.35`,
`body_pitch = clamp(−vel_y·2.0,−0.4,0.4)`. Sim: `squid_scheduler()`
(SquidSwim only), dry-flop = ordinary gravity settle (suffocation damage
deferred KD).

### 8.3 Bat (65, 0.5×0.9, health 6, mover Flight, tex 64×64)

Render: `bat_model()` — body, head, 2 ears, 2 wings
(`PART_WING_*` on the 64×64 unfold), no legs (alpha-derived). Derive from
the wide alpha structure (wings span rows 0–15+, body rows 16–33, feet
rows 35–40 — §1.3 decode). `bat_pose(tick,hanging,scale)`:
`wing_roll = hanging ? 0 : sin(tick·0.9)·0.8`; `body_pitch = hanging? π:0`.
Sim: `bat_scheduler()`, hang/flight constants (§7.1) mirrored as sim-side
consts; bridge does the hang snap (§6.1 note in I3 — `hanging` copy-back).

### 8.4 Pig/sheep edits (small, additive)

`model_pig_sheep.rs`: add `pig_saddle_parts()->Vec<PartBox>` (pig body
box duplicated, `layer=2`, texture `entity/pig/pig_saddle`; saddle strip
alpha §1.3 must be unfold-mapped, else omit+KD) + update pose literals
for §5 fields. `animal_pig_sheep.rs`: `try_shear_item(state,item)->bool`
(= shears 359 gate over existing `shear()`), wool-regrow consts, update
duplicate `PIG_PARAMS/SHEEP_PARAMS` for §3.1 fields (value-equal test).

**Derivation gate (I5, R3-enforced):** per-file doc table — recalled dims
↔ own PIL alpha decode ↔ unfold fits 64×32 (rabbit/squid), 64×64 (bat),
colour markers (rabbit eye/pink ear-inner, squid eyes, bat ear/wing
edges). Unresolved ⇒ labelled LOW + KD, never guessed silently.

## 9. I6 — Horse family + wolf + ocelot · Owns NEW `model_horse_wolf_ocelot.rs` + `animal_horse_wolf_ocelot.rs` (sim+render), `lib.rs` lines; edits `animal_cow_chicken.rs` duplicates ONLY (§3.1 field sync)

### 9.1 Horse family (spawn 100 all; kinds distinguished in `AnimalKind`)

`AnimalKind::{Horse,Donkey,Mule,SkeletonHorse,ZombieHorse}` all
`spawn_type=100`, 1.4×1.6 (MOB_TABLE). Render: one geometry derived from
`horse_brown` decode (alpha identical across coats, §1.3), parameterized:
`horse_model(coat:u8, markings:u8, saddled:bool, armor:u8)` — core parts
on coat texture (horse: 7 coats; donkey/mule/skeleton/zombie: own file),
**markings overlay = duplicate core boxes `layer=2`** on the markings
texture (0=none,1=white,2=whitefield,3=whitedots,4=blackdots),
**armor overlay = duplicate body/head boxes `layer=2`** on tier texture,
saddle = state-only (no texture on disk, §1.3 — parts omitted + KD).
Parts candidate (RECALL-LOW): body, neck/head group (+mane `PART_MANE`,
2 ears), 4 legs, tail (`PART_TAIL`). Pose: diagonal gait
(`quadruped_pose` reuse via primitive args), graze head pitch,
`tail_wag = sin(tick·0.12)·0.25` idle.

### 9.2 Wolf (95) + ocelot (98)

Wolf: `wolf_model(state)`: base `wolf` / angry texture when angry /
`tame` texture when tamed (texture selection, one geometry) + collar
overlay (`PART_COLLAR`, `layer=2`, `wolf_collar` 26px band mapped to the
neck/head box unfold — pixel-derive which box). Sitting variant adjusts
tail base rotation ∝ health (vanilla behaviour, render-side only).
Ocelot: `ocelot_model(tamed,variant)` — wild `cat/ocelot`, tamed morphs
`cat/{black,red,siamese}` by `variant` (set at tame: rng `next_int_bound(3)`,
documented draw in bridge tame success). Both: tail up when following
(`tail_wag` small), head/ears from alpha. Sim: scheduler wrappers (§7.2),
heal/tame consts (§3.5), `try_tame` documentation mirroring §6.3 rolls.

### 9.3 Horse tame + ride decision (DECIDED: tame yes, ride control Wave 39+)

**Decision:** W5 lands tame state, bucking feedback, saddle/armor equip,
tempt/breed/heal/graze/herd wander — and **defers player-driven riding**
(mount, passenger offset, input coupling, dismount, camera) to Wave 39+
mechanics, which owns player input/gamemode/passenger systems.
Rationale: the bridge mirrors each animal into a temp `PlayerBody` for
collision; riding needs the *player* attached to the horse with
forward/strafe/jump sourced from live `Input` — none of that plumbing
exists, and building it inside an animals wave would fork player
mechanics owned by Wave 39 (plan:62-66 keeps non-animal mechanics there).
Attempt model (empty-hand interact §6.3): roll
`p = min(0.85, 0.25 + 0.05·tame_attempts)` (`tame_attempts+=1` per try,
reset on success); fail ⇒ `Bucked` event + outcome `Bucked` (sound
`mob.horse.angry`); success ⇒ tamed + `Tamed`. Food interacts also roll
once at the same p after heal/love application (documented in code).
Skeleton/zombie: `NotApplicable` (KD vs vanilla mount-tempter quirks).
Tests (I4 integration): seeded attempt sequence reaches tamed ≤40 tries,
`Bucked` emitted on the pinned failing seed, saddle/armor state equip.

**Derivation gate (I6, R3):** horse 128×128 unfold arithmetic per part
(body/head/legs/mane/ears/tail + markings/armor overlay occupancy),
wolf eye/collar-band pixels, cat tail/ear markers — same rules as §8.

## 10. I7 — play.rs integration · Owns `crates/mc189-game/src/play.rs` ONLY — **Batch C serialized (§Sequencing)**

### 10.1 Spawn showcase II

New env `CASCADE_SPAWN_ANIMALS2=1` (exact `"1"`; independent of W4 flag):
rabbit adult+baby, horse (variant from `CASCADE_ANIMAL_VARIANT=<u8>`
parse-fail⇒0, markings likewise clamped), donkey, wolf wild, ocelot wild,
squid, bat — at ±2.5/±5 offsets in the loaded centre chunk like W4
(`surface_y`), bat spawned +6 above surface (flight), squid at surface
(dry-flop labelled in T2; pool fixture is the headless arbiter).
`spawn_with_variant` used; schedulers installed (`tamed_scheduler` for
any tame-flagged debug spawns — none by default); `persistence_required`.
`CASCADE_KILLER_BUNNY=1` ⇒ showcased rabbit variant 7 + `entity.named`.
W4 showcase + its pinned tests unchanged when flag 2 off.

### 10.2 Tick + render

`tick_animals` → `tick_with_input{player_pos, held(tempt_item_for…),
sneaking}` (sneak from existing bind read). Events: all variants logged
under `animals_log` (`Died` always), sound via I8 mapper, incl. new ones.
`build_animal_mesh` dispatch extended per kind (§8–9 model fns; horse
coat/markings/armor args from render-state fields; wolf angry/tame/collar;
cat morph; bat `hanging`⇒body_pitch via pose helper; squid vel_y tilt):
per-kind `(tex_w,tex_h)` from `kind.params()` (§3.1) replacing hardcoded
64×32. Entity atlas built at **pitch 128** (§4). Probe line extended:
`cascade-animals: n=.. tick=..` + per-kind counts (additive suffix).

### 10.3 Right-click interactions (RMB `use_pressed`, before place/eat)

Pure helper `pick_animal(states, eye, dir, reach)->Option<u32>`: nearest
render-state AABB (pos ±eff dims… use params width/height, baby×
`growth_progress`-scaled approx via render `scale`… helper takes
`&AnimalWorld` states + params) intersected by ray ≤ `gamemode.reach()`,
unit-tested on fabricated states. On use-press: if picked && `can_act`:
`outcome = animals.interact(id, held_item(), sneak)`; apply outcome:
consume⇒decrement `hotbar_counts[selected]` **iff** no `CASCADE_TEMPT_ITEM`
override and slot id matches; `Milked/Sheared` log the §10.4 gives;
always log outcome under `animals_log`. If no animal picked ⇒ existing
place/eat paths bit-identical. Empty-hand = `held_item()` None when
selected slot count 0 or non-food block selected (non-food slots report
their block id — interacts will simply not match tables; documented).

### 10.4 Gives (milk/wool)

`Milked`: consume bucket; milk bucket is id 325 in 1.8.9 (same id, meta
distinguishes — our counts are id-only) ⇒ if the consumed slot *is* 325,
net count unchanged + log `gives=325(milk_bucket)`; override-mode ⇒ log
only. `Sheared`: log `gives=35(wool)` — **dropped** (no slot for a new id;
item entities/inventory = Wave 39+, KD#W5-1). Egg-throw hatch: not
implemented (D-e) — `LayEgg` remains event-only.

Accept: `cargo test -p mc189-game` green; env-off behaviour unchanged;
live captures filed by T2 (§12).

## 11. I8 — Sounds + reference doc + runbook G4 · Owns `crates/mc189-sim/src/animal_sounds.rs`, NEW `docs/waves/wave-05-animals.md`, `docs/waves/wave-02-fps-runbook.md` §8.1–8.2 ONLY

### 11.1 Sounds

Extend the W4 table to all 14 kinds × all events (incl. §3.4 new):
rabbit `mob.rabbit.{idle,hurt,death}` (Ambient/Hurt/Died; hop has no
event ⇒ None) · horse `mob.horse.{idle,hit,death}`, Bucked→`mob.horse.angry`,
Tamed→`mob.horse.idle` fallback MED · donkey `mob.horse.donkey.*` ·
mule → horse fallbacks (no mule keys, MED) · skeleton/zombie
`mob.horse.{skeleton,zombie}.*` · wolf Ambient→`mob.wolf.bark` (MED),
Hurt `mob.wolf.hurt`, Died `mob.wolf.death`, Tamed→`mob.wolf.whine` (LOW) ·
ocelot Ambient `mob.cat.meow`, Hurt `mob.cat.hitt`, Died→`mob.cat.hiss`
fallback LOW · squid **all None HIGH** (no keys) · bat
`mob.bat.{idle,hurt,death}` · Attack→attacker's Hurt key; Born/GrownUp/
Milked→Ambient key fallback or None with reason (cow milk ⇒ `mob.cow.say`
MED). Test: full-grid pin + every non-None name is a real `sounds.json`
key (soft-skip when tree absent, W4 test pattern extended).

### 11.2 Runbook §8.2 G4 radius-parameterization (Wave-4 owed docs task)

Parameterize the settled oracle by effective radius
**r = min(clamp(render_distance,2,32), 6)** (matches `effective_stream_radius`,
play.rs:519): loaded centre `(2r+1)²` chunks; **r=3 table** (49 chunks,
`vertices_desired=369012`, historical Wave-2/3 rows stay, labelled r=3);
**r=6 settle** (169 chunks, `vertices_desired=1137728`, current-tree
default-RD12 measurement). **Pin-RD3 certification rule:** a certifying
walk (§8.2 bound) must set render distance explicitly to 3 so the r=3
oracle applies; runs at any other RD are compared only against their own
r-row — cross-radius comparison is invalid and labelled INCONCLUSIVE.
Edit §8.1's hardcoded settle example + §8.2 G4 bullet + §9 table header;
classifier (`tools/stream_classify.py`) encodes G1–G3/D1–D2 only (G4 is
hand-checked) — no code change, state that in the edit.

### 11.3 `wave-05-animals.md`

Reference/runbook transcribing landed I3/I5/I6 tables (spawn ids, AABBs,
health, parts+dims+confidence, textures, foods/heal/tame, breeding
numbers, sounds, env hooks incl. `CASCADE_SPAWN_ANIMALS2`, live-capture
checklist per species, KD list). Disagreement with code = R4 finding.

## 12. Reviewers / testers / perf / docs / safety / verifier (21-role template)

- **R1** (I1+I2): block-atlas diff-empty; 42-sprite allowlist vs §1.3;
  pitch-128 rects; layer≥2 no-growth pin; PartPose additions default-0
  (W4 meshes byte-identical at zero pose — re-run W4 model tests).
- **R2** (I3+I4): `entities.rs` additive-only; §3.3 ctx defaults in both
  constructors; `can_despawn` untouched; draw-order audit (§6.1.6/8);
  deg↔rad; scheduler tables index-pinned; sitting ⇒ zero velocity;
  teleport threshold/draws; breeding sweep pair-consumption.
- **R3** (I5+I6): derivation-gate tables (own PIL decode, ≥1 part/species
  independently re-decoded, unfold fits incl. 128²/64×64); markings/armor/
  collar overlays present/absent by state; bat hang pose; squid tentacle
  ids; no RECALL dressed as CONFIRMED.
- **R4** (I7+I8): play.rs diff confined to animals/interact surfaces;
  env2-off bit-identical; RMB precedence (animal > place/eat) + consume
  rules; pick helper tests; I8 tables vs code; runbook edit = §11.2 only.
- **T1:** `scripts/gate.sh` (default + `--release`) + count reconciliation
  vs W4 settled **693**, zero lost, enumerate W5 tests.
- **T2:** adversarial re-runs (2 seeds; wrong food; dry squid; bat in open
  sky vs cave fixture headless; missing entity assets ⇒ boots no draws;
  killer bunny approaches player) + **live captures**:
  `CASCADE_SPAWN_ANIMALS2=1 CASCADE_ANIMALS_LOG=1` (+ per-species
  `CASCADE_TEMPT_ITEM` follow shots 391/396/349/352 as applicable),
  screenshots adult+baby rabbit, horse coats/markings, wolf (wild/tame
  via debug? interact in live is manual — capture wild + collar state
  via log), ocelot, bat flight; squid live shot labelled dry/PARTIAL if
  attempted (headless pool fixture is primary evidence) → `wave-05-t2.md`.
- **PERF1/PERF2:** release settled FPS 0 vs W4-5 vs W5-showcase animals;
  entity mesh verts (horse w/ overlays) + µs/entity; atlas build time at
  pitch 128; sim tick µs at 14 animals; >5% regression explained/reverted.
- **D1:** `docs/waves/wave-05-log.md`. **D2:** TODO/KD final (item-meta
  deferred: dye cycle, milk meta, wool colour; thrown-egg hatch; horse
  ride Wave 39+; baby linear scale; wolf teleport 32 candidate; squid
  dry suffocation; fullbright entities; model LOW rows → W6).
  **Safety:** `check_public_tree.py --history`, no assets in diff, F2
  audit. **Verifier:** `gate.sh` both profiles, stage table verbatim →
  go/no-go. Integrator rebuilds independently (plan gate #5).

## 13. Sequencing (≤6 concurrent, plan §4)

```
Batch A (parallel, disjoint): I1 atlas | I2 model core | I3 sim framework | I4 goals | I5 rabbit/squid/bat (+pig/sheep edits) | I6 horse/wolf/ocelot
Batch B (parallel):           I8 sounds (frozen §3.4/§11.1 only)
Batch C (serialized):         I4 integration tests (§7.3) → I7 play.rs (integrator confirms no in-flight play work) → I8 animals.md + runbook (§11.2 may land in B; animals.md needs I5/I6 tables)
Then: R1–R4 → fix/re-review → T1,T2 → PERF1,PERF2 → D1,D2 → Safety → Verifier → integrator
```
Cross-agent contracts are frozen in §3 — Batch-A agents code against this
spec without waiting on each other's internals. `lib.rs` edits: each
owner adds disjoint one-line `pub mod` declarations.

## 14. Exit gate (all required; integrator signs — no self-certification)

1. `scripts/gate.sh` exit 0 default + `--release` (Verifier table in-tree);
   clippy `-D warnings` clean on mc189-render/sim/game.
2. Tests ≥ **693 + new Wave-5 tests, zero lost**; §7.3 headless scenarios
   green (T2 re-run, ≥2 seeds): hop, horse tame/bucked seeded, wolf
   tame/sit/follow/teleport/angry/prey, ocelot flee/sneak/tame/hunt,
   squid oscillation, bat hang/fly, breeding→born→grown, interact
   outcomes, determinism.
3. **Live evidence:** `CASCADE_SPAWN_ANIMALS2=1` run shows rabbit/horse/
   donkey/wolf/ocelot/bat with correct textures/models wandering (T2
   screenshots in `wave-05-t2.md`); squid evidence = headless pool +
   labelled live attempt; W4 showcase regression shot; env-off unchanged;
   runbook §8.2 G4 parameterization in-tree (§11.2).
4. R1–R4 PASS (or fix + re-review); PERF numbers recorded; D1/D2/Safety
   artifacts in-tree; `check_public_tree.py --history` PASS.

## 15. Risks / open approximations (recorded, not hidden)

- **R-1 Horse derivation at 128² is the wave's biggest unknown** (body/
  neck/mane unfolds, markings/armor overlay occupancy). Mitigation: §9
  derivation gate + layer-2 overlay reuse of core boxes; W6 screenshot
  arbiter still owns pixel parity — W5 claims plausible models.
- **R-2 Bat/squid movers vs `move_entity`:** flight vel ≤0.3/t with Y→X→Z
  sweep should not tunnel, but hang-snap + ceiling probe is new bridge
  code — T2 adversarial ceiling/floor fixtures own it.
- **R-3 Positions-only ctx:** prey/mate targeting is bridge-computed
  (§3.3) because goals can't see kinds/ids; damage application resolves
  "nearest to ctx.target ≤1.0" — ambiguous when animals stack; tests use
  separated fixtures, KD-note the ambiguity.
- **R-4 PartPose/SpeciesParams field additions break exhaustive literals
  across crates** — owners listed per file (§5, §8.4, §9); R1/R2 grep.
- **R-5 Vanilla numbers are RECALL candidates** (teleport 32 vs 48,
  horse heal/tame curves, wolf prey list, growth linearisation): frozen
  here as *our* deterministic rules, KD-listed in D2, revisited only
  with golden evidence. Mule sterile / undead untameable are simplifications.
- **R-6 Interaction reach:** item meta (damage) doesn't exist in stacks
  (dye cycle substitute, milk meta loss §10.4); real inventory Wave 39+.
- **R-7 W4 exceptions carried:** competitor-blocked bound certification
  (runbook parameterization §11.2 is the W5-closable part; a certifying
  RD-pinned walk still needs a competitor-free window — PERF/T2 attempt,
  labelled honestly either way).
