# Wave 6 — Animals III: mooshroom · natural spawning · screenshot-compare arbiter · polish

Status: **SPEC — blocks implementers until integrator launches.** Plan:
`docs/PLAN_100_WAVES.md:57-66` (Waves 4–6 = ALL 1.8.9 animals; Wave 6 =
mooshroom + variants polish, natural spawning, screenshot-compare). Prior:
`wave-04-spec.md` §§12–13, `wave-05-spec.md` header/§14, `wave-05-log.md`
§5/§7, KD#20/#24/#27/#28. Template = plan §Per-wave (21 roles).
Hard gates: **I7 (`play.rs`) is Batch C serialized** — starts only after Batch-A
render+sim land and integrator confirms no in-flight `play.rs` work.
No commits; no parallel cargo; `CARGO_BUILD_JOBS<=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`; concurrency cap ~6.
**Frozen decisions:** (D-a) Natural spawning **env-gated OFF by default**
(`CASCADE_NATURAL_SPAWN=1`, §10) — default-on waits for persistence/save
waves, so cert/FPS scenes gain no animals. (D-b) Mooshroom shearing **keeps it a
mooshroom** (§6.3, MED) — W4 §13 sketch "shear ⇒ cow" explicitly
overridden (§15 R-1). (D-c) Screenshot arbiter is **coarse by design** (§11.3): live
silhouette aspect + texture-palette match, never pixel-diff vs
Mojang (no Mojang binaries, F1). (D-d) Carried cert reruns are
**attempted-or-labelled** (§12) — competitor-blocked INCONCLUSIVE passes the gate,
unattempted cert fails it.

## 1. Inventory (verified 2026-12-15, specifier reads/decodes)

### 1.1 Sim (`crates/mc189-sim/src/{animals,animal_goals,entities,animal_sounds}.rs`)
- `AnimalKind` = 14 kinds (`animals.rs:157-235`, spawn-id order Bat65 Pig90 Sheep91
Cow92 Chicken93 Squid94 Wolf95 Ocelot98 Horse-family100
Rabbit101), `all()->[AnimalKind;14]`; canonical `SpeciesParams` single-home in
`animals.rs` (W5 dedupe landed: legacy files re-export). `AnimalState`
has all W5 fields
(tamed/sitting/variant/markings/saddled/armor/collar14/cooldown/growth/parent/attempts/wool-regrow/hanging).
- Bridge: probes (`in_water`, grass id2 below, `ahead_blocked` solid-or-liquid 1.0
ahead, `ceiling_dist`≤16) → scheduler → temp-`PlayerBody` mirror
into frozen `move_entity`; gravity `(vy−0.08)·0.98`, liquid `vy·0.8−0.02`, jump
0.42, `walk_phase+=dist·5.2`, panic 30t, teleport >32,
growth/wool/angry, breeding sweep, despawn via untouched `can_despawn`
(1×`next_int_bound(800)` iff `!persistent && 32<d≤128`, spawn order;
tamed⇒persistent/no-draw). `tick()` delegates `tick_with_input{pos,held,sneaking}`.
`interact()` W5 precedence incl. sheep-shear, bucket/cow-Milked.
- Goals: `species_scheduler`/`tamed_scheduler` index-pinned (rabbit 12 post-C2; cow
row via `build_scheduler`
Swim/Panic/MateNear/Tempt/FollowParent/WanderLand/IdleLook/WatchClosest{6}, Graze
sheep-only). `WanderLand` repicks+vel0 on `ctx.ahead_blocked`.
`AttackOnCollide` lives in `entities.rs` (hostiles share — W6 must NOT edit it, §7).
- Spawn primitives in `entities.rs:775-835`: caps
monster70/creature10/**water5**/ambient15, `spawn_caps(e)=floor(base·e/289)`,
`spawn_position_valid(light,24..=128)`, `can_despawn`. **Water cap discrepancy:**
brief said 15; tree value **5** (Agent-17, later-version 15 rejected
— §15 R-6).
- `MOB_TABLE` MushroomCow 96=0.9×1.3 (`entities.rs:513`) already tabled; no
`AnimalKind::Mooshroom` yet. Sim deps = core+java-math+nbt only (**no
worldgen dep** — spawn table keys raw `u8` via core `BiomeId`, F4).
- Tests: `tests/animals.rs` #`baby_pig_halved_aabb_follow_parent_inert_wave4` (:373)
still asserts Wave-4 inert-parent — superseded live by
`animals_wave5.rs` #13; successor edit owed (§7.3, I4).

### 1.2 Render (`crates/mc189-render/src/{atlas,model,model_*}.rs`)
- `build_entity_atlas(dir,128)`; allowlist = **42** sprites, mooshroom excluded
(`atlas.rs:270`); 43 cells→7×7→1024². Adding mooshroom = 44 cells,
still 7×7/1024². Oversize `Skip`/missing soft-skip frozen.
- `model.rs`: frozen `PartBox`/`PartPose` (+W5 `body_pitch`/`tail_wag`), ids 0..28,
one `tex_w/h` per mesh, `layer1` growth/`layer≥2` no-growth,
painted-front `Ry(π)`, shading +Y255 −Y128 ±Z204 ±X153, `light=[15,15]`.
Pig/sheep/cow/chicken duplicated value-pinned
`model.rs`↔`model_pig_sheep.rs`/`model_cow_chicken.rs`.
- LOW arbiter list (KD#20/#24): cow udder slab (1 pink px (63,0) outside union);
chicken legs + col-36 line (5px); sheep 2×6 strip cols50-51 rows8-13
+ ears omitted; horn tilt Rz∓0.35 RECALL; baby head-ratio ×1.35 unexpressible (no
head scale); horse neck/muzzle/ears/tail LOW-MED placements + (80,0)
plate omitted; rabbit placements LOW + hind-leg identities + remnant; bat wing
remnant 107px; wolf body/tail split ambiguity + tail-droop (play
hardcodes `health_frac=1.0`); ocelot snout omission + FR/BR leg anomaly. Squid clean
1208/1208 (capture-only); pig snout HIGH (excluded).

### 1.3 Mooshroom texture (specifier PIL decode 2026-12-15 — ground truth over brief sketches)
`entity/cow/mooshroom.png` is the **only** mooshroom texture on disk: **64×32, 1637
opaque px, bbox 0–63/0–31, alpha byte-identical to `cow/cow.png`
(0 alpha-diff px)**. Colour diff = 1090px pure recolor: browns
(63,48,36)/(53,42,31)/(67,53,37)→reds
(160,15,16)×532/(148,14,15)×398/(168,16,18)×153;
greys/pinks/hoof/black unchanged; only 5 new colours. Frozen consequences: (1)
**1.8.9 = red mooshroom only** — brown variant + lightning red↔brown
are 1.13+ (HIGH). (2) Cap boxes **must reuse claimed rects** (no unclaimed alpha;
cow sweep found only stray (63,0)) — caps are RECALL-LOW geometry
sampling red body rects, gated §8. (3) Brief's "white spots" **do not exist** in
1.8.9 tex (body-top non-red = shared grey patches 129/161/179,
46/120px) — proceed on pixels.

### 1.4 Sounds (`sounds.json` 246 keys, verified)
Cow = exactly `mob.cow.{say,hurt,step}`; **no `mob.mooshroom.*` keys** — mooshroom shares cow keys (HIGH). `animal_sounds.rs` maps 14 kinds×events, no playback (Wave 72 owns audio).

### 1.5 `play.rs` facts constraining I7
Showcases `CASCADE_SPAWN_ANIMALS=1` (5) / `…2=1` (8, killer-bunny variant7+named, bat+6, squid dry), `CASCADE_TEMPT_ITEM`,
`CASCADE_ANIMAL_VARIANT/MARKINGS` (clamped at plan; startup log prints raw — R4-1),
`CASCADE_ANIMALS_LOG=1`; all spawns `persistence_required=true`
via `surface_y` (:878). `tick_animals(sneaking)` (:2494)→`tick_with_input` (sneak
from existing bind — ocelot live); `Born` appends/`Died` retains
`animal_ids`, silent despawn leaves stale ids (R4-2, filtered by `get`).
`build_animal_mesh` exhaustive 14-arm (:1249). Adapter sources:
`VoxelWorld.store` (pub) implements
`WorldAccess{block,biome,sky_light,block_light,is_chunk_loaded,height_at}`;
`TerrainGenerator::biome_grid()` held
in play field `generator`; `desired_chunks(centre,effective_stream_radius≤6)`
(:526/:1609). **No biome/light on `BlockWorld`** — adapter is new
(§3.5).

### 1.6 Biome spawn-data availability (I6's key finding)
`mc189-worldgen/src/biome.rs`: `BiomeInfo` = **exactly 8 fields**
(name/temp/rain/base_h/var_h/top/filler/category) ×61 biomes;
`biome_info()`+`BiomeGrid::biome_at()` exist. **No spawnable-creature lists exist
anywhere in worldgen** (grep-verified) ⇒ W6 table lives in **sim**
(`animal_spawn.rs`, raw-u8 keyed, §9); worldgen untouched (8-field contract frozen
elsewhere).

### 1.7 Carried gate state (re-verified now, supersedes W5-log-time gaps)
Runbook §8.2 G4 **landed** (`wave-02-fps-runbook.md:542-580`, r-parameterized, grep-verified) — verify-only, no edit owed.
`wave-05-animals.md`/`-perf2`/`-verifier` exist; settled count **803 zero-lost**,
both gates exit 0. Still owed: bound+bare cert (competitor-blocked
INCONCLUSIVE in PERF1+PERF2-W5); in-code doc fixes — rabbit
`model_rabbit_squid_bat.rs:35` still "864/898"+remnant "34px" (true **854/898,
44px**,
rows15/20/24), horse `model_horse_wolf_ocelot.rs:27` "alpha-identical (4620)" false
for chestnut (**4627px, +7 row68 cols{2,3,4,51–54}**,
specifier-recounted); `tests/animals.rs` successor (§7.3); R4-1/R4-2 minors (§10.4).

## 2. Frozen invariants
**F1** No Mojang assets committed. **F2** `Vertex`32B, `Renderer` sigs, `Mesh`, block-atlas, `can_despawn` RNG contract (per living non-natural animal), `MOB_TABLE`, `move_entity` — unchanged; additive-only fields/variants/files. **F3** No f64-order change in worldgen/noise/player. **F4** MSRV 1.74, no new deps (sim gains **no** worldgen dep), no threads. **F5** One
`JavaRandom`/`AnimalWorld`; spawn draws use director's **own** stream (§3.5)
except documented `spawn()` chicken-egg draw; new goal logic draws **zero** RNG.
**F6** NEAREST/no-mip entities. **F7** Goal-native speed candidates;
tests assert state/displacement. **F8** `MOOSHROOM_PARAMS` only in `animals.rs`;
legacy files re-export only.

## 3. Frozen cross-agent types
### 3.1 Mooshroom kind/params (I3 `animals.rs`)
```rust
AnimalKind::Mooshroom // appended after Wolf; MOB 96, 0.9x1.3, tex 64x32; all()->[AnimalKind;15] spawn-id order
pub const MOOSHROOM_PARAMS: SpeciesParams = SpeciesParams{ kind:Mooshroom, spawn_type:96, width:0.9,height:1.3,health:10.0,
 walk_speed:0.21,panic_speed:0.34,tempt_foods:&[296],fall_clamp:0.0,baby_scale:0.5,mover:Land,breed_foods:&[296],
 prey_kinds:&[],aggro_range:0.0,heal_foods:&[],tame_item:None,tame_chance:0.0,tempt_requires_sneak:false,growth_ticks:24000,tex_w:64,tex_h:32 };
```
### 3.2 Interact additions (I3; outcomes appended — I7/I8 update exhaustive matches)
```rust
pub const ITEM_BOWL:u16=320; pub const ITEM_RED_MUSHROOM:u16=40; pub const ITEM_MUSHROOM_STEW:u16=282;
Stewed{consume:bool}, MooshroomSheared{consume:bool} // appended InteractOutcome variants
pub fn ids(&self)->Vec<u32> // AnimalWorld, spawn order (I6 counts via this)
```
Events reuse: stew queues `Milked{id}`, mooshroom-shear queues `Shear{id}` (play/I8
distinguish by kind — documented reuse, no new event).
### 3.3 Walk bounds + probes (I3 `animals.rs`/`entities.rs` additive)
```rust
pub struct WalkBounds{pub min_x:f64,pub max_x:f64,pub min_z:f64,pub max_z:f64}
AnimalTickInput += pub walk_bounds:Option<WalkBounds>      // appended; tick()=>None (bit-identical W5)
AiContext += pub ahead_out_of_bounds:bool                  // appended, default false both ctors
AnimalRenderState += pub health_frac:f32                   // clamp(health/params.health), filled in render_states
```
Bridge: `ahead_out_of_bounds` = bounds ∧ `pos+fwd(yaw°)·2.0` outside rect
(pre-scheduler). Tamed-teleport dest xz clamped to rect inset 1.0 when
bounds set (degenerate rect ⇒ skip).
### 3.4 Model core (I2 `model.rs`)
Appended ids `PART_MUSHROOM_1=29,_2=30,_3=31` (body-attached, **not** head-group);
`pub const TEX_MOOSHROOM:&str="entity/cow/mooshroom";` `PartPose +=
head_scale:f32` (Default 1.0; builder scales head-group points about `PART_HEAD`
pivot before head yaw/pitch; non-finite/≤0⇒1.0; **1.0 ⇒
bit-identical**, pinned). Batch-A helpers keep 1.0; Batch-C may set baby 1.35 with
evidence (§8.2).
### 3.5 Spawn director (I6 NEW `crates/mc189-sim/src/animal_spawn.rs`)
```rust
pub trait SpawnWorld{ fn spawn_block_id(&self,x:i32,y:i32,z:i32)->u16; fn spawn_biome_raw(&self,x:i32,z:i32)->u8;
  fn spawn_light(&self,x:i32,y:i32,z:i32)->u8; fn spawn_chunk_loaded(&self,cx:i32,cz:i32)->bool; } // light=combined 0..=15
#[derive(...)] pub enum SpawnCategory{Creature,WaterCreature,Ambient} pub struct SpawnEntry{pub kind:AnimalKind,pub weight:u32,pub min_group:u8,pub max_group:u8} pub fn biome_spawn_list(biome_raw:u8,cat:SpawnCategory)->&'static [SpawnEntry]; pub fn spawn_category(kind:AnimalKind)->Option<SpawnCategory>; // None: Mule,SkeletonHorse,ZombieHorse pub struct SpawnDirector{/*own JavaRandom*/} impl SpawnDirector{ pub fn new(seed:i64)->Self; pub fn tick(&mut self,a:&mut AnimalWorld,w:&dyn SpawnWorld,player_pos:[f64;3],loaded_chunks:&[(i32,i32)])->Vec<u32>; }
```
Algorithm/draw-order §9.2, validity §9.3, table §9.4.
### 3.6 Pose-shot envs (I7 `play.rs`)
`CASCADE_POSE_SHOT=<kind>:<adult|baby>` (15 lowercase kinds; unknown⇒off+log) ·
`CASCADE_POSE=<idle|walk|graze|sit|hang|fly|swim>` ·
`CASCADE_POSE_YAW_DEG=<f32>` · `CASCADE_POSE_SHOT_EXIT_TICKS=<u64>` (default 40,
0=never) · `CASCADE_SPAWN_ANIMALS3=1` · `CASCADE_NATURAL_SPAWN=1`.

## 4. I1 — Atlas (owns `crates/mc189-render/src/atlas.rs` ONLY)
Insert `"entity/cow/mooshroom"` sorted (after `entity/cow/cow`): **43 sprites**, doc 42→43; signature/policy/body unchanged. Tests: synthetic set + pitch-128 non-overlap incl. mooshroom rect `[x,y,64,32]` (44 cells still 1024²); real-tree soft-skip →43 names. Accept: `cargo test -p mc189-render atlas` green, block path diff-empty (R1).

## 5. I2 — Model core (owns `crates/mc189-render/src/model.rs` + `lib.rs` mod line ONLY)
Append §3.4. Tests: `head_scale=1.0` bit-identical W5 meshes; 1.35 moves only head-group verts about head pivot; guards; mushroom ids not in head-group; `fits_in_texture` mooshroom ids. Literal updates owned:
`quadruped_pose`/`chicken_pose` here; every other `PartPose{…}` literal by I5/I6
(§8/§9, R1/R2 grep-audit). Accept: render suite green.

## 6. I3 — Sim III (owns `animals.rs` NEW-code, additive `entities.rs` §3.3,
`lib.rs` line)
**6.1 Kind/params/`ids()`** (§3.1/§3.2): spawn-size test extended to 15 kinds vs
MOB_TABLE; no new `AnimalState` fields (variant always 0).
**6.2 Bounds bridge** (§3.3): probe, teleport clamp, `health_frac`; `tick()`⇒`None`
bit-identical (seeded scenery pins unchanged).
**6.3 Mooshroom interacts** — inserted **after** sheep-shear, **before** bucket/cow,
first-match: (a) shears359+adult ⇒
`MooshroomSheared{false}`+queue `Shear`, **no persistent state** (repeatable; regrow
timer = documented simplification KD); baby⇒`None`. (b)
bowl320+adult ⇒ `Stewed{true}`+queue `Milked`; baby⇒`None`;
bucket+mooshroom⇒`NotApplicable` (cow-only category, frozen). (c) wheat falls to
existing
foods path (love/grow) — zero new code. Confidence frozen: bowl→stew HIGH,
drops-5-red MED, stays-mooshroom MED, no-bucket MED (§15 R-1).
Dead/missing/squid/bat unchanged.
Accept: `cargo test -p mc189-sim animals` green; W4/W5 in-file tests touched only
where §3.3 appends force (R2 diffs).

## 7. I4 — Goals III + Batch-C tests (owns NEW additions in `animal_goals.rs`,
`lib.rs` line; Batch C: NEW `tests/animals_wave6.rs` +
`tests/animals.rs` successor ONLY)
**7.1 Edge-aware wander (KD#27 goal half):** `WanderLand`+`HopMove` treat
`ctx.ahead_out_of_bounds` exactly like `ahead_blocked` (shared repick, vel 0
that tick, bout frozen). Bounds **loaded area only** — loaded-terrain cliff falls
stay vanilla (§15/D2 amends KD#27 text).
**7.2 Ridge stall (KD#28) — NEW `PreyAttack` goal in `animal_goals.rs`:** replaces
`AttackOnCollide` in wolf(wild+tamed)+ocelot(wild+tamed) rows
**only** (same indices; `entities::AttackOnCollide` verbatim for hostiles/W39).
Semantics = AttackOnCollide (target→move, melee≤2.0, 20t cd,
`damage_dealt`) + stall tracker: `dist<last−0.05⇒since=0 else since+=1`;
`since>200⇒cooldown_until=tick+100`, reset, vel0; `can_use` false in
cooldown. **Zero RNG draws.** Mooshroom scheduler row = cow row exactly (no Graze).
**7.3 Batch-C tests (serialized, §13):** `animals_wave6.rs` (flat/pool/cave +
bounds-rect-over-flat + 3-block ridge fixtures): mooshroom
settle/wander/tempt296/breed→baby-with-parent/bowl⇒`Stewed`+`Milked`-queued/shear⇒`MooshroomSheared`+`Shear`-queued
**×3 stays
Mooshroom**/bucket⇒`NotApplicable`; edge: confined 600t inside rect (never exits),
`None`-bounds control crosses; ridge: wolf no damage first 200t,
cooldown ≥100t suppressive, flat control kills ≤50t; determinism ×2 seeds incl.
zero-new-draws pin. **Successor edit:** rename
`…inert_wave4`→`…follows_live_parent_wave6`, keep halved-AABB asserts verbatim,
replace inert-speed assert with live-parent (first-active-tick
velocity toward mother > walk speed; mirrors `animals_wave5.rs` #13, untouched).
Accept: sim suite both files green.

## 8. I5 — Mooshroom model + arbiter fixes W4/W5 (owns NEW `model_mooshroom.rs`; sim
`animal_cow_chicken.rs` re-export line only; Batch C2:
`model_pig_sheep.rs`,`model_cow_chicken.rs`,`model_rabbit_squid_bat.rs` geometry +
`model.rs` pig/sheep/cow/chicken tables [serialized transfer §13])
**8.1 Batch A:** `mooshroom_model()`: cow geometry (head 8,8,6@(0,0); horns
1,3,1@(22,0); body 12,18,10@(18,4) `Rx(−π/2)`; legs 4,12,4@(0,16); udder
5,6,1@(52,0) LOW; muzzle painted on head — no snout box) cloned at `TEX_MOOSHROOM`,
plus caps `PART_MUSHROOM_1..3` **candidate RECALL-LOW** (3 small
back boxes sampling body-top rect (28,4); I5 derives sizes/placements, document).
**Derivation gate (R3):** own PIL decode vs §1.3 (alpha-identical,
browns→reds, per-rect occupancy/colours, cap-rect spot distribution); caps ship
**only if colour-supported**, else caps=∅+KD painted-only — never
silent. `mooshroom_pose`=cow fields (`head_scale` 1.0). Sim: one-line `pub use
…MOOSHROOM_PARAMS` in `animal_cow_chicken.rs`. Tests:
parts/texture/fits/mesh-counts.
**8.2 Batch-C2 arbiter fixes (evidence-gated §11.3):** fix only
harness/extent-proven-wrong parts, before/after metrics into derivation tables,
`model.rs`+`model_*` copies together (`tables_match`): cow udder, chicken
legs/col-36 disposition, sheep strip/ears disposition, horn tilt, rabbit
placements/hind-legs/44px remnant, bat wing remnant, baby `head_scale` 1.35 iff
side-extents support. Squid/pig-snout: capture-only.

## 9. I6 — Spawn director + horse/wolf/ocelot arbiter (owns NEW `animal_spawn.rs`,
`lib.rs` line; Batch C2: `model_horse_wolf_ocelot.rs` geometry
hunks only)
**9.2 Frozen algorithm** (per tick; categories Creature→Water→Ambient): (1)
`/monster` omitted (no hostiles W6). Eligible := caller `loaded_chunks`
(sorted-unique) filtered `spawn_chunk_loaded` ∧ centre-dist₂D∈[24,128] (centre
`(cx·16+8,cz·16+8)` — our 2D rule, KD). (2)
`caps=spawn_caps(eligible.len())`; counts via `ids()`+`spawn_category`;
count≥cap⇒skip (**no draws**). (3) Attempt ≤1/category: chunk
`next_int_bound(n)`, x then z `next_int_bound(16)`; empty biome list⇒stop. (4)
Weighted pick `next_int_bound(Σw)` table-order walk. (5) Group: `min`
if min==max else `min+next_int_bound(max−min+1)`. (6) Member0@(x,z); #i>0 ≤3 tries
(fresh x,z; bat +y draw §9.3), first valid spawns. (7)
`spawn_with_variant`+install `species_scheduler`, `persistence_required=false`
(natural despawn existing). Variant draws **only on spawn**, member
order, post-validation: Horse coat `next_int_bound(7)` then markings
`next_int_bound(5)`; Rabbit `next_int_bound(7)` (0..6, never killer); else 0/0.
Return ids in order.
**9.3 Validity:** Land
(pig/sheep/cow/mooshroom/chicken/rabbit/horse/donkey/wolf/ocelot): chunk loaded;
top-down ground = first non-air; ground∈{2}
default, rabbit/horse/donkey {2,12}, mooshroom {110,2} (id78 snow⇒cell below);
feet+head air; `spawn_light(feet)≥9` ∧
`spawn_position_valid(true,dist3D)`. Squid: highest water cell y∈[46,62], above
air-or-water, ring, no light rule. Bat: y=`next_int_bound(64)`/try,
feet+head air, `light≤3`, ring, **no ceiling rule** (KD). Confidence:
ring/light≥9/46–62/bat≤3&y≤63 MED-HIGH; sand/mycelium allowances RECALL-LOW.
**9.4 Biome table (frozen ours; weights/groups RECALL-LOW-MED, tests pin THIS):**
families plains{1,129} savanna{35,36,163,164} desert{2,17,130}
forest{4,18,132} birch{27,28,155,156} taiga{5,19,32,33,133,160,161}
coldtaiga{30,31,158} snow{12,13,140} jungle{21,22,149} jungleedge{23,151}
swamp{6,134} exthills{3,20,34,131,162} beach{16,25,26} river{7,11} ocean{0,10,24}
mesa{37,38,39,165,166,167} mushroom{14,15} roofed{29,157} dead{8,9}
(=61). Creature (w,min–max): plains/savanna sheep12·4 pig10·4 chicken10·4 cow8·4
horse5·2–6 donkey1·1–3; desert rabbit10·1–3 horse5·2–6 donkey2·1–3;
forest pig/sheep/chicken/cow as plains; birch forest+rabbit10·1–3; taiga sheep12
pig10 chicken10 wolf5·1–4; coldtaiga wolf5·1–4 sheep12 rabbit10·1–3;
snow rabbit10·1–3 sheep12·4; jungle chicken10·4; jungleedge chicken10·4
**ocelot2·1–2**; swamp forest-set; exthills sheep12 chicken10 cow8; mesa
rabbit10·1–3; mushroom **mooshroom8·4–8**; roofed pig10·4 wolf5·1–4;
beach/river/ocean/dead ∅. Water: ocean+river squid10·1–3 else ∅. Ambient:
bat10·1–8 **all** families (RECALL-LOW incl. mushroom/ocean). Never natural:
mule/skeleton/zombie/killer (category `None`). HIGH rows:
mooshroom↔mushroom-only, ocelot↔jungle/edge, squid↔water.
**9.5 Batch-C2 fixes (evidence-gated):** horse neck/muzzle/ears/tail + (80,0) plate
disposition; wolf split only if extents discriminate (else KD
stands); ocelot snout/leg anomaly. Derivation row + before/after extents each.
In-file tests: 61-id family coverage/no-panic; seeded fixture sequence
pinned (ring/light/ground/cap/squid-band/bat-dark/mushroom-only/desert-sand);
determinism ×2.

## 10. I7 — play.rs (owns `play.rs` ONLY, **Batch C serialized**)
**10.1 Mooshroom:** `build_animal_mesh` +1 arm; `CASCADE_SPAWN_ANIMALS3=1` adult+baby @centre±2.5x, facing centre, persistence. Gives:
`Stewed`⇒consume bowl iff slot matches∧no tempt-override, log
`gives=282(mushroom_stew)`; `MooshroomSheared`⇒log `gives=40(red_mushroom)x5
dropped`.
**10.2 Natural spawn + bounds:**
`CASCADE_NATURAL_SPAWN=1`⇒`SpawnDirector::new(seed^0x53504157)`; in `tick_animals`
**before** `tick_with_input`:
`SpawnWorld` adapter over `&VoxelWorld` (block=`store.block`, biome=`store.biome`,
light=max(sky,block), loaded=`is_chunk_loaded`); loaded
list=`desired_chunks(stream_centre,stream_radius)`∩loaded sorted; ids appended
`animal_ids`; log `cascade-spawn: kind=.. pos=..` under `animals_log`.
Walk bounds **every** tick (independent env): rect of that loaded-desired set
(empty⇒`None`). Env-off ⇒ director unused, zero draws, bit-identical
(pinned).
**10.3 Pose-shot (§3.6):** parse once in `new()`; specimen
@centre+[0,surface_y,4.0], yaw=`POSE_YAW_DEG`, persistence, scheduler; player forced
`[8.5,surface_y+1.62,8.5]` yaw0/pitch0 each frame (input ignored); pure
`pose_override(state,pose)->state` in render loop: walk⇒`walk_phase=2.0`,
graze⇒`head_pitch=0.85`, sit⇒`sitting=true`, hang⇒`hanging=true`,
fly⇒`hanging=false`, swim⇒`vel_y=0.05`, idle/mismatch⇒identity. Once-line
`cascade-pose-shot: ready kind=.. pose=.. yaw=..`; exit after `…_EXIT_TICKS` ticks
(0=never). Tests: env tables, `pose_override`×7, 15
kind-names+garbage.
**10.4 Carried minors:** R4-1 log **clamped** variant/markings; R4-2 prune
`animal_ids` with `get()==None` atop `tick_animals`; wolf pass
`state.health_frac` (was 1.0) — `collar_color` tint stays documented LIMIT.
Accept: `cargo test -p mc189-game` green; new envs off ⇒ bit-identical (R4).

## 11. I8 — Sounds + harness + docs (owns `animal_sounds.rs`, NEW
`tools/pose_shot.py`, NEW `tools/compare_animals.py`, NEW
`docs/waves/wave-06-animals.md`, doc-line edits ONLY in rabbit/horse model headers
§11.4)
**11.1 Sounds:** Mooshroom=cow rows: Ambient `mob.cow.say` (key DIRECT/assign
FALLBACK MED), Hurt `mob.cow.hurt` (DIRECT/MED), Died `mob.cow.hurt`
(FALLBACK MED, mirrors cow), Milked(stew)→`mob.cow.say` MED,
Shear(mooshroom)→`mob.cow.say` FALLBACK LOW. Tests: 15-kind grid + every non-None ∈
`sounds.json` (soft-skip absent).
**11.2 `pose_shot.py`** (stdlib+PIL, `fps_harness` precedent): per shot launch
release binary own-process with §3.6 envs, wait `ready` stderr line,
screenshot **own pid's window only** (X11 `xwininfo`/`import -window`, T2-W5 method;
foreign windows never touched), await exit, save
`/tmp/opencode/pose-shots/<kind>_<age>_<pose>_yaw<deg>.png`. Set (frozen, ≈47): 15
kinds adult/idle/yaw{0,90}; babies
pig/sheep/cow/mooshroom/chicken/rabbit/horse idle/yaw90; walk pig/cow/horse/wolf
yaw90; graze sheep/horse/rabbit yaw90; sit wolf/ocelot yaw90; bat
hang+fly yaw90; squid swim yaw90; cow+mooshroom extra yaw{45,180,270}. No
display⇒non-zero exit, Rust extents (§11.3b) fallback labelled.
**11.3 `compare_animals.py`→`wave-06-pose-report.md`:** (a) mask=centre-ROI px
dist>24 from corner-median bg; aspect vs frozen memory table ±15%
(front/side: pig .71/1.14 sheep .48/.95 cow .50/.69 mooshroom .50/.69 chicken
.43/.50 rabbit .55/.9 horse-family .45/1.5 wolf .5/1.1 ocelot .45/1.0
squid .9/.8 bat .8/.7 — RECALL-LOW tripwire); palette=top-5 colours of species'
runtime texture (driver-read)×shading{1,.8,.6,.51}±12, PASS≥0.50 mask
px. Per-kind PASS/FAIL/LIMIT table. (b) Rust extent tests (I5/I6 Batch C2):
zero-pose projected extents vs same table — where part fixes get teeth;
screenshots corroborate binding/palette.
**11.4 Doc corrections (doc lines only):** rabbit 864→**854/898**, remnant
34→**44px**; horse alpha-sentence→chestnut caveat (**4627, +7px row68**) +
"18 files"→"15+3 armor". `wave-06-animals.md`: 15-kind reference transcribed from
landed code (incl. stew/shear, §9.4 pointer, envs, KD list);
disagreement=R4 finding.

## 12. Reviewers/testers/perf/docs/safety/verifier (21 roles)
**R1**(I1+I2): 43-allowlist vs §1.3; block diff-empty; `head_scale`1.0 bit-identical. **R2**(I3+I4): `entities.rs` additive-only; `can_despawn` untouched; interact precedence incl. §6.3 insertions; bounds math; `PreyAttack` zero-draws/indices; successor diff minimal. **R3**(I5+I6): independent mooshroom PIL re-decode (≥1 rect + alpha-identical recount); cap gate honesty; §9.4 61-coverage + §9.2 draw audit + validity fixtures; fix-evidence rows. **R4**(I7+I8): play confined; envs-off bit-identical; adapter honesty (biome/light/loaded sources); `pose_override` tests; harness own-window only; thresholds frozen; doc hunks doc-only. **T1:** `gate.sh` both profiles, counts vs **803** zero-lost, enumerate W6 tests. **T2:** adversarial (bounds-None control, ridge re-run, mooshroom baby/bowl/shear×3, missing-assets boot, garbage pose envs) + **live natural-spawn demo** (`CASCADE_NATURAL_SPAWN=1 CASCADE_ANIMALS_LOG=1`, ≥3min: ≥1 spawn ≥24 blocks logged w/ kind+pos + screenshot) + pose set (§11.2) →
`wave-06-t2.md`.
**PERF1:** bound-cert rerun **iff** competitor-free+load1<2 window (poll ≥8min; W5
pids 50795/202963 may differ — never touch) else
INCONCLUSIVE-contended; RD3 pin per runbook G4 (verify-only, landed); spawn-tick µs
+ pose cost. **PERF2:** bare/debug + legacy G5 attempt (same
precondition/labelling); 0-vs-natural settled FPS if window allows; >5%
explained/reverted.
**D1:** `wave-06-log.md`. **D2:** TODO/KD — mooshroom MED semantics, spawn RECALL
list, bat-no-ceiling-rule, bat floor-clamp accept-as-KD (W5-R2-C3
recorded), hearts skipped (no particles until renderer waves), KD#27 amended
(loaded-edge), KD#20/#24 per arbiter, #26 saddle stands, cert honest.
**Safety:** `check_public_tree.py --history`, no assets, F2/F5/F8 audit.
**Verifier:** both-profile stage tables verbatim→go/no-go; integrator
rebuilds independently.

## 13. Sequencing (≤6 concurrent)
```
Batch A (∥ disjoint): I1 atlas | I2 model core | I3 sim III | I4 goals III | I5 mooshroom model | I6 spawn director
Batch B (∥):          I8 sounds+harness (frozen §3 only)
Batch C (serialized): I4 tests (§7.3) → I7 play.rs (§10)
Batch C2 (arbiter):   captures (§11.2) → I5 fixes (§8.2; model.rs ownership I2→I5 here, integrator-confirmed) ∥ I6 fixes (§9.5) → re-capture/extents → I8 report+reference
Then: R1–R4 → fix/re-review → T1,T2 → PERF1,PERF2 → D1,D2 → Safety → Verifier → integrator
```
PERF cert attempts may run whenever a competitor-free window opens; labelled either
way.

## 14. Exit gate (integrator signs; no self-certification)
1. `gate.sh` exit 0 default+`--release`; clippy `-D warnings` clean render/sim/game. 2. Tests ≥**803+W6-new, zero lost**; §7.3+§9 scenarios green (T2, ≥2 seeds). 3. **Live:** mooshroom showcase-III shot + stew/shear logs; natural-spawn demo with ≥1 in-ring spawn logged+screenshot; pose-compare report with per-species verdict ×15 (PASS/FIXED-evidence/OPEN-KD — silent skip fails). 4. R1–R4 PASS-or-fixed; PERF1/2 attempts recorded (CERTIFIED or INCONCLUSIVE-contended, never absent); D1/D2/Safety in-tree; public-tree-history PASS.

## 15. Risks / recorded approximations
**R-1 Mooshroom shear (RECALL-MED, overrides W4 §13 sketch):** frozen = drops 5 red mushrooms, **stays mooshroom**, repeatable. Bowl→stew HIGH; drops-5 MED; stays MED — "shear⇒cow" in older sketches may reflect Bedrock/pre-1.8 behaviour (KD-wire; §7.3 pins *our* rule). Lightning conversion absent in 1.8.9 (1.13+ red↔brown; →cow is Bedrock) + no lightning system ⇒ deferred entirely. **R-2 Spawn weights/groups/sand-allowances RECALL-LOW-MED** frozen local rules (biome-membership restrictions HIGH); D2 lists them. **R-3 Caps geometry:** loaded r≤6 ⇒ eligible ≲120 ⇒ creature cap ≲4 (`floor(10e/289)`) — stage smaller than vanilla 289 (§10 demo may fill slowly; fixtures primary). **R-4 Bats rare on surface** by construction (air+light≤3+y≤63) — honest. **R-5 Caps may not survive arbiter** — painted-only mooshroom is an acceptable gated outcome (§8.1). **R-6 Water cap 5** (tree) over brief's 15. **R-7 Arbiter aspects RECALL-LOW ±15% tripwire** — fine truth stays PIL-unfolds+Rust extents. **Love hearts skipped** (no particle system; renderer waves own it).
