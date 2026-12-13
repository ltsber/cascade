# Minecraft Java 1.8.9 → Rust Reimplementation — Master TODO

Canonical progress tracker for this project. **Never mark a feature “fully
compatible” without differential evidence against the original 1.8.9.**
Status vocabulary (only these): `Not started` · `Researching` ·
`Implementing` · `Implemented` · `Tested` · `Verified against original` ·
`Incomplete` · `Blocked`.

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
  `mc189-nbt`); remaining crates enter workspace as interfaces freeze.
  — `Implemented`
- [ ] Create and keep current: `ARCHITECTURE.md`, `COMPATIBILITY.md`,
  `RESEARCH.md`, `MODDING.md`, `PROTOCOL.md`, `WORLD_FORMAT.md`,
  `ROADMAP.md`, `TESTING.md`, `KNOWN_DIFFERENCES.md`, this `TODO.md`.
  — `Implementing`
- [ ] `COMPATIBILITY.md`: matrix of every system × status, evidence links.
  `KNOWN_DIFFERENCES.md`: every mismatch, severity, owner, test. — `Not started`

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
  record/fix every mismatch before marking complete. — `Not started`

## Phase 5 — World format: Anvil/NBT persistence compatibility

- [ ] NBT reader/writer (all 1.8.9 tag types, big-endian, named root). — `Not started`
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

- [ ] `PROTOCOL.md`: framing, VarInt/VarLong, packet tables (handshake → login
  → play), compression threshold, encryption/auth flow documented from spec
  + observation (offline-mode servers fully; online/auth documented honestly). — `Not started`
- [ ] Packet encode/decode for all play-state packets 1.8.9 needs this client:
  chunk data, block change, entity spawn/move/equipment/metadata, inventory,
  chat, commands, player movement/abilities, keepalive, etc. Golden packet
  tests vs captured/known bytes. — `Not started`
- [ ] Login + join a compatible original 1.8.9 server: chunk/entity/player/
  inventory synchronization, chat, server commands, interaction packets. No
  custom protocol renamed as compatibility. — `Not started`
- [ ] Integrated singleplayer server parity where 1.8.9 has it (same world
  gen/physics server-side rules reused by singleplayer). — `Not started`

## Phase 12 — Mod support (MANDATORY, two tracks)

### 12a Native Rust mods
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

- [ ] Worldgen harness (Phase 4): multi-seed block+biome+structure diff. — `Not started`
- [ ] Physics harness: same pos/velocity/input scripts → compare trajectories. — `Not started`
- [ ] Rendering harness: same camera/world/settings → screenshot diffs. — `Not started`
- [ ] Gameplay harness: scripted interactions → compare resulting state. — `Not started`
- [ ] Protocol harness: packet encode/decode + live-server behavior diffs. — `Not started`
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
