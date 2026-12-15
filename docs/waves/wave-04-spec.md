# Wave 4 — Animals I: entity framework + model renderer + pig/sheep/cow/chicken

Status: **SPEC — blocks implementers until integrator launches.** Plan:
`docs/PLAN_100_WAVES.md:57-66` (Waves 4–6 = ALL 1.8.9 animals in Rust incl.
AI, moving/interacting, original models/textures at runtime from the user's
assets; Wave 4 = entity framework + model renderer (entity texture boxes) +
pig/sheep/cow/chicken wander AI). Template = plan §Per-wave (21 roles).
This wave's scope is exactly that slice; §12–13 are Waves 5/6 sketches only.

Hard sequencing gate: **I7 (`play.rs`) starts only after the in-flight
Wave-3 fix round on `play.rs` (FIXC2 hand agent: `hand.rs` + play-hand
integration, currently uncommitted in-tree) has landed.** Batches A–B never
touch `play.rs`. No agent commits; no parallel cargo; `CARGO_BUILD_JOBS<=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`, `--offline`.

## 1. Inventory of the current tree (verified 2026-12-14, specifier reads)

### 1.1 `crates/mc189-sim/src/entities.rs` (1784 lines) — real entity+goal system exists

- `Entity { id:u32, kind:EntityKind, pos:[f64;3] feet-centre, vel:[f64;3],
  yaw,pitch:f32 **degrees** (0=+z south, 90=west), on_ground, health:f32
  (20 living / 1 other), width,height,eye_height, persistence_required,
  named }`. **No** age/baby/love/hurt-timer on `Entity` (baby/love live only
  in `AiContext`) — I3 adds an animal wrapper state, never edits `Entity`
  fields beyond additive ones if unavoidable (prefer wrapper).
- `EntityKind::Mob(spawn_type:u16)` vs SpawnObject variants — namespaces
  never merge (wire `0x0F` vs `0x0E`). `MOB_TABLE` already carries animal
  sizes: Pig 90 = 0.9×0.9, Sheep 91 = 0.9×1.3, Cow 92 = 0.9×1.3,
  Chicken 93 = 0.4×0.7, Squid 94 0.95×0.95, Wolf 95 0.6×0.8,
  MushroomCow 96 0.9×1.3, Ocelot 98 0.6×0.8, Horse 100 1.4×1.6,
  Rabbit 101 0.6×0.7, Bat 65 0.5×0.9. Eye height = `height*0.85` except
  Player/Enderman (weakest data, file says so — kept).
- `trait Goal { mutex()->u8; can_use(&mut self,&AiContext)->bool;
  tick(&mut self,&mut AiContext) }`, mutex bits MOVE/LOOK/JUMP.
  `AiContext { entity:&mut Entity, target:Option<[f64;3]>,
  nearby_entities:Vec<[f64;3]> positions-only, tick_count, in_water,
  hurt_recently, attacker_pos, parent_pos, is_baby, love_ticks,
  held_item:Option<u16>, damage_dealt, arrows_fired, rng:Option<&mut
  JavaRandom> }` + `face_towards/move_towards/move_away_from` writing `vel`
  directly (goal-native units ≈ blocks/tick as written — see §2/F7 speed
  ruling). **No `BlockWorld` access in ctx** — I3's bridge supplies world
  probes as ctx fields (frozen list §5).
- Goals present: `Swim` (sets `vel_y=0.12`, entities.rs:999), `Panic{1.25}`,
  `Wander` (random yaw every 40 ticks, needs `on_ground && target.is_none()`,
  straight-line, no destination/obstacle logic), `WatchClosest{6.0}`,
  `AttackOnCollide`, `ArrowAttack`, `LeapAtTarget`, `Tempt{food_item:u16,
  stop_dist, speed}` (needs caller-set `held_item`+`target`), `Mate`,
  `FollowParent` (baby >3 blocks from parent, speed 1.25),
  `AvoidEntity`. Targets: `HurtByTarget`, `NearestAttackable` (LOS stubbed
  true). `AiScheduler` ticks ≤1 target + ≤1 goal, list order = priority.
- Spawn/despawn: caps (monster 70 / creature 10 / water 5 / ambient 15 @289
  eligible chunks), `spawn_position_valid` (24..=128 sphere + caller light
  gate), and `can_despawn` (entities.rs:809): instant >128, exactly one
  `next_int_bound(800)` draw iff `!persistent && 32<dist<=128`, never ≤32.
  **RNG-draw contract is load-bearing — I3 must not change it.**
- Gap: nothing integrates `Entity` physics. `collision::move_entity`
  (collision.rs:69) takes `&mut PlayerBody` only. Wave 4 bridges via a temp
  `PlayerBody` mirror (§5) — never forks collision.

### 1.2 Collision / player physics APIs to reuse (frozen)

- `collision::move_entity(body:&mut PlayerBody, world:&dyn BlockWorld)`:
  Y→X→Z swept AABB, sets `on_ground/collided_horizontally/vertically`,
  does **not** modify `vel`. Step assist `STEP_HEIGHT=0.6` (collision.rs:59)
  climbs slabs without jumping; fences (1.5) stay blocked.
- `player::BlockWorld` (player.rs:162): `block_at` required;
  `is_solid/slipperiness_at/is_climbable/is_liquid` defaulted.
  `VoxelWorld` already impls it (voxel.rs:274) — I7 needs no adapter.
- `PlayerBody` yaw/pitch are **radians** (player.rs:258) vs `Entity` degrees
  — bridge converts both ways (R3 checks).
- Constants (FIXA2 swim constants, landed in player.rs): `GRAVITY_PER_TICK
  0.08`, `GRAVITY_DRAG 0.98`, `JUMP_VELOCITY 0.42` (:99-103);
  `WATER_DRAG 0.8`, `LIQUID_GRAVITY_PER_TICK 0.02`, `SWIM_UP_VELOCITY 0.04`
  (:139-148). Liquid fixed points: sink −0.1/tick water; jump-hold rise
  +0.1/tick. Animal swim (§5) aligns to these, superseding the raw
  `Swim.vel_y=0.12` stub as the bridge's post-move rule.

### 1.3 `crates/mc189-render` — atlas + glow facts driving the I1/I2 decisions

- `atlas::collect_tiles` (atlas.rs:596) collects only `["blocks","items"]`
  recursively, names `"blocks/<rel-no-ext>"`; uniform `tile_size` pitch
  grid, pow2 canvas, synthesized `missingno` last. Sprite > tile ⇒
  `TooLargePolicy::{Error(default),Skip,FirstFrame}`. PNG subset (colour
  2/6, 8-bit, non-interlaced) covers all entity PNGs.
- Production block tile is **16** (play.rs:235 `AtlasBuilder::new(16,4)`
  with `FirstFrame`). Entity textures are 64×32 (@128×128 horses Wave 5)
  ⇒ they **cannot** join the block atlas at pitch 16, and raising pitch
  breaks every block UV/layout invariant. Decision in §3.
- `Vertex` frozen 32B stride; `Mesh{vertices,indices}`; `Renderer` trait
  (lib.rs:568) frozen signatures; glow units today: **TEXTURE0 = block
  atlas, TEXTURE1 = lightmap** (glow_renderer.rs:536-541, 868-873).
  `RenderLayer::Entity` already maps to alpha_test 0.5 + NEAREST/no-mip
  (glow_renderer.rs:649). `draw_gpu_layer` (chunk path) never draws Entity.

### 1.4 Registry / play.rs facts (worked around, not fixed this wave)

- `mc189-registry`: blocks table real (198); **`items::ITEMS` is an empty
  stub** (items.rs:29) — no wheat, **no spawn eggs** (egg item 383 absent).
  Wave 4 uses raw 1.8.9 item ids as sim consts (wheat 296, wheat seeds 295,
  carrot 391, potato 392, melon seeds 362, pumpkin seeds 361; confidence
  HIGH, pin-verified against the 1.8.9 id table; real registry table is
  Wave 39+ scope, KD-noted).
- `play.rs`: `TICK_SECS=0.05` accumulator, cap 8 ticks/frame (:1019-1032);
  spawn at `[8.5, spawn_y, 8.5]`, `spawn_y` from `height_at(8,8)+1` (:591-617);
  `HOTBAR` = 10 block ids — no wheat; env-probe pattern established
  (`CASCADE_STREAM_*`, `CASCADE_FPS_LOG`, `CASCADE_ASSETS` read in `new()`).
  Frame draw: `begin_frame` → chunk draws → `present` (:1170-1175).

### 1.5 Entity texture inventory (IHDR dims, specifier-run 2026-12-14)

Root `local-assets/vanilla-1.8.9/assets/minecraft/textures/entity/` —
**142 PNGs**, runtime-only, never committed. Dim histogram:
64×64 ×64, 64×32 ×44, 128×128 ×20, 128×64 ×4, 256×256 ×4, 32×32 ×3,
16×16 ×1, 16×256 ×1, 64×128 ×1.

| File | Size | Wave |
|---|---|---|
| `pig/pig.png`, `pig/pig_saddle.png` | 64×32 | 4 (saddle tex collected W5) |
| `sheep/sheep.png`, `sheep/sheep_fur.png` | 64×32 | 4 (core + wool) |
| `cow/cow.png` | 64×32 | 4 |
| `chicken.png` | 64×32 | 4 |
| `cow/mooshroom.png` | 64×32 | 6 |
| `rabbit/{black,brown,caerbannog,gold,salt,toast,white,white_splotched}.png` | 64×32 | 5 |
| `horse/` 7 coats + `donkey` + `mule` + `horse_skeleton` + `horse_zombie` + 4 markings + 3 armor | 128×128 | 5/6 |
| `wolf/{wolf,wolf_angry,wolf_tame,wolf_collar}.png` | 64×32 | 5 |
| `cat/{ocelot,black,red,siamese}.png` | 64×32 | 5 |
| `squid.png` | 64×32 | 5 |
| `bat.png` | **64×64** (not 64×32 — IHDR-verified) | 5 |

Wave-4 allowlist (I1): exactly `entity/chicken`, `entity/pig/pig`,
`entity/sheep/sheep`, `entity/sheep/sheep_fur`, `entity/cow/cow` — 5 sprites,
all 64×32. Alpha-occupancy maps of these five were decoded at spec time;
part-level bounds extracted from them are quoted in §8/§9 and are I5/I6's
derivation ground truth alongside recalled dims.

## 2. Frozen invariants (whole wave)

- **F1** No Mojang assets committed; textures load at runtime from the
  prepared tree only.  **F2** `Vertex` 32B, `Renderer` existing signatures,
  `Mesh`, block-atlas layout/behaviour, `can_despawn` RNG contract,
  `MOB_TABLE` sizes, `move_entity` signature — unchanged. Additive-only:
  default methods on `Renderer`, new pub fields on `AiContext`, new files.
- **F3** No f64-order change in existing worldgen/noise/player paths;
  animal numbers below are new code.  **F4** MSRV 1.74 (`is_none_or`
  forbidden), no new deps, no threads.  **F5** Determinism: one
  `JavaRandom` per `AnimalWorld`, seeded in constructor; same seed+world
  ⇒ same walk (tests rely on it).  **F6** Entity sampling `NEAREST`, no mip
  chain (KD deviation vs block atlas).  **F7 Speed ruling:** existing goal
  `speed` params are passed species values in blocks/tick displacement —
  realistic candidates: walk ≈0.20–0.24, tempt ≈0.25, panic ≈0.33–0.38
  (RECALL-LOW; tests assert direction/displacement, not exact speed).
  Existing goal structs/tests unchanged.

## 3. I1 — Entity atlas collection · Owns `crates/mc189-render/src/atlas.rs` ONLY

**Decision (evidence §1.3/§1.5): separate entity atlas canvas**, not
per-entity uploads and not same-canvas rects. Same-canvas native-size rects
would require variable-size shelf packing inside the fixed-pitch builder —
direct risk to the frozen block layout + its tests — for zero Wave-4 gain
(5 sprites). Per-entity uploads mean N auxiliary GL textures + bind churn in
`draw_mesh` for what is a 5-texture set. A second `AtlasImage`+`AtlasIndex`
at tile pitch 64 (all Wave-4 sprites are 64×32) reuses the existing
decoder/packer, keeps block UVs bit-identical, and Wave 5 raises pitch to
128 for horses in one place.

- Add `pub fn build_entity_atlas(dir:&Path, tile_size:u32) ->
  Result<(AtlasImage,AtlasIndex),AtlasError>` reusing root-finding +
  `decode_png` + pack internals; collect recursively under `entity/`,
  filter to the §1.5 allowlist; names `"entity/<relpath-no-ext>"` exactly.
- Oversize policy for entities: **`Skip`+record, never `Error`/`FirstFrame`**
  (a clipped entity texture is silently wrong; a missing one falls back to
  the entity atlas's synthesized `missingno` via existing `uv_rect`).
  Missing allowlisted file ⇒ `skipped`, never an error (partial prepared
  trees still boot). Production call passes `tile_size=64`.
- Tests: synthetic temp tree via existing test PNG encoder (names, 64×32
  rects non-overlapping, transparent padding, missing-file ⇒ skipped +
  missingno fallback UV); real-tree test soft-skipping when the entity dir
  is absent (`CASCADE_ASSETS` override), asserting all 5 names at 64×32.
- **Accept:** `cargo test -p mc189-render atlas` green; block-atlas tests
  untouched and green (layout bit-identical — R1 diffs the block path).

## 4. I2 — Model system + renderer binding · Owns NEW `crates/mc189-render/src/model.rs`, `glow_renderer.rs`, `lib.rs` (trait default method + `pub mod model;` only)

Batch A (core builder; species tables are I5/I6). Frozen types:

```rust
pub struct PartBox { pub id:u8 /*PartId consts*/, pub offset:[f32;3],
  pub size:[f32;3], pub tex_offset:[u16;2], pub pivot:[f32;3],
  pub rotation:[f32;3] /*rad base*/, pub mirror:bool,
  pub layer:u8 /*0 core, 1 overlay (wool/saddle)*/, pub texture:&'static str }
  // offset/size/pivot in MODEL PIXELS, ground-up space: origin at feet
  // centre, +z front (animal faces +z at yaw 0), +y up. offset = box min
  // corner. Builder converts px/16 to blocks.
pub struct PartPose { pub head_yaw:f32, pub head_pitch:f32,
  pub leg_swing:[f32;4] /*rad per leg FL,FR,BL,BR*/, pub wing_roll:f32,
  pub graze_pitch:f32, pub scale:f32 }
pub fn build_part_mesh(parts:&[PartBox], pose:&PartPose,
  rects:&dyn Fn(&str)->Option<[u16;4]>, atlas_w:u32, atlas_h:u32,
  tex_w:u32, tex_h:u32, origin:[f64;3], yaw_deg:f32, hurt:bool) -> Mesh
```

- Box→mesh: 24 verts / 12 idx per box. Per-face UV rects (texel space,
  y-down, unfold origin `(u,v)`, size `(dx,dy,dz)`): top(+Y)
  `(u+dz, v, dx, dz)`; bottom(−Y) `(u+dz+dx, v, dx, dz)`; west(−X)
  `(u, v+dz, dz, dy)`; north(−Z) `(u+dz, v+dz, dx, dy)`; east(+X)
  `(u+dz+dx, v+dz, dz, dy)`; south(+Z) `(u+2dz+dx, v+dz, dx, dy)`.
  Verified at spec time against pig head alpha (8³ @(0,0): top cols8-15/
  bottom cols16-23 rows0-7, sides cols0-31 rows8-15 ✓). Within-face
  orientation/flips: I2 pins with a marker-texture test (distinct colour
  per face region) and documents the table in `model.rs`; `mirror=true`
  swaps east/west rects + flips u within unfold (left-side parts).
  Atlas UV = rect origin + texel/tex_size mapping with the same
  half-texel inset convention as `atlas::uv_rect` (atlas.rs:269-274),
  respecting the glow backend's vertical flip (match `mesher::sprite_uv`).
- Rotation: `Rz·Ry·Rx` about `pivot`, then pose rotations (head yaw/pitch,
  leg swing about each leg pivot X-axis, wing roll about Z). Entity yaw:
  rotate about Y, `wx = lx·cosY − lz·sinY; wz = lx·sinY + lz·cosY`
  (yaw 0 ⇒ front +z, consistent with `PlayerBody::forward_xz`).
- Face shading baked to `Vertex.color`: +Y 255, −Y 128, ±Z 204, ±X 153
  (alpha 255); `hurt=true` ⇒ ×(1.0, 0.3, 0.3). `light=[15,15]`
  (fullbright; KD-noted, no per-block sampling Wave 4).
- Renderer binding (the §1.3 problem, solved with **no shader change**):
  `Renderer::set_entity_atlas(&mut self, atlas:&AtlasImage)` as a
  **default no-op** trait method (all existing impls compile unchanged);
  `GlowRenderer` gains `entity_texture: Option<Texture>`, uploaded like
  `set_atlas` but `NEAREST` min/mag and **no `generate_mipmap`**;
  `draw_mesh` binds entity texture on TEXTURE0 iff `layer==Entity` and one
  is set, else block atlas (every draw rebinds both units — verified
  glow_renderer.rs:868-873 — so chunk draws are unaffected; TEXTURE1
  lightmap untouched). Invalid image ⇒ keep previous (same rule as
  `set_atlas`). `destroy()` deletes the entity texture too.
- Tests: marker-texture face/UV table; vert/idx counts == parts×24/×12;
  zero pose ⇒ axis-aligned boxes at expected block coords; leg swing moves
  only legs; mirror swaps ±X faces; hurt tint present/absent.
- **Accept:** `cargo test -p mc189-render` green; `Vertex` size static
  assert untouched; trait default method compiles in all impls.

## 5. I3 — Sim entity framework · Owns NEW `crates/mc189-sim/src/animals.rs`, additive `AiContext` fields in `entities.rs`, `lib.rs` (`pub mod animals;`)

Additive `AiContext` fields (defaulted in `new/with_rng`, frozen — I4 codes
against this spec before merge): `ahead_blocked:bool` (solid **or liquid**
2-ahead probe, §6), `standing_on_grass:bool`, `head_yaw_add:f32`,
`head_pitch:f32` (pose outputs written by goals, read by wrapper).

```rust
pub enum AnimalKind { Pig, Sheep, Cow, Chicken } // spawn ids 90..93
pub struct SpeciesParams { pub kind:AnimalKind, pub spawn_type:u16,
  pub width:f32, pub height:f32, pub health:f32, pub walk_speed:f32,
  pub panic_speed:f32, pub tempt_foods:&'static [u16],
  pub fall_clamp:f32 /*chicken 0.12, others 0*/, pub baby_scale:f32 /*0.5*/ }
pub struct AnimalState { pub entity:Entity, pub params:&'static SpeciesParams,
  pub scheduler:AiScheduler, pub is_baby:bool, pub age_ticks:u32,
  pub hurt_ticks:u32, pub panic_ticks:u32, pub walk_phase:f64,
  pub prev_pos:[f64;3], pub egg_timer:u32, pub sheared:bool }
pub enum AnimalEvent { Hurt{id:u32,amount:f32}, Died{id:u32,kind:AnimalKind},
  Ambient{id:u32}, LayEgg{id:u32,pos:[f64;3]}, Shear{id:u32} } // → Wave 72 audio
pub struct AnimalWorld { /* Vec<AnimalState>, next_id, JavaRandom */ }
impl AnimalWorld {
  pub fn new(seed:i64)->Self;
  pub fn spawn(&mut self, params:&'static SpeciesParams, pos:[f64;3], baby:bool)->u32;
  pub fn hurt(&mut self, id:u32, amount:f32, attacker:Option<[f64;3]>)->bool;
  pub fn tick(&mut self, world:&dyn BlockWorld, player_pos:[f64;3],
              player_held_item:Option<u16>) -> Vec<AnimalEvent>;
  pub fn render_states(&self, cam:[f64;3], radius:f64) -> Vec<AnimalRenderState>;
  pub fn len(&self)->usize; pub fn get(&self,id:u32)->Option<&AnimalState>;
}
pub struct AnimalRenderState { pub kind:AnimalKind, pub pos:[f64;3],
  pub yaw_deg:f32, pub walk_phase:f64, pub head_yaw:f32, pub head_pitch:f32,
  pub is_baby:bool, pub hurt_ticks:u32, pub falling:bool, pub tick:u64,
  pub sheared:bool }
```

Tick bridge (frozen numbers):
1. Per animal build `AiContext`: `in_water` = any overlapped block
   `is_liquid` (AABB scan); `standing_on_grass` = block below feet id==2;
   `ahead_blocked` = solid-or-liquid block at feet+1 ahead (yaw dir);
   `hurt_recently = panic_ticks>0`; `attacker_pos` from stored hurt;
   `target = Some(player_pos)` iff `player_held_item ∈ params.tempt_foods`
   (then `held_item` passed through); `parent_pos=None` Wave 4 (§6 note);
   `is_baby/love_ticks` copied.
2. Run scheduler (I4 goals). 3. Vertical: if `in_water` post-move rule
   `vy = vy*WATER_DRAG − LIQUID_GRAVITY_PER_TICK` (FIXA2 constants);
   else gravity already applied this tick as `vy=(vy−0.08)*0.98` pre-move
   step — implement exactly: apply gravity to `vel_y`, clamp chicken
   `vel_y ≥ −fall_clamp` when falling, jump assist (step 5), mirror into
   temp `PlayerBody{pos,vel,width,height*(baby?0.5:1), yaw:deg→rad}`,
   `collision::move_entity`, copy back `pos/on_ground`, keep
   `collided_horizontally` on state; then liquid drag if in water;
   `on_ground ⇒ vel_y=0`; small-|vy| snap 0.005 (player parity).
4. Jump assist: if `collided_horizontally && on_ground` and a move goal ran
   this tick ⇒ next tick `vel_y=JUMP_VELOCITY (0.42)` pre-move (1-block
   ledge; 0.6 step already handles slabs). 5. `walk_phase += horiz_dist
   * 5.2` (candidate, test asserts monotonic-while-walking /
   frozen-while-idle). 6. `hurt_ticks/panic_ticks` countdown (panic window
   30 ticks candidate, frozen after R3), `age_ticks+=1`; chicken
   `egg_timer` (init `6000+rng.next_int_bound(6000)` at spawn) ⇒ `LayEgg`
   event + reset at 0 (no item entity until Wave 5).
7. Death: `health<=0` ⇒ `Died` event, removed end of tick (no drops/
   particles Wave 4 — KD). Despawn: `can_despawn(dist_to_player,
   entity.is_persistent(), rng)` per §1.1 contract (debug-spawned animals
   in play.rs get `persistence_required=true` so the showcase doesn't
   vanish; natural-spawn persistence is Wave 6).
- Baby: AABB ×0.5 documented approx (1.8.9 baby hitbox data weak; Wave 6
  verifies); render scale handled in I2 pose (I5/I6 tables supply head
  ratio, default ×1.35 head parts — approx, KD).
- Tests (in-file): gravity settle on floor fixture, 1-block ledge jump,
  hurt→panic window→expiry, death removal, despawn draw-contract reuse,
  determinism (same seed ⇒ identical pos after 200 ticks).
- **Accept:** `cargo test -p mc189-sim animals` green; entities.rs diff is
  additive-fields-only (R2 verifies); `can_despawn` untouched.

## 6. I4 — AI goals · Owns NEW `crates/mc189-sim/src/animal_goals.rs` + `lib.rs` line; Batch C: NEW `crates/mc189-sim/tests/animals.rs`

Factory `pub fn species_scheduler(p:&SpeciesParams) -> AiScheduler`,
priority order (index 0 first), reusing existing goals where they fit:

1. `Swim` (existing) — all species; bridge drag (§5) does the rest.
2. `Panic` (existing; speed from params). 3. `Tempt` (existing; foods from
   params, `stop_dist=2.0`). 4. `FollowParent` (existing; wired for babies,
   `parent_pos=None` Wave 4 ⇒ inert until Wave 5 breeding — harmless).
5. **WanderLand** (new): MOVE; `can_use: on_ground && !in_water`; holds a
   target heading picked with ctx rng (new heading every 40–120 ticks);
   **target-pick rejects headings where `ahead_blocked`** (solid or liquid
   ahead — water-edge avoidance) and re-picks on `collided_horizontally`
   (jump assist in §5 crosses 1-block ledges); walks at `params.walk_speed`.
   (Existing `Wander` stays for hostiles/Wave 39 — do not edit it.)
6. **IdleLook** (new): LOOK; lowest move-priority companion writing random
   `head_yaw_add/head_pitch` every 40–100 ticks (head wander while idle;
   observability via `AnimalRenderState`).
7. `WatchClosest{6.0}` (existing) — look at player/nearest.
8. `Graze` (new goal struct here, **enabled only for sheep** via factory
   flag): LOOK; active 40–100 ticks when `standing_on_grass`, writes
   `head_pitch=0.85` (down); entry gate cooldown ≥600 ticks candidate.

Tests: WanderLand never picks a water/solid-blocked heading (probe ctx);
Tempt inactive wrong/no item, approaches with right item, stops ≥1.5;
Panic flees attacker ≥3 blocks/100 ticks (in integration file); Swim
priority > Panic > Tempt > Wander via scheduler running index; Graze sets
pitch only on grass; IdleLook varies head yaw over time, body still.
Integration file (Batch C, needs I5/I6 params): sparse `BlockWorld`
fixture (flat floor top y=64, 1-block ledge, water pool id 9, grass id 2):
spawn-settle per species, wander displacement >2 blocks/600 ticks and
never ends in pool, tempt per species (cow/sheep 296, chicken 295, pig 391;
wrong-item control), panic flee, swim stays afloat in surface band after
200 ticks (does not sink to bed), ledge crossing, baby pig settles/wanders
at halved AABB, chicken egg fires via `debug_set_egg_timer` test hook in
I6's file, sheep graze pitch seen on grass / never on stone, determinism
×2 seeds. **Accept:** `cargo test -p mc189-sim` green incl. new file.

## 7. I5 — Pig + sheep (models & behaviour) · Owns NEW `crates/mc189-render/src/model_pig_sheep.rs`, NEW `crates/mc189-sim/src/animal_pig_sheep.rs` (+ one `pub mod` line each in respective `lib.rs`)

Render: `pub fn pig_model() -> Vec<PartBox>`, `sheep_model(sheared:bool)`
(wool overlay parts `layer=1` on `entity/sheep/sheep_fur` omitted when
sheared); pose helper `pig_sheep_pose(state:&AnimalRenderState) -> PartPose`
(leg swing diagonal pairs `sin(walk_phase)·0.65 rad`, head yaw/pitch,
graze pitch down 0.85).
Sim: `pub const PIG_PARAMS` / `SHEEP_PARAMS: SpeciesParams` (health pig 10 /
sheep 8 RECALL-HIGH; speeds §2/F7 candidates; foods pig [391,392], sheep
[296]); `pub fn shear(state:&mut AnimalState) -> bool` stub hook (sets
`sheared`, emits via state flag consumed by I3 tick → `AnimalEvent::Shear`;
real shear interaction is Wave 5).

Geometry (ground-up px; **candidate** = recalled MCP-style dims, must pass
the derivation gate below; alpha bounds are spec-time measured):

| Part | Size px | Tex off | Conf. | Evidence |
|---|---|---|---|---|
| Pig head | 8×8×8 | (0,0) | **MED-HIGH** | alpha: top+bottom cols8-23 rows0-7, sides cols0-31 rows8-15 = exact 8³ unfold ✓ |
| Pig snout | 4×3×1 | (16,16) | LOW | alpha rows16-19 cols16-21 consistent; RECALL |
| Pig body | 10×10×16 | (28,8) | **LOW — conflict** | RECALL dims unfold 52×26 **overflows** 64×32 at (28,8); alpha body bbox cols28-63 rows8-31 (36×24) fits (10 wide ×16 tall ×8 deep) unfold exactly ⇒ axis-swap hypothesis. I5 MUST resolve + document; screenshot W6 arbiter |
| Pig legs ×4 | 4×6×4 | (0,16) shared | **MED-HIGH** | alpha: top cols4-11 rows16-19, sides cols0-15 rows20-25 = 4×6×4 unfold ✓; pivots (±3,·,±5) RECALL |
| Sheep head | 6×6×8 | (0,0) | MED | alpha top cols8-19 rows0-7 (2·6 wide, dz=8), sides cols0-27 rows8-13 ✓ |
| Sheep body core | 10×16×20 cand. | (28,8) | LOW | alpha bbox cols28-55 rows8-29 (28×22); recalled unfold overflows — resolve like pig body |
| Sheep legs ×4 | 4×12×4 | (0,16) shared | MED-HIGH | alpha sides rows20-31 cols0-15 ⇒ dy=12 ✓ (pig leg pattern taller) |
| Sheep wool body/head | core +2/axis (+1/side) | same offs on `sheep_fur` | LOW | fur alpha: head sides rows6-11 cols0-23 (wider than core cols0-27@rows8-13 shifted); body fur bbox cols28-55 rows8-29 — I5 derives wool offsets from fur alpha, documents |
| Sheep ears | small boxes on head sides | — | LOW | RECALL (include only if alpha rows14+ cols28+… support; else omit + KD) |

Height sanity: sheep legs 12 + body rise ⇒ top ≈21px ≈1.3 blocks ✓ AABB;
pig top ≈16px (1.0) vs AABB 0.9 — model-overhang is vanilla-like, KD-note.

## 8. I6 — Cow + chicken (models & behaviour) · Owns NEW `crates/mc189-render/src/model_cow_chicken.rs`, NEW `crates/mc189-sim/src/animal_cow_chicken.rs` (+ mod lines)

Render: `cow_model()`, `chicken_model()`; pose helpers: cow head neutral,
**chicken wing flap**: `wing_roll = sin(tick·0.6)·0.9 rad` when
`state.falling` else 0; chicken **peck**: intermittent `head_pitch` dips
(0.5 rad, ~every 60–180 ticks via tick hash — deterministic, no rng in
render). Sim: `COW_PARAMS` (health 10, foods [296]), `CHICKEN_PARAMS`
(health 4, foods [295,361,362], `fall_clamp=0.12`); egg-timer ownership:
`pub fn debug_set_egg_timer(state:&mut AnimalState, t:u32)` test hook.

| Part | Size px | Tex off | Conf. | Evidence |
|---|---|---|---|---|
| Cow head | 8×8×8 | (0,0) | MED | alpha head+horns rows0-13 cols0-27 (eyes white/black px rows9-13 ✓) |
| Cow horns ×2 | 1×3×1 | (22,0) area | LOW | grey px cols22-25 rows0-3 consistent; base rotZ ∓0.35 RECALL |
| Cow body | 10×20×14 cand. | (18,4) | LOW | alpha bbox cols18-61 rows4-31 (44×28); unfold-fit to resolve (as §7) |
| Cow legs ×4 | 4×12×4 | (0,16) shared | MED-HIGH | alpha top rows16-19 cols4-11, sides rows20-31, hoof-dark row31 ✓ |
| Cow udder | 6×4×6 cand. | (52,0) area | LOW | pink px cols52-57 rows0-6 + cols30-35 rows26-31 |
| Cow muzzle | part of head front | (0,8)ish | LOW | pink px rows7-13 cols2-4,15-17 |
| Chicken body | 6×8×6 | (0,9) cand. | LOW | alpha rows9-14 cols6-17 top region; rows15-22 cols0-23 sides |
| Chicken head | 5×6×5 | (0,0) | LOW | alpha rows0-8 cols3-22 tangled w/ beak; RECALL pivots |
| Chicken beak | 4×2×1 | (14,4) cand. | LOW | orange px rows0-7 cols14-17 region |
| Chicken wattle | 2×2×1 | (14,7) cand. | LOW | red px below beak rows4-8 |
| Chicken wings ×2 | 1×4×6 | (0,22) cand. | LOW | side alpha rows15-22; pivot at body sides for flap |
| Chicken legs ×2 | 1×3×1 | (17,13) cand. | LOW | thin alpha cols28-29 rows13-22 (unfold tangled w/ body rows) |

Chicken height: legs 3 + body 8 ⇒ top ≈11px = 0.69 ✓ AABB 0.7.

**Derivation gate (I5+I6, R3-enforced):** each species file carries a doc
table resolving every part: recalled dims ↔ alpha-bbox measured at the
child's own decode of the runtime PNG ↔ unfold arithmetic
(row width `2dx+2dz`, strip heights `dz`/`dy`) must fit inside 64×32 or
the overflow/axis-swap resolution is written down. Unresolved ⇒ KD entry,
never silently guessed. Wave-4 exit claims *plausible* models, Wave 6
screenshot-compare is the pixel-parity arbiter (§13).

## 9. I7 — play.rs integration · Owns `crates/mc189-game/src/play.rs` ONLY — **Batch C, after FIXC2 lands (hard gate §0)**

- Fields: `animals: AnimalWorld`, `entity_atlas: Option<(AtlasImage,
  AtlasIndex)>`, `spawn_animals:bool` (`CASCADE_SPAWN_ANIMALS=1`),
  `animals_log:bool` (`CASCADE_ANIMALS_LOG=1`), tempt item from
  `CASCADE_TEMPT_ITEM=<id>` (parse-fail ⇒ None; debug showcase affordance,
  documented — hotbar has no wheat §1.4).
- Load: in `new()` beside `load_atlas()` (same candidate dirs), build
  entity atlas at pitch 64; on success `renderer.set_entity_atlas(&img)`
  once; on failure log once, animals simply not drawn (world still boots).
- Spawn (only if env): pig, sheep, cow, chicken + baby pig at ±2.5/±5-block
  offsets around `[8.5, spawn_y, 8.5]`; Y per animal = first solid below
  spawn scan (pure helper `surface_y(world,x,z)->f64` + unit test on a
  hand-built `VoxelWorld`); mark `persistence_required=true` (§5.7).
- Tick: inside existing accumulator loop after `step_player`/`hand` ticks:
  `animals.tick(&self.world /*VoxelWorld: BlockWorld ✓ voxel.rs:274*/,
  self.player.pos, self.tempt_item)`; drain events: `Died` ⇒ one
  `eprintln!` always; `LayEgg`/`Shear` log only under `animals_log`;
  route all through I8's sound-name mapper (log line only, no audio).
- Render: after chunk draws, before `present`: for
  `animals.render_states(player.eye_pos(), 64.0)` (**render-distance cull
  64 blocks**): build mesh via I2 `build_part_mesh` + I5/I6 species table
  and pose (yaw rotation, walk-phase leg swing, hurt red tint from
  `hurt_ticks>0`, graze/peck/wing poses), `renderer.draw_mesh(&mesh,
  RenderLayer::Entity)`. Skip all when entity atlas absent or env off.
- Probe: `animals_log` ⇒ every 120 frames
  `cascade-animals: n=<count> tick=<t> pig0=<pos|none>` (T2 evidence).
- Tests (in-file): `surface_y` helper, env-parse helper
  (`CASCADE_TEMPT_ITEM` table incl. garbage), spawn-count helper.
  Env-off behaviour bit-identical (empty `AnimalWorld` only).
- **Accept:** `cargo test -p mc189-game` green; live capture (§15) filed by T2.

## 10. I8 — Sound/event stubs + reference doc · Owns NEW `crates/mc189-sim/src/animal_sounds.rs` (+lib line), `docs/waves/wave-04-animals.md` ONLY

- `animal_sounds.rs`: `pub fn sound_name(kind:AnimalKind, ev:&AnimalEvent)
  -> Option<&'static str>` mapping to 1.8.9 sound-event names (RECALL,
  confidence-marked per row: e.g. pig ambient/hurt/death/step, sheep, cow,
  chicken `entity.chicken.*`/`ambient.*` era names — table in file with
  per-row confidence; **no audio playback** — Wave 72 consumes this).
  Pure function + unit tests (every kind×event either maps or explicitly
  returns None with reason).
- `docs/waves/wave-04-animals.md`: reference table per species — spawn id,
  AABB, health, model parts (resolved dims + confidence after I5/I6
  derivation gate), texture file/dims, AI summary (goals, foods, speeds),
  drops (pig porkchop 319, sheep mutton 423+wool 35, cow beef 363+leather
  334, chicken chicken 365/feather 288/egg 344 — RECALL-HIGH, recorded,
  **not implemented** Wave 4), baby scale, Wave 5/6 follow-ups. Transcribes
  I5/I6 in-code tables; disagreement = R4 finding.
- **Accept:** table complete for 4 species; every number confidence-marked.

## 11. Reviewers / testers / perf / docs / safety / verifier (21-role template)

- **R1** (I1+I2): block-atlas path diff-empty; entity soft-skip + pitch-64
  rects; marker UV table; TEXTURE0-rebind cannot leak into chunk draws
  (draw order argument + code read); trait default non-breakage.
- **R2** (I3+I4): entities.rs additive-only; §5 numbers verbatim (gravity,
  drag, jump 0.42, panic window); `can_despawn` untouched; deg↔rad both
  ways; goal priorities; WanderLand probe rejects water headings.
- **R3** (I5+I6): derivation-gate doc tables exist, unfold arithmetic fits
  or resolution written; alpha bounds re-decoded independently for ≥1 part
  per species; no RECALL dressed as CONFIRMED; wool overlay present/absent
  with `sheared`; chicken flap only while falling.
- **R4** (I7+I8): play.rs diff confined, FIXC2 gate respected, env-off
  path unchanged, tick inside existing accumulator (no second timer);
  I8 tables vs I5/I6 code agree; sound names confidence-marked.
- **T1:** full `scripts/gate.sh` + test-count reconciliation (Wave-3
  baseline **491**, zero lost, enumerate new Wave-4 tests).
- **T2:** adversarial re-runs (2 seeds; wrong tempt item; 1-deep pool swim;
  chunk-edge animal; missing entity assets ⇒ boots, no animal draws) +
  **live capture**: release run `CASCADE_SPAWN_ANIMALS=1
  CASCADE_ANIMALS_LOG=1 CASCADE_TEMPT_ITEM=296`, screenshots showing 4
  species (+baby pig) wandering, sheep graze, tempt-follow; evidence
  paths in `docs/waves/wave-04-t2.md`.
- **PERF1/PERF2:** settled-scene FPS 0 vs 5 animals (release), entity
  mesh-build µs/entity, gate-duration delta; >5% regression explained or
  reverted. (Mesh rebuild/frame/entity ≤~250 verts — bounded by design.)
- **D1:** `docs/waves/wave-04-log.md`. **D2:** TODO/KD final (entity
  mipmaps off; baby hitbox approx; model dims pending W6 compare; no
  drops/particles; egg event-only; item-id consts pending registry;
  fullbright entities). **Safety:** `check_public_tree.py --history`,
  no assets in diff, F2 API audit. **Verifier:** `gate.sh` (default +
  `--release`) stage table verbatim → go/no-go. Integrator rebuilds
  independently (plan gate #5) — no self-certification.

## 12. Wave 5 sketch (next spec; NOT this wave)

Rabbit (8 skins incl. toast/caerbannog; hop AI: intermittent jump-move,
timid flee), horse family — **complexity flag**: 128×128 textures force
entity-atlas pitch 128; markings need a second blended overlay draw;
saddle/armor boxes; tame (heart particles deferred) + **ride scoping
decision required** (recommendation: land AI + golden-carrot 396 tempt in
W5, defer ride control/input coupling to Wave 39+), donkey/mule with
horse. Wolf: bone 352 tame, sit/follow-owner (teleport >48), angry/tame/
collar textures, creeper-avoid; combat targeting Wave 39+. Ocelot: raw
fish 349 tempt, avoid-player-unless-sneaking, cat variants when tamed.
Squid: touch-and-go sink/rise swim (non-gravity mover needed), ink
particles with particle wave. Bat: 64×64 texture; flight/roost AI
(non-gravity mover; ceiling-roost vs orbit decision in W5 spec).
Breeding: feed tempt food ⇒ love mode 600 ticks + hearts (particles
deferred), `Mate`+`FollowParent` exist, baby spawn/grow-up; interactions:
sheep shear (shears 359 ⇒ wool item, `sheared` visual live), cow milk
(bucket 325), pig carrot-on-stick/saddle (329 ⇒ saddle layer), chicken
egg 344 thrown ⇒ hatch roll ⇒ chick. Spawn eggs: item 383 damage=spawn
type — needs registry items table or consts (decision in W5 spec).

## 13. Wave 6 sketch (next spec; NOT this wave)

Mooshroom (cow model + `cow/mooshroom.png` + mushroom back boxes; shear ⇒
cow + red mushroom 40), donkey/mule/skeleton-horse/zombie-horse.
Natural spawning: caps + `spawn_position_valid` + `can_despawn` already
in entities.rs; per-species biome/light/Y/grass rules table (creature
light ≥9, bat ≤3 & y≤63, squid water y46–62 per §1.1 notes), chunk-eligibility
counting. **Screenshot-compare harness:** fixed camera per animal
(adult+baby × 4 yaw angles), reference renders from an independent tiny
rasteriser fed the same part tables (geometry-error detector; no Mojang
binaries), diff threshold + human-reviewed live shots; fix part tables
until pass — this is the arbiter for every LOW-confidence row in §7/§8.
Polish: sheep wool colours by metadata, hurt-flash curve, death poof with
particles, baby grow-up timer live. Chicken jockey: **excluded** (needs
hostile + passenger mechanics, Wave 39+).

## 14. Sequencing (≤6 concurrent, plan §4)

```
Batch A (parallel, disjoint): I1 atlas | I2 model+renderer | I3 sim-fw | I4 goals
Batch B (parallel, disjoint): I5 pig/sheep | I6 cow/chicken | I8 sounds (needs §5 enum only)
Batch C (serialized): I7 play.rs [GATE: FIXC2 landed] · I4 integration tests · I8 animals.md (needs I5/I6 tables)
Then: R1–R4 → fix/re-review → T1,T2 → PERF1,PERF2 → D1,D2 → Safety → Verifier → integrator
```

I3↔I4 contract = frozen §5/§6 signatures (neither waits on the other's
internals). `lib.rs` edits: I2, I3, I4, I5, I6, I8 each add disjoint
one-line `pub mod` declarations — integrator resolves trivially.

## 15. Exit gate (all required; integrator signs)

1. `scripts/gate.sh` exit 0 on settled tree (Verifier table in-tree);
   clippy `-D warnings` clean on mc189-render/sim/game.
2. Test count ≥ **491 + new Wave-4 tests, zero lost**; §6 headless species
   scenarios green (T2 re-run, ≥2 seeds): spawn/settle, wander, tempt,
   panic, swim, ledge, baby scale, egg event, graze, determinism.
3. **Live evidence:** `CASCADE_SPAWN_ANIMALS=1` run shows pig/sheep/cow/
   chicken wandering near spawn with correct textures/models (screenshot
   in wave log, T2-filed); `CASCADE_TEMPT_ITEM=296` follow logged;
   env-off run unchanged from pre-Wave-4 behaviour.
4. R1–R4 PASS (or fix + re-review); PERF numbers recorded; D1/D2/Safety
   artifacts in-tree; `check_public_tree.py --history` PASS.

## 16. Risks / open approximations (recorded, not hidden)

- **R-1 Model confidence LOW for pig/sheep/cow bodies** (recalled dims'
  unfolds overflow 64×32 at recalled offsets; alpha bboxes suggest axis
  swaps). Mitigation: §7/§8 derivation gate this wave; Wave 6
  screenshot-compare is acceptance — Wave 4 does **not** claim
  pixel-parity models. Chicken parts LOW throughout (tangled alpha).
- **R-2 Horse complexity (Wave 5):** 128px pitch redo + markings overlay
  pass + ride coupling. Wave-4 I1 keeps the packer generic so pitch is a
  call-site change; overlay/ride decisions explicitly deferred (§12).
- **R-3 `play.rs` contention:** FIXC2 hand work is in-flight in the same
  file. Batch-C gate protects it; if it slips, Batches A–B still deliver
  fully tested sim+render, I7 brief re-issues.
- **R-4 Bat texture is 64×64, not 64×32** (IHDR-verified §1.5) — Wave 5
  spec must not reuse a 64×32 assumption for it.
- **R-5 Goal speeds** are goal-native displacement units (§2/F7), not
  vanilla pathing speeds; no pathfinding in Wave 4 (straight-line +
  jump/step assist + heading rejection only) — KD-recorded.
- **R-6 Swim oscillation** at pool edge (Swim 0.12 pre-move vs FIXA2
  drag post-move) — T2 owns the adversarial pool check; numbers frozen
  after R2.
- **R-7 Baby AABB/head-ratio approx** (§5) and **fullbright entities**
  (§4) are documented deviations pending Wave 6/9 systems.
