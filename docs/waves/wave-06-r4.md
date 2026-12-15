# Wave 6 — Reviewer R4 verdict (I7 `play.rs` integration + I8 sounds/harness/docs)

Scope: `docs/waves/wave-06-spec.md` §R4 (role, §12), §I7 (§10), §I8 (§11),
frozen types §3.5/§3.6. Audit read-only; the only file written by this
review is this verdict. No live pose captures were launched by R4
(display/binary launching is T2's owed live run, §14.3); harness verdicts
below rest on code inspection + the tools' own `--self-test` runs.

Evidence commands (offline, `CARGO_BUILD_JOBS=2`,
`TMPDIR=/home/ltsber/.cache/mc189-tmp`), all run by R4 this pass:

- `cargo test -p mc189-game --offline` → **143 passed, 0 failed**
  (the Wave-5 figure 137 + exactly the 6 new Wave-6 `play.rs` tests:
  `animal3_spawn_plan_shape_and_spawn_installs`,
  `pose_shot_token_table_15_kinds_and_garbage`, `pose_env_parse_tables`,
  `pose_override_all_seven_poses`,
  `spawn_adapter_loaded_list_and_walk_bounds`,
  `prune_animal_ids_drops_stale_entries`).
- `cargo clippy -p mc189-game --offline --all-targets -- -D warnings`
  → **exit 0, clean**.
- `cargo test -p mc189-sim --offline animal_sounds` → **9 passed**
  (`full_mapping_table`, `died_…`, `born_…`, `attack_…`,
  `horse_family_variant_sharing`, `mooshroom_shares_cow_keys_except_shear`,
  `squid_is_silent_for_every_event`, `silent_combinations_return_none`,
  `mapped_names_exist_in_sounds_json_when_assets_present`).
- `python3 tools/pose_shot.py --self-test` → **exit 0, 34 PASS, 0 FAIL**.
- `python3 tools/compare_animals.py --self-test` → **exit 0, 12 PASS**
  (synthetic PASS/FAIL/LIMIT cases all correct).
- Independent python parse of `local-assets/…/sounds.json` (below, §B1).

Line numbers are current-tree lines at audit time.

## A. I7 — `play.rs` (Batch C)

Confinement first: every I7 implementation symbol (`CASCADE_SPAWN_ANIMALS3`,
`CASCADE_NATURAL_SPAWN`, `CASCADE_POSE_SHOT`, `pose_override`,
`SpawnDirector::new(seed ^ …)`, `SpawnWorldAdapter`) lives in
`crates/mc189-game/src/play.rs` only (grep over `crates/`; the sim-side
hits are I6's `animal_spawn.rs` definition and its tests). I7 owns
`play.rs` ONLY per §10 — honoured.

### A1. SPAWN_ANIMALS3 plan + scheduler/persistence — PASS

Tasking note (recorded discrepancy, not a code defect): the R4 brief
describes SPAWN_ANIMALS3 as carrying species/variants/killer-bunny/
bat/squid. The frozen spec says otherwise — §10.1 defines
`CASCADE_SPAWN_ANIMALS3` as mooshroom-only, and that variant/killer/
bat/squid plan is the Wave-5 `CASCADE_SPAWN_ANIMALS2` table. I audited
both plans; the tree matches the spec for each:

- **ANIMALS3 (§10.1 spec-literal):** `ANIMAL3_SPAWNS` =
  adult mooshroom `[+2.5,+2.5]`, baby mooshroom `[−2.5,+2.5]`
  (`play.rs:1121-1124`); `spawn_showcase_animals3` (`:1130-1149`) spawns
  via `spawn` at `surface_y`, installs `species_scheduler`, sets
  `persistence_required=true`, yaw facing centre. Env parse is exact-`"1"`
  (`:2356`), ids append to `animal_ids` (`:2453-2465`). Test
  `animal3_spawn_plan_shape_and_spawn_installs` pins shape, centre-chunk
  containment, scheduler non-empty, persistence, surface Y, baby flag,
  and facing yaws (135 / −135). PASS.
- **ANIMALS2 plan (the variants/killer/bat/squid table):**
  `animal2_spawn_plan` (`:993-1068`) — adult rabbit variant 0 (7 iff
  `CASCADE_KILLER_BUNNY=1`, `:2381`), baby rabbit variant 1, horse coat
  `horse_variant.min(6)`, markings `.min(4)` on horse+donkey, wolf/
  ocelot/squid variant 0, bat the only lifted spawn (`y_offset=6.0`),
  squid at surface (dry-flop, documented). `spawn_showcase_animals2`
  (`:1077-1115`) uses `spawn_with_variant`, installs species (or tamed,
  honoured-but-unused) scheduler, persistence, centre yaw, and sets
  `entity.named` on the killer adult rabbit only. Env clamps: markings
  parse clamps to 0..=4 (`parse_animal_markings`, `:874-876`; test
  `"9"→4`), variant parse is raw-u8 (garbage/overflow→0) clamped to
  0..=6 **at plan** for the horse coat (test `animal2_spawn_plan_shape_
  variants_and_clamps` with 9→6/4) — and the startup log now prints the
  **clamped** values `animal_variant.min(6)` / `animal_markings.min(4)`
  (R4-1, `:2448-2449`), not the raw env numbers. Tests
  `animal_variant_markings_parse_table` and
  `showcase2_spawn_installs_schedulers_persistence_named_and_bat_height`
  (bat feet y=70 over the y=64 test floor, killer named gate, non-killer
  control) all pass in the 143. PASS.

### A2. NATURAL_SPAWN: seed, adapter, bounds, cadence, env-off — PASS

- **Seed:** `SpawnDirector::new(seed ^ 0x5350_4157)` (`:2551`) — the
  frozen `seed^0x53504157` (§10.2; underscores are cosmetic). Director
  constructed only when `CASCADE_NATURAL_SPAWN` parses exact `"1"`
  (`:2359`, `natural_spawn.then(…)`); otherwise `None`.
- **`SpawnWorld` adapter honesty (`:1162-1184`):** block =
  `store.block(pos).id()` widened to `u16`; biome = `store.biome(x,z)`
  `.to_raw_u8()` (raw signed byte preserved, incl. mutated >127 ids —
  `mc189-core` `BiomeId::to_raw_u8`); light = `max(sky_light,
  block_light)`; loaded = `store.is_chunk_loaded`. These are exactly
  the `ChunkStore: WorldAccess` sources (`mc189-world/src/lib.rs:293-317`;
  unloaded cells read air/biome-0/light-0 through the store's total
  semantics, and the director only samples eligible-loaded chunks).
  Test `spawn_adapter_loaded_list_and_walk_bounds` pins stone-top/air/
  unloaded-air, biome 0, light=max, loaded flags. PASS — no fabricated
  biome/light (there is no biome/light on `BlockWorld`; the adapter goes
  to the store as §3.5 requires).
- **Loaded list + walk bounds:** `loaded_desired_chunk_list`
  (`:1189-1198`) = `desired_chunks(stream_centre, stream_radius)`
  ∩ loaded, sorted-unique — the stream desired rect, from the live
  `stream_center`/`stream_radius` fields. `tick_animals` (`:2889-2891`)
  recomputes it **every tick independent of the natural-spawn env**
  (empty ⇒ `walk_bounds=None` via `walk_bounds_for_loaded_chunks`,
  `:1205-1221`, chunk-edge rect `cx*16 .. cx*16+16`) and passes it in
  `AnimalTickInput.walk_bounds` (`:2923-2931`) — §10.2 literal.
- **Director tick placement/cadence:** inside `tick_animals` **before**
  `tick_with_input` (`:2897-2915`), ids appended (deduped), log line
  `cascade-spawn: kind=.. pos=.. id=..` under `animals_log` only.
  `tick_animals` is called once per iteration of the existing 20 Hz
  accumulator loop (`:3359-3434`, `TICK_SECS`, cap 8/frame) — no second
  timer, spec §9.2's ≤1 attempt/category/tick preserved by the sim.
  **Pause freeze:** the loop is gated `!screens_active` and the
  accumulator is drained to 0 when screens are active (or the 8-tick cap
  hits) (`:3435-3437`), so director, animals and pose-shot tick counts
  all freeze together while paused — verified at the call site.
- **Env-off default:** director is `None` ⇒ never called, zero draws;
  with all animal envs off, `tick_animals` still runs (prune of an empty
  id list, a pure bounds computation, `tick_with_input` over an empty
  world) — no RNG draws, no behaviour change. Nuance recorded: §10.2's
  "bit-identical" covers the director/draws; walk-bounds-every-tick and
  the §10.4 wolf `health_frac` are intentional spec changes when
  showcase animals exist. PASS.
- `prune_animal_ids` (R4-2) runs atop `tick_animals` every tick
  (`:2885`, `:1227-1229`; test pins stale-drop + live-kept). PASS.

### A3. Render arms + pose-shot envs — PASS (two LIMIT notes)

- **Arms:** `build_animal_mesh` (`:1540-1681`) is an exhaustive 15-arm
  match (no wildcard — a missing kind is a compile error): pig (+saddle
  overlay parts iff `saddled`, test 7→8 parts), sheep (sheared table),
  cow, **mooshroom** (`mooshroom_model`/`mooshroom_pose`, test pins
  9×24 verts), chicken, rabbit (variant skin), squid (`squid_pose`
  tentacle swing + `vel_y` body-pitch tilt, render
  `model_rabbit_squid_bat.rs:567-579`), bat (`bat_pose` hang inversion
  `body_pitch=π`, test: same count, moved verts), horse family ×5
  (`horse_coat_model(variant, markings, saddled, armor)` + horse_pose;
  test: markings and armor strictly add verts; saddle state-only, the
  documented no-saddle-texture KD), wolf (`wolf_model(tamed, angry,
  sitting, health_frac)` — tame adds collar overlay 9→10 parts, angry
  texture-swaps at equal count, sit pose moves verts, and the §10.4
  `health_frac` now drives tail droop instead of the old hardcoded 1.0,
  pinned by the 0-health sitting-wolf test at `:5306-5325`), ocelot
  (`ocelot_model(tamed, variant)` morph; both arms build >0 verts).
  Collar colour tint absence is the documented §10.4 LIMIT (no per-part
  tint hook) — stands as spec'd.
- **Texture dims:** single source `let (tex_w, tex_h) =
  (params.tex_w, params.tex_h)` (`:1682-1683`) feeding `build_part_mesh`
  for every kind. Grep of `play.rs` finds **no** 64/32 (or 128) literal
  in the build path — horse-family 128×128 and bat 64×64 come from
  `SpeciesParams` (`animals.rs` HORSE-family `tex_w:128`, `BAT_PARAMS`
  64×64, pinned by sim param tests). PASS, no hardcode remains.
- **Baby growth scale:** `render_scale` (`:884-895`) continuous
  `baby_scale..1.0` by `growth_progress` (non-finite ⇒ adult, adults
  exactly 1.0), passed as `scale` to every pose helper; test
  `render_scale_continuous_growth`. PASS.
- **Pose-shot envs (§3.6/§10.3):** `CASCADE_POSE_SHOT=<kind>:<adult|baby>`
  exact-lowercase parse over the 15 frozen tokens in spawn-id order
  (`:1297-1330`; unknown/garbage/uppercase/extras ⇒ off + one log line
  at `:2362-2372`), `CASCADE_POSE` 7-value parse (garbage⇒idle),
  `CASCADE_POSE_YAW_DEG` finite-else-0, `CASCADE_POSE_SHOT_EXIT_TICKS`
  default 40 / 0=never / garbage⇒40 (`:1332-1344` + test table).
  Specimen spawns once in `new()` at centre+[0, surface, 4.0] with env
  yaw, species scheduler, persistence (`:2471-2500`); player forced
  every frame to feet `[8.5, surface_y(8.5,8.5), 8.5]` (eye +1.62 via
  `eye_pos`), yaw/pitch 0, velocity zeroed (`:3340-3346`); mouse-look
  skipped while armed (`:3241`), move/jump/sneak/sprint zeroed
  (`:3347-3366`). **Ready line:** `cascade-pose-shot: ready kind=.. 
  pose=.. yaw=..` printed once in `new()` (`:2483-2487`) with canonical
  yaw formatting (`fmt_pose_yaw`, `-0→0`, integral without `.0`) —
  exactly the harness regex's expected shape (§B2). **Exit:** ticks
  counted per sim tick in `tick_animals` (`:2919-2921`), `Close` sent
  from `update` when the budget lapses, 0 = never (`:3441-3452`).
  `pose_override` (`:1359-1370`) matches §10.3 field-for-field
  (walk⇒`walk_phase=2.0`, graze⇒`head_pitch=0.85`, sit⇒`sitting`,
  hang⇒`hanging`, fly⇒clear, swim⇒`vel_y=0.05`, idle⇒identity), applied
  only to the specimen's snapshot in `build_animal_meshes`
  (`:3013-3030`). Tests: token table 15×2 ages + garbage list, pose/
  yaw/exit parse tables, `pose_override_all_seven_poses`. PASS.
- LIMIT notes (spec-literal, not defects): (i) the specimen's identity
  in the render list is matched by live position equality (<1e-6
  squared) against `get(shot.id)` — sound because `render_states` copies
  `entity.pos` verbatim (`animals.rs:1654`), but it is a positional
  heuristic, not an id carry; (ii) specimen yaw/position are set at
  spawn only (per §10.3) while the sim keeps ticking it under its
  scheduler — over a long harness budget the specimen can drift/turn
  from the requested yaw. The harness captures promptly after the
  ready line (see §B2); T2's live captures are where this would show.

### A4. Interact: pick, precedence, consume/gives, eat interplay — PASS

- **Pick:** `pick_animal` builds entries from tracked `animal_ids` via
  `get`, skipping `health<=0`, sized by **`effective_width/height()`**
  (the continuous baby scale — `animals.rs:838-845` over the continuous
  `scale()` at `:811-821`, matching the render growth curve), then a
  slab ray-AABB test (`pick_animal_from_entries`, `:1379-1437`):
  nearest hit within `reach` wins (ties keep earlier entry), ray
  starting inside reports 0, degenerate dir/reach picks nothing.
  Call-site reach is `gamemode.reach()` (`:3316-3326`). Tests pin
  nearest-over-order, reach cutoff, wrong-direction, inside-box,
  degenerate inputs, and the world wrapper's dead-skip. PASS.
- **Precedence (press-edge):** the pick is computed **before** the tick
  loop (`use_down && was_captured && !screens_active && !escape`,
  `:3316`); `animal_pick_press` keeps it only on the `use_pressed`
  edge (`:3327`). The eat drive inside the tick loop is gated on
  `animal_pick_now.is_none()` (`:3404`) — holding use while aiming at
  an animal never starts eating (an in-progress eat pauses). After the
  loop, the interact branch (`use_pressed && can_act &&
  animal_pick_press.is_some()`, `:3507-3536`) runs **before** the
  block-place/eat branch, swings, cancels any in-progress eat, and
  consumes the press whatever the outcome (including `NotApplicable`).
  `can_act` recomputes the same conjuncts. PASS.
- **Held item + consume/gives:** `held_item_for_interact` — tempt
  override wins even on a depleted slot, else the selected slot's id
  iff count>0 (block slots report block ids; depleted = empty hand) —
  test-pinned. `outcome_consumes` includes the appended
  `Stewed{consume}`/`MooshroomSheared{consume}` (`:784-803`).
  `apply_interact_outcome` (`:826-863`): consume decrements iff no
  override ∧ slot id matches ∧ count>0; `Milked` → `gives=325
  (milk_bucket)` counter (net count unchanged, id-only stacks);
  `Sheared` → `gives=35(wool) dropped`; **`Stewed` → `gives=282
  (mushroom_stew)`** counter with the bowl consumed only on a slot
  match (no hotbar slot holds 320/359 today, so debug-override use
  never decrements — tested exactly as §10.1's conditional reads);
  **`MooshroomSheared` → `gives=40(red_mushroom)x5 dropped`, +5 per
  shear, repeatable** (test loops ×2 ⇒ total 10). `held_item…`/
  `apply_interact_outcome…` tests cover mismatch/override/depleted
  cases. PASS.
- **Eat-drive interplay:** `drive_eating_tick` (`:659-697`) unchanged
  semantics (start iff held+food+count+`can_eat`, cancel on release/
  slot-switch, 32-tick completion decrements) — now additionally
  gated by the animal pick (above) and the `hunger_affects` gamemode
  gate; pause-open and interact-press both cancel eating
  (`:3209-3212`, `:3515-3517`). PASS.

**A overall (I7): PASS.** All envs-off behaviour is inert (director
`None`, no pose forcing, no spawns), all new I7 tests green in the 143,
clippy clean.

## B. I8 — sounds + harness + docs

### B1. `animal_sounds` mooshroom row vs `sounds.json` — PASS

- Mapping (§11.1): Ambient `mob.cow.say` (`animal_sounds.rs:154`),
  Hurt `mob.cow.hurt` (`:185`), Died `mob.cow.hurt` (`:214`),
  Milked/stew → `mob.cow.say` (`:308`, cow|mooshroom arm), Shear →
  `mob.cow.say` FALLBACK/LOW (`:265`), Attack = hurt key via
  `hurt_name`, Born/GrownUp = ambient fallback. Test
  `mooshroom_shares_cow_keys_except_shear` pins mooshroom == cow on
  every variant except Shear (cow `None`, mooshroom `mob.cow.say`),
  every mapped mooshroom name starts `mob.cow.`, stew `Milked` maps,
  LayEgg/Bucked/Tamed silent. PASS.
- **Independent python parse (R4-run):** `sounds.json` has **246 keys**;
  cow keys are exactly `{mob.cow.hurt, mob.cow.say, mob.cow.step}`;
  **zero** `mob.mooshroom.*`/`mob.mushroom.*` keys. Extracting every
  `Some("mob.…")` name from `animal_sounds.rs` (code + expected table)
  yields **36 distinct mapped names, missing = []** — every non-None
  mapped name exists as a key. (Prefix strings like `"mob.squid."` in
  absent-prefix asserts are not mapped names and correctly absent.)
  The in-file test additionally pins 97 non-None cells / 36 distinct
  keys and the absent prefixes **when assets are present** — the tree
  here has the prepared assets, so that test ran for real (9/9 above),
  not soft-skipped. PASS.

### B2. `tools/pose_shot.py` — PASS (one stale doc note, F2)

- **Env exactness vs `play.rs`:** `shot_env` (`:147-160`) strips any
  inherited `CASCADE_POSE*`, then sets `CASCADE_POSE_SHOT=
  <kind>:<age>`, `CASCADE_POSE=<pose>`, `CASCADE_POSE_YAW_DEG=
  format_yaw(yaw)` (integral ⇒ `"90"`), `CASCADE_POSE_SHOT_EXIT_TICKS=
  <int>` (harness default 400, documented as raised above the §10.3
  default 40 so capture finishes first). All four names/values match
  the `play.rs` parsers exactly; kind tokens are byte-identical to
  `POSE_KIND_TOKENS` (15, spawn-id order, snake_case multiword).
- **Pid-match window resolution (no foreign touches):** window found
  only via `wmctrl -l -p` filtered `pid == child pid`
  (`resolve_own_winid`, `:217-229`); zero/multiple candidates ⇒
  BLOCKED, never a guess. Capture is `import -window <that winid>`
  only, PNG-magic checked. No activate/raise/focus commands anywhere.
  Cleanup kills only the child's own process group after verifying
  `pgid == pid` (else pid-only SIGTERM, killpg refused) (`:248-289`) —
  the `fps_harness` precedent, tightened (no elimination fallback).
- **Ready-line wait:** stderr/stdout drained by reader threads; phase 1
  waits for `cascade-pose-shot: ready kind=.. pose=.. yaw=..`
  (`READY_RE`, `:67-68`) then `ready_matches` requires kind+pose+yaw
  equality before any capture (`:325-356`). Set = the frozen §11.2
  enumeration = **55 shots** (30 adult/idle + 7 baby + 4 walk + 3 graze
  + 2 sit + 2 bat + 1 squid + 6 extra-yaw; the "≈47" spec text is
  noted in-file as superseded by its own enumeration). No display /
  missing X tool ⇒ exit 2 with the §11.3b fallback labelled. PASS.
- **Self-test:** R4 ran it — **34 PASS, 0 FAIL, exit 0** (set size/
  dedup/kinds, 16 required filenames, round-trip, `--only`, unknown
  kind, 5 env checks, ready parse/match/mismatch/garbage, yaw format,
  wmctrl parse).

### B3. `tools/compare_animals.py` — PASS-WITH-MINOR (F1)

- **Metrics vs §11.3:** mask = centre ROI (x 20–80%, y 15–85%) pixels
  with euclidean RGB distance **> 24** from the pooled corner-median
  (5×5 corners) background (`:251-306`); aspect = bbox w/h vs the
  frozen table **±15%** (front yaw0 / side yaw90) — table values match
  §11.3 exactly for all 15 kinds, horse-family sharing `.45/1.5`
  (`:60-76`). Palette = species runtime-texture top-5 opaque colours
  × shading `{1,.8,.6,.51}`, per-channel ±12, PASS ≥ 0.50 of mask px
  (`:309-352`, threshold on the min across evaluated shots). Verdicts:
  PASS = all three checks evaluated+pass, FAIL = any evaluated check
  fails, LIMIT = some check unevaluable (missing shot/texture, <20
  mask px), none failed (`:426-432`). All 15 `TEXTURES` paths exist in
  the prepared tree (R4-verified). **Self-test: 12 PASS** — synthetic
  pig PASS (front .71/side 1.14/palette 1.0 via the 0.8-shaded colour),
  wrong-aspect cow FAIL, no-shot sheep LIMIT, report renders all
  three, ±15% boundary, table coverage. PASS on logic.
- **F1 (MINOR, real bug):** `TEXTURES["horse"] = entity/horse/horse_brown`
  (`:88`), but the pose-shot runtime horse is variant 0 = **`horse_black`**
  (play spawns the specimen with variant 0, `play.rs:2476`;
  `HORSE_COAT_TEXTURES[0] = horse_black`, render test-pinned). §11.3
  specifies the species' *runtime* texture, so the palette reference is
  the wrong coat. Impact is mitigated — R4 computed that all five
  `horse_black` top colours fall within ±12 of *some* scaled
  `horse_brown` colour (shared mane/hoof darks), so a spurious FAIL is
  unlikely — but the reference is wrong on its own terms. One-line fix:
  `horse → horse_black` (every kind's pose-shot variant is 0; rabbit
  brown and ocelot wild already match their variant-0 runtime textures).

### B4. Doc corrections — HEADERS PASS / reference doc stale (F2)

- **Rabbit header** (`model_rabbit_squid_bat.rs:35,49`): coverage now
  **854/898**, remnant **44 opaque px** with the row/col breakdown
  (the residual "864" mention at `:37` is explicitly labelled the
  earlier wrong bounding-rect figure — correct as history, not a
  stale claim). PASS.
- **Horse header** (`model_horse_wolf_ocelot.rs:27-38`, cf. `:267`):
  alpha sentence now six-coats-identical **plus chestnut caveat
  (4627 px, +7 row68 cols {2,3,4,51–54})** and **15 files + 3 armor**
  (= 18 recursive). PASS. Both corrections are doc-text only in the
  headers (geometry changes in these files belong to I5/I6 Batch C2,
  R3's scope).
- **F2 (MINOR):** `docs/waves/wave-06-animals.md` still marks all I7
  wiring **PENDING-I7 / "specced, not in tree"** (§§4–6: lines 9, 20,
  25, 127, 137–140, 154, 203–206, and the all-LIMIT table `:214-228`),
  and `pose_shot.py:26-32` + its `BLOCKED-ON-I7` detail string
  (`:346`) and `compare_animals.py:490,651` carry the same premise.
  I7 has landed (§A above; 143 tests green), so these statements now
  disagree with the tree — by the reference doc's own rule (line 10)
  that disagreement is an R4 finding. The still-true half is that
  *live captures* are owed (T2); the fix is wording (PENDING-T2), not
  code paths. The rest of `wave-06-animals.md` transcribes landed
  state accurately (15-kind table, mooshroom stew/shear, §9.4 pointer,
  env table, 97-cell sounds pin, shot-set arithmetic).

## Findings summary

| # | Sev | Where | Finding |
|---|---|---|---|
| F1 | MINOR | `tools/compare_animals.py:88` | Horse palette reads `horse_brown`; pose-shot runtime (variant 0) is `horse_black`. Mitigated by palette overlap (R4-computed), fix is one line. |
| F2 | MINOR | `wave-06-animals.md` §§4–6; `pose_shot.py:26-32,346`; `compare_animals.py:490,651` | Stale PENDING/BLOCKED-ON-I7 premises post-I7-landing. Live captures remain T2-owed; reword to PENDING-T2. |
| F3 | LIMIT | `play.rs:3013-3030` (pose specimen ID) | Specimen matched to its render snapshot by position equality; yaw/pos set at spawn only while sim ticks it. Spec-literal; harness captures promptly. Note for T2 captures. |

No functional defects found in I7 `play.rs` or the I8 sounds mapping;
no scope violations (I7 confined to `play.rs`; I8 doc hunks doc-only;
harness touches only its own child's window/process group).

## Overall verdicts

- **A (I7 `play.rs`): PASS** — A1/A2/A3/A4 all pass; 143 game tests
  (137 + 6 new) green, clippy `-D warnings` clean, env-off inert.
- **B (I8 sounds+harness+docs): PASS-WITH-MINOR-FINDINGS** — B1 PASS,
  B2 PASS, B3 PASS-WITH-MINOR (F1), B4 headers PASS / reference-doc
  staleness (F2). Sounds 9/9, pose self-test 34/34, compare self-test
  12/12, sounds.json parse clean (246 keys; cow exactly
  `{say,hurt,step}`; 36/36 mapped names present).
- **R4 overall: CONDITIONAL PASS** — both minor findings are
  integrator-fixable without code-path risk (one palette path string;
  doc wording). Live-capture verdicts (the 55-shot set, natural-spawn
  demo, pose report with measured verdicts) remain owed by T2/§14.3
  and are not claimed by this review.
