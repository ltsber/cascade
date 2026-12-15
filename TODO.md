# Minecraft Java 1.8.9 → Rust Reimplementation — Master TODO

Canonical progress tracker for this project. **Never mark a feature “fully
compatible” without differential evidence against the original 1.8.9.**
Status vocabulary (only these): `Not started` · `Researching` ·
`Implementing` · `Implemented` · `Tested` · `Verified against original` ·
`Incomplete` · `Blocked`.

## HIGH PRIORITY — stopped-agent completion queue (2026-12-14, user directive)

Cap: **max 10 subagents concurrent**. Server restarts repeatedly killed agents
after code landed but before reports/wiring finished. Complete these FIRST,
in order, before new wave work beyond Wave 4 Batch A:

- [ ] **RESUME QUEUE (checkpoint 2026-12-15, user stop; resume on "continue")**:
  1) B1/B4 iron+gold Fortune flag — B4 correct (no multiplier), fix B1
  `fortune_multiplier` + header claim. 2) Wire B1 registry drops into play
  breaking completion (particles seam currently empty drops; item entities
  owed). 3) Wave-7 Verifier + formal gate sign (988-test tree green at
  checkpoint; bound cert owed competitor-free). 4) Worldgen R3 density fit
  → R4 surface/bedrock → R5 carve wiring → R6 populate (trees/grass) →
  R7 structures exact → R9 100+ seed sweep vs original. 5) Egg credit slot
  in hotbar. Checkpoint state in `docs/PROGRESS.md` CHECKPOINT section.

- [x] **HUD wiring** — DONE (D2-verified in tree 2026-12-15): `mod hud;` in
  `main.rs:31`, `hud_icons` field + init in PlayApp (`play.rs:1406`, `:1602`),
  `crate::hud::draw(...)` after the crosshair block (`play.rs:2647`, vitals
  gated on gamemode via `show_vitals`). Live bottom-of-window visibility not
  re-run by D2 (no live run in this pass); certifying live reruns remain open
  below. — `Implemented` (wiring verified in tree)
- [x] **Eat hook** — DONE (D2-verified in tree 2026-12-15): bread 297 /
  apple 260 / steak 364 in `HOTBAR` with counts 3/1/2 (`play.rs:68-90`);
  `drive_eating_tick` (`play.rs:649-687`) starts on RMB-held via
  `survival::start_eating`, ticks `tick_eating` to the 32nd-tick completion
  (hunger/sat applied, stack decremented), called from the 20 Hz accumulator
  (`play.rs:2308-2329`, gamemode-gated) feeding `hand.eating` (`:2329`); unit
  pins at `play.rs:3248+`. Live play not re-run by D2. — `Implemented`
  (wiring verified in tree)
- [x] **Hand live verify** — wiring DONE in tree (D2-verified 2026-12-15):
  `mod hand;` (`main.rs:30`), `HandState` in PlayApp (`play.rs:1403`),
  `observe_tick` per tick (`:2285`), `trigger_swing` on break/place (`:2385`,
  `:2403`), held-item + arm mesh built and drawn per frame
  (`build_hand_mesh` / `draw_mesh` Cutout, `:2542-2550`). Live captures (held
  item bottom-right, swing on break) ✓ per integrator brief; D2 did not
  re-run a live capture (no cargo/live run) — certifying live reruns remain
  open below. — `Implemented` (wiring verified in tree; live per brief)
- [x] **Swim live verify** — code + tests DONE in tree (D2-verified
  2026-12-15): FIXA2 liquid constants/drag and swim-up in `player.rs`
  (liquid latch `:413-418`, jump/swim-up step `:445`), pins
  `water_jump_hold_rises_no_ground_jump` (`:827`),
  `water_surface_bob_is_bounded` (`:943`), `lava_slower_sink_and_swim`
  (`:904`) — was user bug "walks in water". Completer live check ✓ per
  integrator brief (`docs/PROGRESS.md:4`: completer verifying live at its
  write time); D2 did not re-run the in-window check. — `Implemented`
  (code/tests verified in tree; live per completer brief)
- [ ] **Rotten-flesh test**: `rotten_flesh_hunger_roll_seeded_and_rng_discipline`
  fails sweep-coverage assertion (completer: 114/115 sim). Fix test design
  (vary RNG stream position per completer interim note). Update (D2,
  2026-12-15): test redesigned in tree — `survival.rs:1802-1848` now varies
  RNG stream position per seed (`skip = seed % 23`) and asserts hit+miss
  coverage; pass still pending a sim rerun (D2 ran no cargo), so this stays
  open until T1.
- [x] **Relight on block edit** — DONE (D2-verified in tree 2026-12-15):
  `VoxelWorld::set_block_and_relight` / `recompute_sky_light`
  (`voxel.rs:65`, `:119`) with edit-relight tests
  (`digging_hole_relight_lights_shaft_and_attenuates_tunnel`, `voxel.rs:1190`;
  `digging_underwater_floor_relights_through_water`, `:1430`); `play.rs`
  recomputes sky light before reprepare on edit (`play.rs:1773-1796`). Tests
  present in tree, not re-run by D2 (no cargo). — `Implemented` (in-tree
  tests; rerun owed to T1)
- [x] **W4-I1 entity atlas** — DONE: `build_entity_atlas` at pitch 64 with
  the exact 5-sprite allowlist (pig/sheep/sheep_fur/cow/chicken), soft-skip
  on missing dir/files and oversize Skip-never-Error, block path
  bit-identical — R1 PASS (`docs/waves/wave-04-r1.md` §A). — `Implemented`
- [x] **W4-I2 model.rs** — DONE (core): PartBox + box-to-mesh builder +
  pig/sheep/cow/chicken part tables in tree, R1 PASS on the model core
  (§B1-B8) and R3 PASS species tables. The renderer `set_entity_atlas`
  binding + `play.rs` wiring landed in the working tree during this D2
  pass (KD#21 Fixed-in-working-tree; R1/R4 re-review owed). —
  `Implemented` (model core; binding see KD#21)
- [ ] **ALL blocks exact (user directive 2026-12-14, start NOW)**: every 1.8.9
  block (incl. unobtainable: barrier, portal, fire, still liquids, etc.) with
  original models (blockstate/model JSON loaded at runtime, mesher builds real
  shapes: slabs/stairs/fences/torches/plants/rails…), full properties
  (hardness, blast resistance, harvest tool+level, drop table with rates,
  Fortune/Silk-Touch rules), survival breaking TIMES per block (hold to break,
  crack stages 0–9 + break particles), drops as item entities on break.
  Creative stays insta-break. Pick-block (middle-click) + debug give for
  unobtainable blocks. Verify per-block vs original values.
- [ ] **Mob spawning fixes (continuing)**: natural spawn density at small
  radii, sheep graze converts grass→dirt, chicken egg item entities, animal
  edge/void safety, despawn hygiene — audit + fix top live issues.
- [ ] **Pause menu + Options/Video/Controls/Language/Music&Sounds/Chat
  screens, fully wired, pixel-faithful looks** (user directive 2026-12-14):
  REBUILD (not copy) vanilla 1.8.9 screens in Rust — pause (Esc), options
  (FOV/render distance/graphics/GUI scale/particles/bobbing/difficulty),
  video settings, mouse settings (sensitivity/invert), keybinds screen with
  click-to-rebind, language list from assets with locale string resolution,
  music & sounds + chat settings sliders. Looks: dirt-tile darkened
  background, widgets.png button textures (normal/hover/disabled), textured
  sliders, text shadow/tint per vanilla. Persist settings to disk; apply
  live (FOV, render distance -> streaming radius, graphics/smooth ->
  re-prepare, GUI scale -> zoom, sensitivity/invert -> look, bobbing).
- [x] **Gamemode toggle + HUD visibility** — DONE (D2-verified in tree
  2026-12-15): `G` dev-toggle Creative<->Survival (`gamemode_after_toggle`
  `play.rs:574-577`, edge-detect call site `:3282-3285`, `set_gamemode`
  `:2768-2781`) using sim GameMode rules; vitals gated on
  `gamemode.hunger_affects()` (`show_vitals`, `play.rs:3813`), survival
  tick likewise gated (`tick_survival`, `play.rs:3410-3411`); pin
  `gamemode_toggle_cycle_and_rules` (`play.rs:4108`). Live play not re-run
  by D2 (no live run in this pass) — certifying live reruns remain open
  below. — `Implemented` (wiring verified in tree)
- [x] **Fluid flow simulation** (user report: "water not spreading"): 1.8.9
  flowing liquids in voxel tick — downward priority, spread 7, level meta,
  falling state, lava slow + obsidian interaction note. Raycast-through-
  fluids + underwater light owned by WATERFIX agent (see D2 update below). Update (D2,
  2026-12-15): the WATERFIX sub-item is DONE in tree — raycast passes through
  fluids (`voxel.rs:985` `raycast_passes_through_fluids_deliberate_diff_from_former_play`)
  and underwater floor relight is test-pinned (`voxel.rs:1430`); fluid-flow
  spreading itself has no tick in tree (grep found no fluid-flow/spread
  implementation), so this bullet stays open for the flow simulation.
  Wave-7 update (D2, 2026-12-15): DONE — pure sim `tick_fluids`
  (`crates/mc189-sim/src/fluids.rs`, 17/17, R2) + play hook
  `fluid_step`/`step_fluids` with fluid cache, one reprepare per affected
  chunk, env-gated flow demo (`flow_demo_basin_placement` pin; live spread
  corroborated in `a2.log` ticks 0–95, writes 4–38, R4 §2 — T2 shot
  judgement still owed, see Wave 7 section). Simplifications +
  placement-into-fluid guard tracked as KD#33. — `Implemented` (flow sim +
  hook + demo landed W7; live shot judgement owed to T2)
- [ ] **Exact seed world generation** (user directive 2026-12-14, after current
  agents finish): make chunk generation EXACTLY like the original for the
  same seed — fit in SEEDCHECK order: GenLayer biome sequence first (0%
  biome match measured: ours Forest/Savanna land vs original Deep Ocean),
  then noise primitives (shuffle/octave seeding), then density constants,
  surface rules, heightmap. Golden-chunk diffs per stage; no hand-waving.
- [ ] **Trees/grass/decoration spawning**: decorate stage wired into the game
  (trees, grass, flowers, lakes) with vanilla per-chunk RNG consumption order.
- [ ] **All structures from Java 1.8.9, exactly**: villages, mineshafts,
  ocean monuments, strongholds, desert/jungle temples, witch huts, dungeons,
  spawner rooms — placement + piece generation identical for seed, verified
  per structure against original saves.
- [ ] **100+ seed verification sweep**: generate 100+ seeds in Rust vs
  original (fresh original chunks per seed via local install, read-only),
  compare biome/heightmap/block hashes; fix every mismatch class found;
  re-run until exact. (Existing 11-seed candidate baselines are NOT the
  oracle — original-generated chunks are.)
- [ ] **Certification reruns** (blocked by open windows): bare-wake certifying
  run + restated-bound walks when no Cascade window is open (close windows,
  then `tools/bare_wake_check.py` strict + stream_classify walks). Update
  (D2 Wave 7, 2026-12-15): still open — no certifying/PERF run in-tree at
  D2 check (PERF1/PERF2 pending, see Wave 7 section); this bullet is not
  ticked by the Wave-7 landing.
- [ ] **Water distance streaks** (FIXINV2 ticket #1): NEAREST minification +
  double-blended fluid sides — renderer wave (atlas gutter/mip policy).
  Update (D2 Wave 7, 2026-12-15): gutter pad 4 + filter-by-texture +
  fluid back-quad removal landed (KD#16 Fixed block path, KD#17/#19);
  live water/grass close-up judgement still owed to T2, so this bullet
  stays open.
- [ ] **Wave 4 Batch B/C**: I3 (entity texture binding+pose), I4 (sim
  framework), I5 (goals), I6 (headless scenarios), I7 (play integration,
  gated on hand wiring), I8 doc done. Then R/T/PERF/D/Safety/Verifier.
  Status (D2, 2026-12-15): I3/I4 code done R2 (I4 CONDITIONAL on Batch-C
  tests), I5/I6 done R3 PASS, I7 wiring landed during D2 pass pending
  re-review (KD#21), I8 sounds stub in tree (KD#22); R4 landed (I7 FAIL blocker /
  I8 PASS, `wave-04-r4.md`); T1/T2/PERF/Safety/Verifier pending — see the
  Wave 4 section below.

## Standing rules (apply to every task below)

- [ ] **Exact 1.8.9 parity is priority #1**, then correctness/completeness,
  reliable architecture, thorough testing, performance/memory, development
  speed — in that order. No deadline. Slow, careful, methodical work.
- [ ] **Rust only in the final game**: no Java, Kotlin, JVM, JNI, launching /
  wrapping / delegating to the original Java game. Final binary runs with
  **no Java installed**. (Java may be used *during development only* as a
  differential-test oracle, never shipped or required at runtime.)
- [ ] **Do not add features absent from 1.8.9. Do not modernize UI, redesign
  gameplay, change defaults, remove legacy mechanics, or simplify systems to
  finish faster.** No placeholders presented as final. No stopping at a
  playable prototype and calling it complete.
- [ ] **Legal/assets**: inspect locally installed files for compatibility
  research only. Never copy Mojang proprietary source into the Rust code.
  Never bundle/redistribute Mojang assets. Runtime **asset-loading mechanism**
  uses the user's own legally obtained installation (asset index / jar /
  resource packs) read-only. Never substitute arbitrary placeholder assets
  and claim completeness.
- [ ] **Original installation is read-only.** All differential tests use
  copies / temp worlds. Never mutate the user's saves, instances, or config.
  All new work lives in this workspace (`~/minecraft-1.8.9-rust`).
- [ ] Unlimited token budget is authorized: do not conserve tokens at the
  expense of quality, reasoning, research, implementation, or verification.
  Think before implementing; consider multiple approaches and trade-offs;
  check edge cases and exact numerical behavior; cross-check multiple
  sources; root-cause bugs (no superficial fixes); refactor bad foundations
  instead of building on them; never assume “compiles” means “works”.
- [ ] Work independently with sensible technical decisions; do not repeatedly
  ask permission for ordinary decisions. Ask the user only when access,
  permissions, or genuinely missing information blocks progress. Do not ask
  the user to describe features discoverable from the installation.
- [ ] Internet research is allowed/preferred where needed. Machine search
  policy: `gai` first (one batched call), built-in search only if gai fails.
- [ ] Every discovered difference vs. the original becomes a tracked entry
  in `KNOWN_DIFFERENCES.md` and a failing/queued differential test.

## Hardware constraints (shape every build/CI choice)

- [ ] Intel i3-5005U (2c/4t), 4 GB RAM (3.7 GiB seen), NVIDIA 930M 2 GB +
  Intel HD 5500, Arch Linux, HDD (~141 GB free on `/home/ltsber`).
- [ ] Incremental compilation, **limited Cargo jobs (≤2)**, small crates,
  debug-info discipline; prefer external CI where possible. Do **not** require
  30–50 agents/builds to run locally simultaneously; run staged batches.

---

## Phase 0 — Todo, workspace, project management

- [x] Create this master `TODO.md` containing every requirement from the
  user's full specification. — `Verified against original` (n/a; doc done)
- [x] Initialize git repo in `~/minecraft-1.8.9-rust` (branching/worktree
  strategy for agents; central architect owns shared core interfaces).
  — `Implemented` (initial commit at foundation skeleton)
- [x] Create Rust workspace skeleton (crates below), `.cargo/config.toml`
  with `jobs = 2`, `.gitignore` (target/, assets never committed).
  Two foundation crates implemented+tested (`mc189-java-math`,
  `mc189-nbt`). — `Implemented` (Wave 1, 2026-12-14: unified — all 16
  crates are root-workspace members; the former per-crate TEMP
  `[workspace]` tables and crate-local `Cargo.lock` files were removed.
  See “Wave 1 (Foundation & Safety)” below for verification.)
- [ ] Create and keep current: `ARCHITECTURE.md`, `COMPATIBILITY.md`,
  `RESEARCH.md`, `MODDING.md`, `PROTOCOL.md`, `WORLD_FORMAT.md`,
  `ROADMAP.md`, `TESTING.md`, `KNOWN_DIFFERENCES.md`, this `TODO.md`.
  — `Implementing`
- [ ] `COMPATIBILITY.md`: matrix of every system × status, evidence links.
  `KNOWN_DIFFERENCES.md`: every mismatch, severity, owner, test. — `Not started`

## Wave 1 (Foundation & Safety) — 2026-12-14

Evidence: `docs/waves/wave-01-spec.md` (S1), `docs/waves/wave-01-log.md`
(D1), `docs/PROGRESS.md`. At D1 log time the wave was IN PROGRESS — exit
gate NOT met (log §1/§5/§7); items below are only what the log/spec verify
or the implementers reported. Cargo-shaped results were UNVERIFIED pending
T1 (full matrix) + V1 (final `gate.sh` run) at log time — do not cite
Wave 1 as gate-green until V1 records exit 0.

- [x] Workspace unification — DONE 2026-12-14: all 16 crates are
  root-workspace members (root `Cargo.toml` `members`, 16/16 dirs);
  per-crate TEMP `[workspace]` tables removed (0 left) and crate-local
  `Cargo.lock` files removed (single root `Cargo.lock` governs); every
  crate manifest inherits `edition`/`license`/`rust-version` via
  `*.workspace = true` (2021 / MIT / `1.74`), no crate-local `[profile.*]`
  remains. Verify: `cargo metadata --offline --no-deps --format-version 1`
  (expect 16 packages); `grep -rn '^\[workspace\]$' crates/*/Cargo.toml`
  (expect none); `ls crates/*/Cargo.lock` (expect none). Evidence: log §3,
  §6.1. — `Implemented`
  - [x] Exception closed in Wave 2: the 8 orphan crate-local `target/`
    dirs (~3.1 GB at Wave-1 `du`: anvil, audio, game, gui, registry,
    render, sim, testutil) are deleted (~3.0 GB freed), verified absent
    2026-12-14; root `target/` intact. (Wave-1 state was: still on disk,
    deletion pending.) Tracked in `KNOWN_DIFFERENCES.md` (#9, Fixed).
    — `Implemented` (see Wave 2 section below)
- [x] Clippy/fmt sweep — agent-reported clean (UNVERIFIED pending T1/V1 at
  log time): `mc189-render` clippy PASS re-run (I3; mesher/atlas fmt +
  fixes); `mc189-sim` sweep (I5: `entities.rs` `map_or(false,…)`
  → `is_some_and` ×7, survival NaN-safe negated comparisons, `redstone.rs`
  fmt, inventory single-match → `if let` — ceil-half kept manual at
  Wave-1 time (superseded in Wave 2: `div_ceil`, KD#7 Fixed — see Wave 2
  section)); `mc189-gui` (I4: splash elided-lifetime fix,
  derivable `Default`s verified, manual `VideoOptions`/`Options` defaults
  untouched); `mc189-game` (I7, after I5: fmt residue in `play.rs`/
  `main.rs`); confirm-zero for the other crates measured PASS at spec
  time (spec §1: core, java-math, nbt, world, worldgen incl. examples,
  assets, cascade-launcher, protocol47, anvil, registry, testutil,
  audio). Reported test counts reconciled by D1 grep (log §3: 463 run +
  5 ignored across 16 crates) but no cargo re-run by D1. —
  `Implemented` (agent-reported; T1/V1 still to independently confirm
  workspace-wide clippy `-D warnings` + `cargo fmt --all --check`)
  - [ ] Tracked debt, partially fixed in Wave 2 (game mod-level allows,
    `crates/mc189-game/src/main.rs`, policy comment :8-22). At Wave-1
    time `#[allow(dead_code)]` sat on `mod panorama;`, `mod panorama_gl;`,
    `mod voxel;`, plus
    `#[allow(clippy::needless_range_loop, clippy::field_reassign_with_default)]`
    on `panorama_gl` and `#[allow(clippy::manual_range_contains)]` on
    `voxel`. Wave-2 update: voxel `dead_code` allow (and former
    `manual_range_contains` allow) REMOVED — `voxel` is live code via the
    `play.rs` dedupe onto `VoxelWorld`; panorama/panorama_gl `dead_code`
    allows remain until the main-menu wiring lands (Waves 26–35), and
    the `panorama_gl` test-code clippy allows remain (owner fix
    pending). Removal conditions otherwise unchanged: drop each panorama
    allow when its caller / test-code fix lands. Allows sit at the mod
    declarations only, never inside those modules; at MSRV 1.74
    `#[expect]` is unavailable (1.81), so they must be removed by hand
    when the condition clears (log §6.2–6.3). Tracked in
    `KNOWN_DIFFERENCES.md` (#8, Partially Fixed). — `Incomplete`
    (panorama part only; voxel part Fixed)
- [x] Gate script (`scripts/gate.sh`, I8 audit/harden): exists and is
  executable. Run: `scripts/gate.sh` (default: fmt + workspace
  build/test/clippy, fallback crates, `tools/check_public_tree.py
  --history`, launcher + game smokes); `scripts/gate.sh --quick` (same
  core stages; skips smokes + release build); `scripts/gate.sh --release`
  (default stages PLUS release `mc189-game` build + `cascade --help` on
  the release binary; wins over `--quick` if both given). Env:
  `CARGO_BUILD_JOBS` default 2, clamped ≤2; `TMPDIR` default
  `/home/ltsber/.cache/mc189-tmp`; network-capable cargo calls run
  `--offline`. Exit codes: 0 = every stage PASS or SKIP, 1 = at least
  one stage FAIL, 2 = usage/setup error (bad flag, cannot cd/create
  TMPDIR). Stage list/contract: `scripts/gate.sh` header + log §1. —
  `Implemented` (script present/audited; no authoritative full gate run
  recorded in-tree at log time — V1 owns the final run, log §7)
- [x] Golden-harness tooling (candidate only):
  `crates/mc189-worldgen/examples/golden_hash.rs` exists (FNV-1a hash
  spec v1; empty-chunk hash pinned `0xc00e37e738ae6104`); CANDIDATE
  baselines for the 3 user seeds (`new-world` -4731273322343239275,
  `fps-test-cr` 3364116392406593341, `fps-test-world` -3369461037977538742,
  chunk (0,0)) recorded in the wave log §4. These are candidate hashes
  freezing current output — NOT vanilla goldens (terrain generator
  unverified vs vanilla 1.8.9, `KNOWN_DIFFERENCES.md` #2b); never cite
  them as 1.8.9 behaviour. — `Implemented` (tooling + candidate recording)
  - [ ] Vanilla fitting NOT done: fitting the generator against
    original-generated golden worlds is Waves 16–25 (Worldgen exactness);
    Phase 4 and Phase 14 differential harnesses vs the original remain
    `Not started` (see annotations there). Wave-2 update (closes the
    log §4/G1 on-disk gap): `crates/mc189-worldgen/examples/golden_capture.rs`,
    on-disk `tests/golden/seeds.txt` (11 == REGISTRY) +
    `<slug>_dim0.golden.txt` baselines now exist in-tree as a CANDIDATE
    complement to the frozen FNV pin (not vanilla goldens, KD#2b); T2
    capture-twice / corrupted-golden checks still pending at Wave-2
    write time. Vanilla fitting itself remains Waves 16–25. —
    `Incomplete` (candidate capture DONE in Wave 2; vanilla fit not done)

## Wave 2 (Foundation hardening cont.) — 2026-12-14

Evidence: `docs/waves/wave-02-spec.md` (W2-S1), `docs/waves/wave-02-log.md`
(D1), `docs/waves/wave-02-perf1.md` (PERF1), `KNOWN_DIFFERENCES.md`.
**Wave 2 is CLOSED — PASS-WITH-WAIVER (`a045cfc`, 2026-12-14)**; see the
gate bullet below (KD#12 host-jitter waiver; the historical FAIL-stated
PERF2 verdict under the superseded bound is retained, not rewritten).
Items below that resolve a KD say "fixed in Wave 2 working tree" where a
resolution commit was pending at Wave-2 write time.

- [x] Streaming budget in `play.rs` — DONE: three deduped nearest-first
  queues (`pending_gen` / `pending_prepare` / `pending_reprepare`), pump
  priority prepare > generate > reprepare, centre-only synchronous
  startup, shared `prepare_chunk_now` edit path, `CASCADE_STREAM_JOBS`
  parse (none/garbage → 1, `0` legacy-unlimited, >8 → 8),
  `cascade-stream` / `cascade-stream-settled` probe, scripted walk.
  Settled oracle (PERF1): A/B `vertices_desired` equal at (6,3) (282072;
  loaded/prepared 109/109, idle `jobs=0` windows). Includes the F3 C5
  fix: `pending_reprepare` retained + re-sorted on centre jumps instead
  of cleared (KD#11 Fixed; R1 finding, latent case unit-pinned). Code /
  probe DONE; exit-gate bounds verdicts remain unsigned (see gate
  bullet). — `Implemented`
- [x] Voxel dedupe onto `VoxelWorld` — DONE: `play.rs` routes through
  `VoxelWorld` (`load_chunk`/`is_loaded`/`block`/`set_block`), former
  `WorldAdapter`/`raycast_voxel`/`BlockHit`/`light_chunk` deleted,
  `voxel::raycast` adopted wholesale, private sky fill aligned to former
  play semantics; differential + fill-parity pins in `voxel.rs`. Voxel
  `dead_code` (and `manual_range_contains`) allows removed — voxel is
  live code (KD#8 voxel part Fixed). Degenerate start-inside /
  finiteness-guard raycast diffs are pinned DELIBERATE (log §5.8).
  — `Implemented`
- [x] Inventory count-255 fix — DONE: `(count + 1) / 2` →
  `count.div_ceil(2)` (`crates/mc189-sim/src/inventory.rs`): 255 ->
  take 128 / remain 127, counts ≤254 unchanged,
  `#[allow(clippy::manual_div_ceil)]` removed; pins
  `right_pickup_half_ceil_255` + sweep 0/1/2/3/254/255. KD#7 Fixed
  (fixed in Wave 2 working tree). — `Implemented`
- [x] Orphan `target/` cleanup — DONE: all 8 crate-local dirs deleted
  (~3.0 GB freed), verified absent 2026-12-14; root `target/` intact.
  KD#9 Fixed. (Supersedes the Wave-1 exception above.) — `Implemented`
- [x] Focus/wake polish L1+L2 — DONE (L3 rejected): L1
  `with_active(true).with_visible(true)` in `run()` and L2 pre-frame
  `request_repaint()` kick in `new()` landed; L3
  `ViewportCommand::Focus` rejected in code (focus-steal / first-paint
  race). No auto cursor capture. Bare-launch outcome (≥5 windows/40 s
  bare) still PENDING T2 (integrator-signed exception is the alternative
  exit path) — code DONE, wake exit item unsigned. — `Implemented`
- [x] Golden capture complement — DONE: new `golden_capture` example
  (ChunkGolden v1 single-part stream freeze), `tests/golden/seeds.txt`
  (11 == REGISTRY) and 3 user-seed CANDIDATE baselines
  (`<slug>_dim0.golden.txt`, radius-1 cross, 5 chunks/file). Complements,
  never supersedes, the frozen FNV pin (untouched; FNV wins conflicts);
  baselines are CANDIDATE output, not vanilla goldens (KD#2b).
  — `Implemented`
- [x] `-h`/`-V` CLI aliases + `main.rs` allow audit — DONE: `-h` ≡
  `--help`, `-V` ≡ `--version` (pure helpers + tests, USAGE shows both
  spellings; other CLI behaviour preserved). Allow audit: voxel allow
  gone (KD#8 voxel part Fixed, above); panorama/panorama_gl `dead_code`
  allows retained until the Waves 26–35 wiring, `panorama_gl`
  test-code clippy allows remain (owner fix pending). Binary exit proof
  (`-h`/`-V` -> 0, `--bogus` -> 2) is T2's — pending, see gate bullet.
  — `Implemented`
- [x] Wave-2 exit gate — **CLOSED (PASS-WITH-WAIVER, `a045cfc`,
  2026-12-14)**: T1 full-matrix PASS (491 tests run = 470 Wave-1 + 21
  new, zero lost; fmt / test / clippy / build / golden / smokes). The
  strict Wave-2 bound (`max≤60ms`, `hitches==0`) was **waived** by the
  integrator for the measured host jitter floor (zero-work idle frames
  59.5–61.8ms; KD#12) — PERF2's FAIL-stated verdict under the superseded
  bound is retained historically, not rewritten. For Waves 3+ the bound
  is restated in `docs/waves/wave-03-spec.md` §5 (see Wave 3 section
  below). — `Implemented` (gate closed with waiver)

## Wave 3 (Foundation cont.) — 2026-12-14

Evidence: `docs/waves/wave-03-spec.md` (S1), `docs/waves/wave-03-log.md`
(D1; banner IN PROGRESS at log time), `docs/waves/wave-03-r1.md` …
`wave-03-r4.md` (R1–R4), `KNOWN_DIFFERENCES.md` #12 annotation + #13–#19.
At write time Wave 3 is **uncommitted working-tree state** and the exit
gate is **NOT met** (T1/T2/PERF/Safety/Verifier pending, log §§1–2/§5);
items below marked done are reviewer-verified at R-level only, not
gate-certified.

- [x] Spec — DONE: `docs/waves/wave-03-spec.md` (S1; restated bound §5,
  frozen FNV/ChunkGolden invariants, per-agent ownership/evidence-in-tree
  rule). — `Implemented`
- [x] Runbook bound restatement — DONE: runbook §8.2 == spec §5 (I1,
  R1 PASS in `wave-03-r1.md`); KD#12 annotated in `KNOWN_DIFFERENCES.md`
  (restated bound budgets the jitter floor via spec §5 +
  `tools/stream_classify.py`, waiver history retained). — `Implemented`
- [x] Stream-bound classifier — DONE: `tools/stream_classify.py` (I7,
  R4 PASS; `--self-test` 20/20, encodes G1–G3/D1–D2 + load rules).
  — `Implemented`
- [x] FPS harness — DONE: `tools/fps_harness.py` (I8, R4 PASS with
  notes; threaded-reader method, activation == runbook §4.2).
  — `Implemented`
- [x] Bare-wake tool — DONE: `tools/bare_wake_check.py` (I6, R3 PASS
  labelled; live run PASS with competitor present,
  `certifying_clean_desktop=false` — certifying rerun still owed below).
  — `Implemented`
- [x] Border click-test tool — DONE (harness); border effect **LIMIT**
  (LIMIT-REACH): `tools/border_click_test.py` (I2, R2 PASS as a harness;
  all six live runs contaminated, effect not proven — quiet rerun owed
  below). — `Implemented`
- [x] Golden baselines 11/11 — DONE: 8 new candidate files + 3 committed
  (`*_dim0.golden.txt`, I4; R3 independent recapture byte-identical
  11/11, `GENERATOR_LABEL` frozen; candidate vs vanilla unchanged,
  KD#2b). — `Implemented`
- [x] Mouse sensitivity fix — DONE: `look_delta` X11 half-scale
  (`play.rs:437-451`; I3, R2 PASS; 2.000x delivered → net 1.000x,
  Wayland unchanged). KD#13 Fixed (Wave 3, working tree). — `Implemented`
- [x] Legacy +32 verts — CLOSED-attributed: external block-break on the
  shared desktop (single Wave-2 sample; Wave-3 clean A/B identical
  245/245 per-chunk, live +16 repro in chunk (0,0); pump exonerated,
  H1/H2/H3 rejected; I5/R1 PASS, no pump fix). KD#14 Closed-attributed
  (not a code difference); `CASCADE_STREAM_DEBUG_VERTS` probe retained.
  — `Implemented`
- [x] Depth-mask fix landed — reorder in working tree
  (`glow_renderer.rs:906` `depth_mask(true)` before the :908 clear);
  **live A/B verification by GLITCHINV pending** at write time, so this
  is not yet Verified/Fixed. KD#15: Fix landed, verification pending.
  — `Implemented` (fix landed; verification pending)
- [ ] T1/T2/PERF/Safety/Verifier — PENDING: no in-tree verdicts
  (`wave-03-t1.md`/`wave-03-t2.md`/`wave-03-perf1.md`/`wave-03-perf2.md`/
  `wave-03-safety.md`/`wave-03-verifier.md`) at log time; restated-bound
  certification, workspace 494 reconciliation, and dual `gate.sh` runs
  are all still owed.
- [ ] Border quiet rerun — owed by T2: single Cascade, load-labelled,
  current harness with post-I3 binary (`--mouse-factor 1.0`),
  HUD-confirm `pos x ∈ [15,16)` before transcribing any tool PASS;
  else honest LIMIT-REACH transcription.
- [ ] Bare certifying rerun — owed: clean-desktop bare launch
  (≥5 `cascade-fps` windows/40 s, `certifying_clean_desktop=true`), or
  clean FAIL + integrator-signed exception, or labelled
  BLOCKED-WINDOW-STATE rollover to Wave 4 (gate item 7). The existing
  labelled competitor-present PASS certifies nothing.

## Wave 4 (Animals I) — 2026-12-15

Evidence: `docs/waves/wave-04-spec.md` (S1), `docs/waves/wave-04-log.md`
(D1; banner IN PROGRESS at log time), `docs/waves/wave-04-r1.md` (R1:
I1 PASS, I2 core PASS, renderer binding FAIL), `docs/waves/wave-04-r2.md`
(R2: I3 PASS, I4 CONDITIONAL PASS on Batch-C tests),
`docs/waves/wave-04-r3.md` (R3: I5/I6 PASS), `docs/waves/wave-04-r4.md`
(R4 landed during this D2 pass: I7 FAIL blocker / I8 PASS),
`KNOWN_DIFFERENCES.md` #20–#23 (D2). **Exit gate PENDING (NOT met):** no
T1/T2/PERF/Safety/Verifier verdict files in-tree at D2 read time, R4 I7
FAIL is open, and R1 re-review of the binding is owed; per log §1 the
banner stays IN PROGRESS until the Verifier runs the full gate on the
settled tree. D2 read note: the
FIXBIND renderer half (`set_entity_atlas` + `GlowRenderer` entity
texture, KD#21) is present in the working tree at D2 read time (modified
`glow_renderer.rs`/`lib.rs`, uncommitted) although the D1 log predates
it; the `play.rs` wiring half landed during this pass (see KD#21).

- [x] Entity atlas (I1) — DONE: second atlas at pitch 64, exact 5-sprite
  allowlist, soft-skip/oversize-Skip, block path bit-identical (R1 PASS,
  log §3.1). — `Implemented`
- [x] Model system (I2 core) — DONE: `model.rs` `PartBox`/`PartPose`/
  `build_part_mesh` (24 verts / 36 indices per box) + 4 species tables,
  derivation gate satisfied with LOW parts KD#20 (R1 §B1-B8 PASS,
  log §3.2). — `Implemented`
- [x] Sim framework + goals (I3/I4) — DONE at reviewer level:
  `AnimalWorld` bridge over the frozen `collision::move_entity`,
  `species_scheduler` + WanderLand/IdleLook/Graze, `can_despawn` RNG
  contract intact (R2: I3 PASS, I4 CONDITIONAL PASS code-only;
  WanderLand rest-window KD#23). — `Implemented`
- [x] Species models (I5 pig/sheep, I6 cow/chicken) — DONE: wool growth,
  shear-once + regrow re-arm, wing flap falling-only, peck cycle, egg
  hook (R3 PASS, log §3.5). — `Implemented`
- [x] Sounds map (I8) — DONE as stub: `animal_sounds::sound_name` pure
  event-to-name map with per-row confidence, no playback (Wave 72),
  ambient never emitted by the bridge (KD#22; R4 PASS §B incl. the minor
  doc inaccuracy at `animal_sounds.rs:5-6`). — `Implemented` (stub)
- [ ] FIXBIND re-review — PENDING: renderer binding + `play.rs` wiring
  landed in the working tree during this D2 pass (KD#21 Fixed in working
  tree: trait default, NEAREST/no-mip entity texture, per-draw TEXTURE0
  rebind, `destroy()`; `set_entity_atlas` at load + `draw_mesh(Entity)`
  submission — final-grep `play.rs:1543`, `:1973`, BLOCKED-ON-I2 gone).
  R4 §A4 FAIL stands until re-review (blocker was the missing submission;
  mesh/pose logic PASS); R1 re-reviews B-binding + call sites and R4
  re-reviews the submission before any gate credit (log §5 item 1).
- [ ] I7 live capture — R4's own live run is DONE (log + screenshot,
  `wave-04-r4.md` §A5) but visuals FAIL by code (animals invisible);
  the exit-gate §15.3 capture is still owed by T2 after play wiring:
  release run with `CASCADE_SPAWN_ANIMALS=1` (+ tempt/log env) showing
  pig/sheep/cow/chicken (+baby pig) wandering with correct
  textures/models, graze and tempt-follow evidence, env-off control
  unchanged; Xvfb captures only if labelled (log §5 item 2).
- [ ] Batch-C animal integration tests (`tests/animals.rs`) — OWED to
  T2 (R2 §B13 condition; process item, TODO-only, no KD): land the §6
  integration file or formally transfer its scenarios to T2 evidence —
  pool-wander, swim-afloat, panic-distance, graze-through-`AnimalWorld`,
  per-species tempt matrix + wrong-item control, baby wander,
  species-scheduler determinism (log §3.8/§5 item 3).
- [x] R4 review — DONE (`docs/waves/wave-04-r4.md`, landed during this
  D2 pass): I7 **FAIL** (blocker §A4: `play.rs` submission missing;
  scheduler/env/accumulator/mesh logic PASS, own live run done with FAIL
  visuals), I8 **PASS** (§B, 1 minor doc inaccuracy). Re-review owed
  after the FIXBIND play wiring above. — `Implemented` (review landed;
  I7 FAIL open)
- [ ] T1/T2/PERF1/PERF2/Safety/Verifier — PENDING (no verdict files
  in-tree at D2 read): T1 full recount zero-lost vs the pre-Wave-4
  settled count (the ≥491 spec floor predates Wave-3-fix count raises;
  R4 scoped runs already show game 127 pass + clippy game/render clean —
  not the T1 workspace recount), T2 live/adversarial incl. the I7
  capture above, PERF settled FPS 0 vs 5 animals + mesh-build µs,
  Safety `check_public_tree.py --history` + no-assets/F2 audit,
  Verifier `gate.sh` default + `--release` stage table → go/no-go.
- [ ] Wave-4 exit gate — PENDING / NOT met: `scripts/gate.sh` exit 0 on
  the settled tree with zero-lost reconciliation, §6 scenarios green,
  §15.3 live capture in-tree, R1-R4 PASS (or fix + re-review), PERF
  recorded, D1/D2/Safety artifacts in-tree — none certified yet; this
  section certifies nothing (integrator/Verifier sign, log §1).

## Wave 5 (Animals II) — 2026-12-15

Evidence: `docs/waves/wave-05-spec.md` (S1), `docs/waves/wave-05-log.md`
(D1; IN PROGRESS at log time, §§3–5/G28–G36), `docs/waves/wave-05-r1.md`
(R1 PASS), `docs/waves/wave-05-r2.md` (R2 CONDITIONAL, C1–C4),
`docs/waves/wave-05-r3.md` (R3 PASS-WITH-EXCEPTIONS),
`docs/waves/wave-05-r4.md` (R4 PASS-WITH-EXCEPTIONS, minor only),
`docs/waves/wave-05-t1.md`/`wave-05-t2.md`, `docs/waves/wave-05-perf1.md`,
`docs/waves/wave-05-animals.md` (I8-doc), `KNOWN_DIFFERENCES.md`
#12 Wave-5 annotation + #24–#28 (D2). **Exit gate PENDING (NOT met —
do not claim green):** PERF2/Safety/Verifier verdicts are absent in-tree
at D2 write time (log G28); T1's as-executed count is 785 with the
post-drift expectation 803 still an **unverified gate figure** pending
the Verifier recount on the settled tree (G36); the restated bound is
**NOT-CERTIFIED (BLOCKED-BY-COMPETITOR)** per PERF1 (§3.11/G29). The
banner stays IN PROGRESS until the Verifier runs the full gate
(`gate.sh` default + `--release`) on the settled, committed tree.

- [x] Entity atlas pitch 128 (I1) — DONE: one 42-sprite allowlist
  (`pig_saddle` in, `mooshroom` out), pitch-128 production call site
  (I7), oversize Skip-never-Error and soft-skip unchanged, block path
  bit-identical (R1 PASS, log §3.1). — `Implemented`
- [x] Model core extensions (I2) — DONE: `PartPose` appended
  `body_pitch`/`tail_wag`, part ids 16–28, tentacle `(id−20)%4` slots,
  `layer>=2` no-growth overlay pin, ears/mane head-group (R1 PASS,
  log §3.2). — `Implemented`
- [x] Sim framework II + breeding (I3) — DONE: 14 kinds,
  `SpeciesParams`/`AnimalState`/`AiContext` appended fields, bridge
  probes/movers/damage/teleport/breeding sweep, `interact()` precedence,
  continuous baby growth (R2 PASS, log §3.3/§3.5). — `Implemented`
- [x] Goals II + killer-bunny fix (I4/FIXKB) — DONE in code: `HopMove`/
  `AvoidPlayer`/`FollowOwner`/`MateNear`/`SquidSwim`/`BatFlutter` plus
  scheduler tables, and the R2-C2 amendment (`ctx.killer_bunny` flag +
  `KillerBunnyAttack` at rabbit index 2; rabbit row 11→12; KD#25 Fixed,
  damage const RECALL-LOW 1.0). — `Implemented`
- [x] Species models (I5 rabbit/squid/bat, I6 horse/wolf/ocelot) —
  DONE: pixel-derived tables with LOW parts carried to the Wave-6
  arbiter (KD#24), horse saddle state-only (KD#26); R3
  PASS-WITH-EXCEPTIONS on doc arithmetic/test strength only (log §3.6).
  — `Implemented`
- [x] Sounds extension (I8-sounds) — DONE as a map: `sound_name`
  extended to 14 kinds × all events, 36 distinct mapped names all
  present in the runtime `sounds.json`, still no playback (KD#22;
  R4 PASS in sounds scope, log §3.7). — `Implemented` (map only)
- [x] Play integration (I7) — DONE: `CASCADE_SPAWN_ANIMALS2` showcase,
  `tick_with_input` sneak plumbing, 14-arm render dispatch at per-kind
  tex dims on the pitch-128 atlas, RMB pick/interact with consume rules
  (R4 PASS-WITH-EXCEPTIONS, minor only, log §3.8). — `Implemented`
- [x] Live verdicts recorded (T2 + R4 §A5) — PARTIAL-PASS, recorded
  honestly: rabbit (incl. airborne hop) and bat flight PASS live, herd
  probe counts PASS; horse/donkey PARTIAL (R4 credits I7 captures with
  horse/donkey tame PASS live), squid dry-LIMIT, wolf/ocelot/bat-hang
  NOT VERIFIED live, panic/graze unverified live (headless-proven;
  log §3.10/G33). — `Implemented` (evidence run; verdict PARTIAL)
- [x] Batch-C integration tests (T2) — DONE: `tests/animals_wave5.rs`
  landed, **18/18 PASS** through the real bridge + production
  schedulers; full sim 247; T1 as-executed workspace 785, post-drift
  expectation 803 (log §3.9/§3.10/G36). — `Tested` (T1/T2 level;
  settled-tree gate recount owed below)
- [x] Runbook parameterization + animals reference (I8-doc/DOCFIX) —
  DONE: runbook §8.2 G4 radius-parameterized (`r = min(clamp(
  render_distance,2,32),6)`, r=3/r=6 tables, pin-RD3 rule; KD#12
  Wave-5 annotation) and `docs/waves/wave-05-animals.md` reference in
  tree. — `Implemented` (docs)
- [ ] PERF2 verdict — PENDING: no `wave-05-perf2.md` in-tree at D2
  write time (entity cost / atlas build / sim tick µs / settled FPS;
  log §5 item 1/G28).
- [ ] Safety audit — PENDING: no `wave-05-safety.md` in-tree
  (`check_public_tree.py --history`, no-assets-in-diff, F2 audit;
  log §5 item 3/G28).
- [ ] Verifier + exit gate — PENDING (**do not claim green**): no
  `wave-05-verifier.md` in-tree; `scripts/gate.sh` default **and**
  `--release` on the settled, committed tree still owed, including
  the 803 recount and the integrator independent rebuild/tally
  (log §1/§4/G36).
- [ ] Bound/bare certification reruns — OWED: competitor-free window
  (PERF1 poll found pids 50795 and 202963 at all 25 polls), then the
  RD=3-pinned certifying release walk + classifier PASS, RD=3 idle
  control, debug walk, bare/legacy (G5) reruns, and a clean
  0-vs-8-animal pair. RD3 + RD6 settle oracles are exact on this tree
  (PERF1) — certification itself is NOT-CERTIFIED until then
  (log §3.11/§5 items 4–5/G29). The queue bullet above stays open.
- [ ] Wolf live tame — OWED: a live tame/sit/collar frame (T2 never
  located the wolf on seed 7, zero interact lines; headless seeded
  tame/sit/follow/teleport exact, log §3.10/G33). Ocelot live,
  horse-coat close-up, and live panic/graze frames ride along on the
  retry (log §5 items 9–10).
- [ ] Wave-6 items — mooshroom; natural spawning with the edge/height
  guard (KD#27 pig void-fall); screenshot-compare arbiter for the LOW
  model parts (KD#24, incl. carried KD#20 rows); pathfinding/terrain
  chase handling for the wolf ridge stall (KD#28). Horse riding stays
  deferred to Wave 39+ (log §6 Decision 3/§7).

## Wave 6 (Animals III) — 2026-12-15

Evidence: `docs/waves/wave-06-spec.md` (S1),
`docs/waves/wave-06-log.md` (D1; IN PROGRESS at log time,
§§3–5/G37–G45 — predates R4/T1), `docs/waves/wave-06-r1.md`
(R1 PASS), `docs/waves/wave-06-r2.md` (R2 PASS),
`docs/waves/wave-06-r3.md` (R3 PASS), `docs/waves/wave-06-r4.md`
(R4 **CONDITIONAL PASS**), `docs/waves/wave-06-t1.md` (T1 PASS,
849), `KNOWN_DIFFERENCES.md` #24/#27/#28 Wave-6 annotations +
#29–#32 (D2). **Exit gate PENDING (NOT met — do not claim green):**
no `wave-06-t2.md`, `wave-06-perf1.md`/`wave-06-perf2.md`,
`wave-06-safety.md`, `wave-06-verifier.md`, or
`wave-06-pose-report.md` in-tree at D2 check, and
`crates/mc189-sim/tests/animals_wave6.rs` absent; the banner
stays IN PROGRESS until the Verifier runs `gate.sh` default +
`--release` on the settled tree (log §1/§5).

- [x] Entity atlas 43 (I1) — DONE: `"entity/cow/mooshroom"` inserted
  sorted (index 7) → 43 sprites, 44 cells → 1024×1024 canvas
  unchanged, block path diff-empty (R1 PASS, log §3.1).
  — `Implemented`
- [x] Model core `head_scale` (I2) — DONE: `PART_MUSHROOM_1..3` =
  29–31 (not head-group), `TEX_MOOSHROOM`, `PartPose.head_scale`
  appended (Default 1.0, helpers emit 1.0, exact-1.0 skip ⇒
  bit-identical; NaN/≤0 guards) (R1 PASS, log §3.2; notes N1/N2).
  — `Implemented`
- [x] Sim III (I3) — DONE: `AnimalKind::Mooshroom` spawn 96,
  `MOOSHROOM_PARAMS` cow-identical except kind/spawn, `ids()`,
  bowl→`Stewed`/shears→`MooshroomSheared` (stays mooshroom,
  repeatable; bucket `NotApplicable`), wheat same-kind breeding,
  `WalkBounds` bridge + `health_frac` (R2 PASS, log §3.3).
  — `Implemented`
- [x] Goals III: edge guard + `PreyAttack` (I4) — DONE:
  `WanderLand`/`HopMove` treat `ahead_out_of_bounds` like
  `ahead_blocked` (KD#27 partial — loaded-area only); `PreyAttack`
  replaces `AttackOnCollide` at the same wolf/ocelot indices only
  (zero RNG draws; stall >200 ticks ⇒ 100t cooldown, delegation
  skipped — KD#28 Fixed headless); mooshroom = cow row (8 goals,
  no Graze); `tests/animals.rs` successor landed (R2 PASS,
  log §3.4). — `Implemented`
- [x] Mooshroom model (I5) — DONE: true cow clone at
  `TEX_MOOSHROOM`, caps = ∅ painted-only pixel-gated (KD#29);
  §8.2 LOW items all dispositioned skip-documented with recounts,
  no geometry change claimed (R3 PASS, log §3.5/§3.7).
  — `Implemented`
- [x] Spawn director (I6) — DONE: own-stream director (§9.2 draw
  order, §9.3 ring/caps/light validity incl. bat-no-ceiling-rule,
  §9.4 61-id table — KD#30 confidence notes: weights/groups
  RECALL-LOW-MED, bat-in-all-61 RECALL-LOW, membership HIGH);
  horse/wolf/ocelot arbiter genuinely doc-only (chestnut 4627,
  (80,0) plate, wolf-tail split, ocelot snout; R3 PASS,
  log §3.6/§3.7). — `Implemented`
- [x] Sounds mooshroom (I8) — DONE as a map: mooshroom shares the
  cow keys (`mob.cow.{say,hurt,step}` — no `mob.mooshroom.*` keys
  in the 246-key `sounds.json`), shear row FALLBACK/LOW; still no
  playback (KD#22; R4 §B1 PASS, sounds 9/9 in the R4 run).
  — `Implemented` (map only)
- [x] Play integration (I7) — DONE: `CASCADE_SPAWN_ANIMALS3`
  showcase, stew/shear gives logs, `CASCADE_NATURAL_SPAWN`
  director + `SpawnWorld` adapter (`seed ^ 0x53504157`), walk
  bounds every tick, `CASCADE_POSE_SHOT`/`pose_override`,
  clamped-log/id-prune/wolf-`health_frac` minors (R4 §A PASS;
  game tests 143 = 137 + 6 new, clippy clean — log §3.10 as
  grep-present, superseded by R4). Live remainder PARTIAL,
  recorded via KD#31 (wolf yaw90 detachment) / KD#32 (bat hang)
  — formal T2 live package below still pending. — `Implemented`
- [x] Pose/compare harness (I8) — DONE: `tools/pose_shot.py`
  (55-shot set, own-child-window only) + `tools/compare_animals.py`
  (±15% aspect / palette, never pixel-diff vs Mojang); self-tests
  pose 34/34 + compare 12/12 PASS re-run by R4 (R4 §B2/B3
  PASS-WITH-MINOR: F1 horse palette reads `horse_brown` vs
  runtime `horse_black`, F2 stale PENDING-I7 wording — both
  integrator-fixable minors under R4 CONDITIONAL PASS).
  — `Implemented` (harness; live captures pending)
- [x] Reviews R1–R4 — DONE: R1 PASS (I1+I2), R2 PASS (I3+I4),
  R3 PASS (I5+I6), R4 **CONDITIONAL PASS** (I7 PASS; I8
  PASS-WITH-MINOR F1/F2 above, F3 LIMIT specimen position-match).
  — `Implemented` (reviews landed; F1/F2 minors open)
- [x] T1 full matrix — DONE: `wave-06-t1.md` all stage groups
  PASS; workspace **849 passed, 0 failed** reconciled zero-lost
  vs the 803 Wave-5 floor (render 110 incl. 5 mooshroom, sim 275
  incl. spawn 12, game 143, others 321); fmt/clippy/build/goldens/
  smokes/python clean. — `Tested` (T1 level; Verifier re-run
  still pending below)
- [x] Docs (D2) — DONE in this pass: KD#24/#27/#28 Wave-6
  annotations + new KD#29–#32, this Wave-6 section; docs only,
  no code/cargo. — `Implemented` (docs)
- [ ] T2 pose/arbiter + natural demo — PENDING: no
  `wave-06-t2.md` and no `wave-06-pose-report.md` in-tree at D2
  check. Owed: adversarial set (bounds-None control, KD#28 ridge
  re-run, mooshroom baby/bowl/shear×3, missing-assets boot,
  garbage pose envs) + live 55-shot pose set → per-species
  verdict ×15 (KD#24/KD#20 LOW parts, KD#29 caps revisit) +
  natural-spawn demo (≥3 min, ≥1 in-ring spawn logged +
  screenshot) + showcase-III shot/stew-shear logs (log §5
  #3/#10/#11, G41/G42). — `Incomplete`
- [ ] Batch-C integration file — OWED:
  `crates/mc189-sim/tests/animals_wave6.rs` (§7.3) absent at D2
  check (successor edit in `tests/animals.rs` landed, R2 §B6);
  §7.3 behaviours are unit-pinned piecemeal (R2/R3) but the file
  and its count are owed — T1's 849 does not include it
  (log §5 #8, G39). — `Incomplete`
- [ ] PERF1/PERF2 — PENDING: no perf verdict files in-tree.
  Bound/bare certification attempted-or-labelled per D-d
  (competitor-free + load1<2 window, RD=3 pin per landed runbook
  G4, else INCONCLUSIVE-contended — absent attempts fail §14.4);
  spawn-tick µs + pose cost (PERF1), bare/debug + legacy G5 +
  0-vs-natural FPS pair (PERF2) (log §5 #4, G40). The top-queue
  certification-reruns bullet stays open. — `Incomplete`
- [ ] Safety audit — PENDING: no `wave-06-safety.md` in-tree
  (`check_public_tree.py --history`, no-assets-in-diff, F2/F5/F8
  audit; log §5 #6). — `Incomplete`
- [ ] Verifier + exit gate — PENDING (**do not claim green**):
  no `wave-06-verifier.md` in-tree; `scripts/gate.sh` default
  **and** `--release` on the settled, committed tree still owed
  (T1's 849 is a T1 figure, not the Verifier sign-off), with
  R1–R4 PASS-or-fixed (R4 conditional minors F1/F2 above),
  T2/PERF/Safety/D2 artifacts in-tree, and the integrator
  independent rebuild/tally (log §1/§5 #6). — `Incomplete`
- [ ] Wave-7+ follow-ups — wolf head/tail yaw90 visual model fix
  candidate (KD#31); remaining LOW-part verdicts ride the T2
  captures (KD#24); KD#27 spawn-edge cases stay open (KD#30
  spawn-table confidence rides the live demo). Horse riding
  stays deferred to Wave 39+ (log Decision 7). — `Incomplete`

## Wave 7 (Renderer core, fluids, eviction/void) — 2026-12-15

Evidence: `docs/waves/wave-07-spec.md` (S1), `docs/waves/wave-07-r1.md`
(R1: I1 PASS, I2 code PASS, §5.4 hand test FAIL-then-closed),
`docs/waves/wave-07-r2.md` (R2 PASS I3/I4), `docs/waves/wave-07-r3.md`
(R3 PASS I5/tools, PASS-WITH-NOTE I6/bridge tests),
`docs/waves/wave-07-r4.md` (R4 PASS-WITH-EXCEPTIONS I7/I8),
`docs/waves/wave-07-t1.md` (T1 PASS, 897), `KNOWN_DIFFERENCES.md`
#16/#17/#18/#19/#24/#27/#28 Wave-7 annotations + #33/#34 (D2).
**Exit gate PENDING (NOT met — do not claim green):** no
`wave-07-log.md` (D1), `wave-07-t2.md`, `wave-07-perf1.md`/
`wave-07-perf2.md`, `wave-07-safety.md`, or `wave-07-verifier.md`
in-tree at D2 check, and R4 live eviction/void unobserved in
surviving logs; the banner stays IN PROGRESS until the Verifier
runs `gate.sh` default + `--release` on the settled tree
(spec §14).

- [x] Atlas gutter (I1) — DONE: `BLOCK_GUTTER=4` edge-extruded pad
  (canvas pin 512→1024 on atlas-math side), entity atlas gutter 0
  frozen (D-d), gutter-0 bit-identity retained (R1 PASS §A1–A8;
  KD#16 Fixed block path, residuals procedural gutterless/deepest-mip).
  — `Implemented`
- [x] Renderer core (I2) — DONE: filter-by-texture (Block mipped /
  Entity NEAREST, no per-draw MIN_FILTER flip), pass split
  opaque `[Solid,CutoutMipped,Cutout]` + sorted translucent
  `[Translucent]` with no double-draw, `FAR=400`/`NEAR=0.1` coupled
  doc, grass overlay 0.002→0.005, fluid back quad deleted (R1 PASS
  §B1–B4; KD#17 Fixed chunk-level, KD#19 grass/fluid sub-items).
  — `Implemented`
- [x] Horse extent (I3) — DONE evidence-gated package: head-group/
  mane/ears +3px offsets/pivots, tail Rx 0.35→0.55 (sizes/tex/counts
  unchanged); front .556→.513 FIXED-by-tripwire (<0.5175), side
  1.50 OPEN-KD unreachable (needs depth 58.5 at h39 vs achieved
  43.517; R2 PASS §A; KD#24). R2-A2b minor comment-arithmetic slip
  stands for an opportunistic integrator fix. — `Implemented`
- [x] Fluids sim (I4) — DONE: pure `tick_fluids` snapshot sim
  (water %5 / lava %30, spread ≤7, falling meta 8, settle/decay,
  priority merge, deterministic; 17/17, R2 PASS §B; KD#33
  simplifications: tick30 mutual conversion, no cobblestone per
  spec deferral). — `Implemented`
- [x] Tools (I5) — DONE: `pose_shot` present-delay (default 1.6,
  slept after ready-match, negative/NaN exit 3, pid-match
  own-window-only untouched), `compare_animals` F1 `horse_black`
  chain + `scene_backgrounds` both-bg logic (thresholds frozen),
  F2 stale-string sweep in doc+tools (R3 PASS §A; self-tests
  pose 40/40 + compare 18/18). — `Implemented`
- [x] Bridge tests (I6) — DONE: `tests/animals_wave6.rs` 11 tests
  through the real `AnimalWorld` bridge (mooshroom
  settle/tempt/breed/bowl/shear/bucket, WalkBounds confined +
  None-control, ridge-stall 202/203/302 arithmetic, flat-control
  kill tick 21, determinism twins 42/777; R3 PASS-WITH-NOTE §B —
  rabbit hop counts absent from the wave6 file, present/passing
  in `animals_wave5.rs`; integrator ruling owed if the brief
  item is binding on this file). R2-1 `PreyAttack` docstring
  landed (R3 §B12). — `Implemented` (tests; rabbit ruling open)
- [x] Play integration (I7/I8) — DONE in code: eviction
  (Chebyshev >radius+2, edit-loss documented), fluid hook + cache
  + env-gated demo (writes → relight → mesh, one reprepare per
  affected chunk), player void guard + animal void sweep,
  two-pass translucent draw, atlas gutter call (R4
  PASS-WITH-EXCEPTIONS code/tests, game 157; KD#18 Partially
  Fixed, KD#27 Partially Fixed, KD#33). Live exceptions below.
  — `Implemented` (code; live items pending)
- [x] Hand guard test (§5.4) — DONE post-R1:
  `hand_forward_extent_guard` (idle/eat >0.40, swing-peak/curve
  min >0.0, values in assert messages; R1 §B5 FAIL closed, T1
  Discrepancy 2). Swing-peak near-clip ~0.06<NEAR=0.1 recorded
  as KD#34 Open-documented. — `Implemented` (test; KD#34 open)
- [x] T1 full matrix — DONE: `wave-07-t1.md` all stage groups PASS;
  workspace **897 passed, 0 failed** zero-lost vs the 849 Wave-6
  floor (render 115, sim 303, game 157, world 19); fmt/clippy/
  build/goldens/smokes/python clean. — `Tested` (T1 level;
  Verifier re-run still pending below)
- [x] Docs (D2) — DONE in this pass: KD#16/#17/#18/#19/#24/#27/#28
  Wave-7 annotations + new KD#33/#34, this Wave-7 section,
  top-queue fluid bullet ticked (certification/streak bullets
  refreshed, stay open); docs only, no code/cargo. —
  `Implemented` (docs)
- [ ] T2 live/arbiter + cert reruns — PENDING: no
  `wave-07-t2.md` in-tree at D2 check. Owed: stock 55-shot run +
  in-tree pose report ×15 (KD#24/KD#20 rows incl. horse table
  doubt), flow-demo shot judgement, water/grass close-ups,
  eviction settled-bounded live line + live void line (R4
  exception 1 — no `cascade-evict:`/`cascade-void:` line in
  surviving logs), showcase-III stew/shear + natural screenshot
  + carried frames (tempt/wolf-tame/ocelot/squid/bat-hang/
  panic/graze/ridge), KD#28 ridge live re-run. Certification
  reruns (top queue) stay open. — `Incomplete`
- [ ] PERF1/PERF2 — PENDING: no perf verdict files in-tree.
  Bound certification attempt-or-labelled (competitor-free +
  load<2 window, RD3 pin per runbook G4, else
  INCONCLUSIVE-contended), fluid µs/writes diagnostic,
  sort/evict timings, bare/debug + legacy G5 attempts, and
  long-session plateau (settled bounded + own-pid RSS ≥10 min)
  (spec §12). — `Incomplete`
- [ ] Safety audit — PENDING: no `wave-07-safety.md` in-tree
  (`check_public_tree.py --history`, no-assets-in-diff,
  trait/Cargo/MSRV audit; spec §12 Safety). — `Incomplete`
- [ ] Verifier + exit gate — PENDING (**do not claim green**):
  no `wave-07-verifier.md` and no `wave-07-log.md` in-tree at
  D2 check; `scripts/gate.sh` default **and** `--release` on
  the settled, committed tree still owed (T1's 897 is a T1
  figure, not the Verifier sign-off), with R1–R4 PASS-or-fixed
  (R2-A2b slip, R3 rabbit ruling, R4 minors 2–5), T2/PERF/
  Safety/D1/D2 artifacts in-tree, and the integrator
  independent rebuild/tally (spec §14). — `Incomplete`
- [ ] Wave-8+ follow-ups — KD residuals: #16 procedural
  gutterless/deepest-mip; #17 XZ/intra-chunk/entity order +
  `CULL_FACE` back-quad coupling; #18 edit-loss + live eviction
  capture; #24 horse side 1.50 + remaining LOW parts arbiter;
  #27 spawn-edge/loaded-edge + live void; #28 jump-assist/
  tracker interaction + live ridge; #33 fluid simplifications/
  placement-into-fluid/batching border; #34 hand near-clip
  retune (spec §15 Wave 8 sketch). — `Incomplete`

## Phase 1 — Inspect the actual 1.8.9 installation (complete inventory)

Primary reference confirmed by deja + filesystem: **“PineconeMC” = ElyPrismLauncher
Flatpak** (`io.github.elyprismlauncher.ElyPrismLauncher`). Secondary/native
duplicate also present. Treat Flatpak as primary; diff the two.

- [ ] Confirm primary vs secondary install with inventory evidence:
  - Primary (Pinecone/Flatpak): `~/.var/app/io.github.elyprismlauncher.ElyPrismLauncher/data/ElyPrismLauncher/instances/1.8.9/`
  - Secondary (native): `~/.local/share/ElyPrismLauncher/instances/1.8.9/`
  — `Implemented` (see INSTALLATION_INVENTORY.md: Flatpak has the saves, native has none)
- [x] Inventory both: game JAR (`libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar`),
  version metadata (`meta/net.minecraft/1.8.9.json`: id/assets/mainClass/libraries),
  asset indexes + objects counts, libraries tree, launcher config
  (never read/print `accounts.json` secrets). — `Implemented`
- [x] JAR/entry inventory (counts only, no asset copying): textures, block/item
  models, blockstates, lang, sounds, texts, data, fonts; note 1.8.9 legacy
  asset layout (pre-1.13: Block ID+metadata, per-blockstate JSON, `en_US.lang`).
  — `Implemented` (Agent 12/13: 5,597 entries; 340 blockstates, 1,080 block
  models, 515 item models, 1,058 textures, en_US.lang only; blocks 0–197,
  items 256–431 + discs 2256–2267 to verify)
- [ ] Installed mods/modloader inventory per instance: Forge version from
  `mmc-pack.json` (11.15.1.2318 both), `mods/` jar list, `coremods/`,
  `patches/` (Flatpak), config files. List names/sizes only. — `Researching`
- [ ] World saves inventory: names, `level.dat` presence, Anvil `region/*.mca`
  counts (read-only; never open in-game writable). Resource packs /
  shaderpacks / texturepacks / screenshots inventory. Recent logs (tail only,
  redact any tokens). — `Not started`
- [ ] Determine runtime asset path design: load from Flatpak instance assets
  index/objects + client JAR + instance `minecraft/` resources at runtime;
  document exact search order, incl. legacy `resources/` fallback if present. — `Not started`
- [ ] Toolchain/system inventory recorded: rustc/cargo 1.99.1, system Java
  27 (oracle-only), ElyPrism `jre-legacy` Java 8, disk/RAM/CPU above. — `Implemented` (observed)

## Phase 2 — Architecture & compatibility specification (before dependent code)

- [ ] `ARCHITECTURE.md`: crate map + interfaces fixed *before* parallel
  implementation. Planned crates:
  `mc189-java-math` (exact Java Random/noise/overflow primitives),
  `mc189-worldgen` (terrain/biomes/features/structures/loot),
  `mc189-world` (chunk/blockstate/biome storage, lighting),
  `mc189-anvil` (region/NBT read+write),
  `mc189-assets` (index/jar/resourcepack loading, texture atlas data),
  `mc189-registry` (block/item/entity/sound/recipe 1.8.9 registries),
  `mc189-protocol47` (packet codec + login/play client),
  `mc189-render` (OpenGL via `glow` vs `wgpu` — decide with evidence),
  `mc189-audio`, `mc189-gui`, `mc189-game` (binary), `mc189-mods` (loader+API).
  — `Not started`
- [ ] Rendering-stack decision record: original is LWJGL2/OpenGL fixed-style
  immediate mode; evaluate `glow` (direct GL, closest control) vs `wgpu`
  (portability) on HD 5500/930M + Arch; pick one, record why. — `Not started`
- [ ] `RESEARCH.md`: every subsystem researched from installation + docs +
  internet, with sources; unknown = listed, never guessed silently. — `Not started`
- [ ] Interface freeze per shared crate (types/signatures) owned by chief
  architect; agents implement only inside assigned crates/worktrees. — `Not started`

## Phase 3 — Exact Java primitives (foundation for worldgen/loot/physics)

- [x] `java.util.Random` exact reproduction (48-bit LCG; `next(bits)`,
  `nextInt(n)` incl. rejection path, `nextLong`, `nextFloat/Double`,
  `nextBoolean`, `nextBytes`, `nextGaussian` polar method + spare cache),
  with wrapping/overflow semantics identical to Java. Differential-test
  against a Java oracle (dev-only) over many seeds/call shapes.
  — `Verified against original` (oracle vectors; gaussian last-ulp caveat
  in KNOWN_DIFFERENCES.md)
- [ ] Seed scrambling / `Random` construction variants used by 1.8.9
  generation (`setSeed`, chunk-seed derivation) — pinned by tests. — `Not started`
- [ ] 1.8.9 noise reproduced exactly (ImprovedNoise/Perlin permutation
  seeded shuffle, octaves, `generateNoiseOctaves` variants, simplex if used):
  no Rust-native RNG/noise substitutes. Golden values from original chunks. — `Not started`
- [ ] Math helpers matching Java `Math`/`MathHelper` behavior where generation
  or physics depend on float rounding (sin table etc. as needed, evidenced). — `Not started`

## Phase 4 — Exact world generation & seed compatibility (CRITICAL)

Acceptance: **identical seed + identical settings ⇒ identical blocks, biome
data, structures, features, loot-relevant RNG consumption. Not “similar”.**

- [ ] Seed initialization & RNG stream discipline (who consumes randomness,
  in what order, per chunk/population step). — `Not started`
- [ ] Terrain density/shape pipeline (height, density function, surface
  replacement, biome weights/blending) at 1.8.9 fidelity. — `Not started`
- [ ] Biomes: all 1.8.9 biomes, temperature/rainfall, biome id in chunk data,
  biome decoration pass. No new/changed biomes. — `Not started`
- [ ] Caves, ravines, ores (distribution/counts/heights), trees, lakes,
  water/lava placement, cliffs/beaches/rivers as in 1.8.9. — `Not started`
- [ ] Structures: villages, temples (jungle/desert), witch huts, strongholds,
  mineshafts, dungeons/monster rooms, Nether fortress/monument-era features
  *only as present in 1.8.9*; structure bounding boxes + cross-chunk deps. — `Not started`
- [ ] Chunk population order + cross-chunk generation dependencies
  (features must not depend on load order). Deterministic regardless of
  chunk request order. — `Not started`
- [ ] Loot & randomness parity: dungeon/structure chest loot, mob/item drops,
  fishing loot, randomized outcomes — original tables/selection rules and
  **RNG consumption order**. — `Not started`
- [ ] **Mandatory differential worldgen harness** (Phase 11): same seed →
  generate in Rust, compare every block/state + biome byte-for-byte vs
  original-generated chunks; seeds incl. negative, 0, large, edge cases;
  record/fix every mismatch before marking complete. (Wave 1 candidate
  `golden_hash` tooling exists — see Wave 1 section above; differential
  fit vs original is Waves 16–25, not done.) — `Not started`

## Phase 5 — World format: Anvil/NBT persistence compatibility

- [x] NBT reader/writer (all 1.8.9 tag types, big-endian, named root).
  — `Tested` (unit: hand-built root, all-tag round-trip, bad-input handling
  in `mc189-nbt`; real-save differential pending the Anvil reader — KD-2/KD-3)
- [ ] Anvil region files: 32×32 chunk headers, sector allocation, gzip/zlib
  chunk compression, timestamps; read existing 1.8.9 worlds incl. user's saves. — `Not started`
- [ ] `level.dat` (DataVersion 1.8.9-era), playerdata, block entities,
  entities, inventories, world metadata preserved on load→save round-trip. — `Not started`
- [ ] Rust-generated world loadable by original Java 1.8.9 (where possible);
  documented limitations only. Reopen+resave must **not** silently regenerate
  or alter terrain. Round-trip byte/semantic diff tests. — `Not started`
- [ ] Chunk loading/unloading, save flushing, corruption-safe writes (atomic
  tmp+rename), locking vs original format expectations. — `Not started`

## Phase 6 — Registries: blocks, items, entities, recipes, sounds

- [ ] Block registry 1.8.9: numeric IDs 0–255 era + metadata (pre-flattening),
  properties/behaviors per block, harvested by/level, sounds, light emission. — `Not started`
- [ ] Item registry 1.8.9: numeric IDs incl. >255 damage-value items, metadata
  variants, stack sizes, durability. — `Not started`
- [ ] Blockstates/models mapping from installed assets (per-block JSON + meta
  variants); item models; texture atlas layout matching original stitching
  rules (evidenced, user's assets loaded at runtime). — `Not started`
- [ ] Recipes (crafting shaped/shapeless, furnace), enchantments, potions/
  brewing, loot tables — 1.8.9 sets exactly. — `Not started`
- [ ] Entity registry + entity data (1.8.9 entity IDs, metadata watchers). — `Not started`

## Phase 7 — Gameplay mechanics (exact 1.8.9, incl. edge cases)

- [ ] Player physics: movement/acceleration/friction, jumping, gravity,
  collision (AABB per-block shapes), swimming, flying (creative), sneaking,
  sprinting, ladders/vines, fall damage, view bobbing. Constants from
  differential tests vs original. — `Not started`
- [ ] Block interaction: breaking (hardness, tool speed multipliers, harvest
  level, crack stages), placement, selection/raytrace, drops. — `Not started`
- [ ] Survival systems: health, hunger/saturation/exhaustion, XP/levels,
  armor/damage reduction, weapons/combat (pre-1.9 timings: no attack cooldown),
  projectiles, potions/effects, enchantments, tool durability, item drops,
  furnace operation, enchanting table, brewing, anvil (1.8.9 behavior). — `Not started`
- [ ] Mobs/entities: spawn rules, mob AI goals/targeting, village/golem etc.
  as in 1.8.9, boss (Wither/Ender Dragon) behaviors preserved. — `Not started`
- [ ] Redstone: power levels, wire propagation, components (pistons, repeaters,
  comparators, droppers/dispensers, note blocks…) — 1.8.9 semantics/timing. — `Not started`
- [ ] Commands (as in 1.8.9, both server + client-integrated), game modes
  (survival/creative/adventure/spectator as present), difficulty settings. — `Not started`

## Phase 8 — Graphics/rendering (match original appearance, not a new style)

- [ ] Chunk meshing: face culling, texture atlas UVs, per-face shading/light
  from block+sky light, transparency (cutout/opaque/translucent handling),
  item/block-entity rendering. — `Not started`
- [ ] Sky, sun/moon/stars, clouds, fog, day/night cycle colors, weather
  (rain/snow/thunder visuals), particles, block-breaking overlay. — `Not started`
- [ ] Entities: model rendering + animations as in 1.8.9 (player/mob models,
  held items, armor), first-person arm/item rendering, third-person camera. — `Not started`
- [ ] Camera: perspective, FOV effects (sprint/bow), view bobbing, hand/item
  bobbing, damage tilt — original parameters. — `Not started`
- [ ] Lighting engine: sky-light + block-light propagation 0–15, smooth-lighting
  on/off behavior, darkness/weather dimming. — `Not started`
- [ ] Original video settings & options (graphics fast/fancy, render distance,
  cloud settings, particles, mipmap, VBO-era behavior equivalents) — same
  labels/effects, no modernized options. — `Not started`
- [ ] Screenshot differential harness: same world/camera/settings → compare. — `Not started`

## Phase 9 — GUI/interface (reproduce original, do not invent UI)

- [ ] Main menu, Singleplayer, Multiplayer, world create/select screens. — `Not started`
- [ ] Pause menu, Options, Video Settings, Controls, Language, Resource Packs,
  Music & Sounds settings screens — 1.8.9 layout/labels (en_US text from
  installed assets at runtime). — `Not started`
- [ ] HUD (hotbar, hearts/hunger/xp/armor), chat (input/history/formatting),
  debug screen (F3 content as in 1.8.9), death screen, loading/progress screens. — `Not started`
- [ ] Inventory GUI, creative inventory (tabs/categories as 1.8.9), container
  UIs (furnace/chest/anvil/enchanting/brewing/dispenser…), slot-click semantics. — `Not started`
- [ ] Font rendering from installed assets (bitmap font, §-codes, unicode
  pages as 1.8.9), text wrapping/centering rules. — `Not started`
- [ ] Input: keyboard/mouse mapping exactly as 1.8.9 defaults + rebindable
  controls screen. — `Not started`

## Phase 10 — Audio

- [ ] Sound system: `.ogg` decoding/loading from user assets, positional
  attenuation, categories/volumes from options, block/entity/UI/music/ambient
  events, records/jukebox behavior. — `Not started`
- [ ] Music: menu/game discs/Nether/creative behavior as 1.8.9. No substituted
  audio claimed as original. — `Not started`

## Phase 11 — Multiplayer: Protocol 47 (1.8.9) compatibility

- [x] `PROTOCOL.md`: framing, VarInt/VarLong, packet tables (handshake → login
  → play), compression threshold, encryption/auth flow documented from spec
  + observation (offline-mode servers fully; online/auth documented honestly).
  — `Tested` (offline scope: mock-server tests + live offline-server evidence
  in PROTOCOL.md § "Live offline-server evidence"; online auth deferred)
- [x] Packet encode/decode for the play-state packets in the PROTOCOL.md MUST
  tables this client implements: chunk data, block change, entity
  spawn/move/equipment/metadata, inventory, chat, commands, player
  movement/abilities, keepalive, etc. Golden/round-trip packet tests in
  `mc189-protocol47`. Deferrable families are skipped by frame length and
  their layouts are not asserted. — `Tested` (offline scope; CAP exceptions
  in the next item)
- [ ] Live-capture resolution of the remaining CAP packet items against a
  local offline 1.8.9 server (KeepAlive payload width, UpdateAttributes
  propertyCount, BlockPlacement cursor scale, SteerVehicle trailing byte,
  deferrable-family layouts). — `Incomplete`
- [x] Login + join a compatible original 1.8.9 server in offline mode:
  status ping and offline login to Play verified against a real vanilla
  1.8.9 offline server, plus mock login/compression/encryption-rejection/
  disconnect tests. No custom protocol renamed as compatibility.
  — `Tested` (online auth rejected, not fabricated)
- [ ] Sustained live play-state synchronization: chunk/entity/player/
  inventory synchronization, chat, server commands, interaction packets in
  a live session. — `Incomplete` (decoders/connection exist; live
  sustained-session verification pending)
- [ ] Integrated singleplayer server parity where 1.8.9 has it (same world
  gen/physics server-side rules reused by singleplayer). — `Not started`

## Phase 12 — Mod support (MANDATORY, two tracks)

### 12a Native Rust mods

Tracker note: the local asset patch-bundle system (`mc189-assets::patch`) is
implemented+tested (see "Cascade Launcher + local asset patching" below); it
is not native-Rust-mod support and satisfies none of the items below, which
remain unchecked.

- [ ] Design plugin ABI/sandbox: evaluate WebAssembly (e.g. wasmtime guest
  ABI) vs native dylib (`libloading`) — decide with portability/safety
  evidence; do not assume dylibs are portable. `MODDING.md` is the contract. — `Not started`
- [ ] Mod discovery/metadata/dependencies/versioning/compat checks, load &
  init lifecycle, event hooks, enable/disable (“unload where technically
  safe”), config files, logging, error isolation (one bad mod ≠ crash). — `Not started`
- [ ] Mod API surface: custom blocks/items/entities/recipes/commands/GUI/
  textures+resources/worldgen extensions. Documented `mods/` directory and
  install process; example mod + tests. — `Not started`

### 12b Existing Java/Forge mods (honest feasibility track)
- [ ] Inventory installed Forge mods (Phase 1) and classify what each needs
  (FML lifecycle, Minecraft classes, coremods/asm, native libs). — `Not started`
- [ ] Feasibility report: what running 1.8.9 Forge bytecode without a JVM
  requires (Rust JVM subset? interpreter/JIT scope, class libraries,
  LWJGL/native shims, Forge/FML compat layer), scope estimate, limits. — `Not started`
- [ ] Implement only what the evidence supports; **never claim native Rust
  mods automatically support Java mods**. Document unsupported cases. — `Not started`

## Cascade Launcher + local asset patching

- [x] Cascade Launcher GUI (`cascade-launcher`): Overview/Prepare/Patches/
  Verify/Settings screens, installation auto-detect + manual JAR/root
  finder, prepare with progress/cancel worker. — `Implemented` (distinct
  from the 1.8.9 game GUI in Phase 9, which remains unchecked)
- [x] Local asset patch bundles (`mc189-assets::patch`): `patch.json`
  manifest (version + per-file path/sha256/size), plan/apply over the
  prepared destination with SHA-256 verification and `.patch-backup/`
  backups; local directories only (no download transport claimed).
  — `Tested` (synthetic-fixture tests in
  `crates/mc189-assets/tests/fixture_install.rs` + `patch.rs` unit tests;
  this is asset patching, not Phase 12a native-mod support)
- [x] Asset prepare/verify (`mc189-assets::prepare` / `verify_prepared`):
  merge client-JAR entries + index objects into a local destination, write
  manifest, SHA-1-verify on request, re-verify a prepared tree.
  — `Tested` (same fixture tests + `prepare.rs` unit tests)

## Phase 13 — Agents, coordination, integration

- [ ] Launch staged agent batches (40 launched 2026-12-13: Batch1 8 + Batch2 32;
  reports received so far: 1,2,5/6,9,10,12/13,14/15,25,28-30,31,32,36,38,39;
  rest researching)
  not simultaneously on this 4 GB HDD). Batch 1 = read-only research/
  inspection per domain below; later batches = implementation per frozen
  interfaces. Workers: Muse Ember 1.1 MAX where available; stronger
  reasoning for architecture/research/integration/review. — `Not started`
- [ ] Agent domains (assign exactly; each gets scope, interfaces, acceptance
  criteria, “return evidence” output): 1 chief architect · 2 installation
  inspection · 3 asset analysis · 4 compatibility spec · 5 rendering arch ·
  6 OpenGL renderer · 7 chunk renderer · 8 lighting · 9 world storage ·
  10 world generation · 11 biomes · 12 blocks · 13 items · 14 player physics ·
  15 collision · 16 entities · 17 mob AI · 18 inventory/crafting · 19 redstone ·
  20 audio · 21 input · 22 GUI · 23 menus/settings · 24 resource packs ·
  25 protocol 47 · 26 networking · 27 multiplayer sync · 28 native mod loader ·
  29 modding API · 30 JVM/Forge feasibility · 31 world persistence ·
  32 testing · 33 vanilla-behavior comparison · 34 performance profiling ·
  35 memory optimization · 36 integration · 37 regression testing ·
  38 build automation/CI · 39 compatibility verification · 40–50 specialized
  implementation/review (redstone components, structures, combat, enchanting,
  brewing, village AI, bosses, Nether/End, fishing/loot, weather, particles…). — `Not started`
- [ ] Separate git worktrees/branches per agent domain; chief architect owns
  shared core interfaces; no agent edits shared interfaces unilaterally.
  Continuous integration + code review of every major subsystem; dedicated
  reviewer/challenger agents for architectural decisions. — `Not started`
- [ ] Shared tracker = this file + `COMPATIBILITY.md`; update status per task
  with evidence; agents' output is reviewed, never blindly trusted. — `Not started`

## Phase 14 — Differential verification vs. the original (continuous)

- [ ] Worldgen harness (Phase 4): multi-seed block+biome+structure diff.
  (Wave 1 candidate `golden_hash` tooling only; vanilla fit is
  Waves 16–25 — see Wave 1 section above.) — `Not started`
- [ ] Physics harness: same pos/velocity/input scripts → compare trajectories. — `Not started`
- [ ] Rendering harness: same camera/world/settings → screenshot diffs. — `Not started`
- [ ] Gameplay harness: scripted interactions → compare resulting state. — `Not started`
- [x] Protocol harness (offline scope): packet encode/decode mock tests +
  live offline-server status/login evidence (PROTOCOL.md § "Live
  offline-server evidence"); remaining CAP live captures tracked in
  Phase 11 above. — `Tested`
- [ ] Save-format harness: load original world → save in Rust → load in
  original → compare (and reverse). — `Not started`
- [ ] Performance/memory profiling on target hardware; regression thresholds
  in `TESTING.md`. Every mismatch → `KNOWN_DIFFERENCES.md` + tracked fix. — `Not started`

## Phase 15 — Final acceptance criteria (all must hold; evidence required)

- [ ] 1. Implemented in Rust. 2. Runs without Java/JVM. 3. Standalone native
  executable. 4. Matches 1.8.9 behavior. 5. Reproduces original UI/graphics.
  6. Singleplayer works. 7. World save/load works. 8. Multiplayer protocol 47
  works. 9. Original gameplay mechanics reproduced. 10. Native Rust mods
  supported. 11. Java/Forge-mod investigation documented honestly.
  12. Comprehensive compatibility tests pass. 13. No non-1.8.9 features added.
  14. Every remaining difference documented in `KNOWN_DIFFERENCES.md`. — `Not started`
- [ ] Final audit vs. this TODO: no `Not started`/`Incomplete` silently
  re-labelled; `Verified against original` only with harness evidence. — `Not started`

## Immediate next actions (in order)

1. Fix + rerun installation inventory (Phase 1) for Flatpak primary + native.
2. Git init + workspace skeleton + docs stubs (Phase 0).
3. Launch agent Batch 1 (read-only research, Phases 1–2 domains).
4. Freeze Phase 2/3 interfaces; implement `java.util.Random` + oracle tests.
5. Stand up worldgen differential harness skeleton *before* terrain code.
