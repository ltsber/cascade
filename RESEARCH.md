# Research Log

Method: installation evidence (INSTALLATION_INVENTORY.md) + public
documentation via `gai` (machine policy: gai first) + cross-checked memory.
Behavioral specifications only — no Mojang source is copied anywhere.

## Batch 1 (launched 2026-12-13, read-only, 8 agents in parallel)

1. Agents 5/6 — rendering architecture + GUI screens + glow-vs-wgpu decision
2. Agents 12/13 — block/item registries (ID+meta), JAR asset inventory
3. Agents 14/15 — player physics/collision constants + test design
4. Agents 25–27 (25) — Protocol 47 behavioral spec
5. Agents 28–30 — native mod ABI (WASM vs dylib), Forge/JVM feasibility, installed-mod classification
6. Agent 2 — installation deep-diff (assets index 1.8.json, LWJGL patch, configs/logs)
7. Agent 10 — exact 1.8.9 worldgen behavioral spec (noise, terrain, decoration, structures, RNG order)
8. Agent 31 — Anvil/level.dat inspection of user's saves (golden seeds!)

Reports land here + in the owning docs (PROTOCOL.md, WORLD_FORMAT.md,
MODDING.md, ARCHITECTURE.md) as they return; unverified constants are
flagged, never silently trusted.

## Agent 31 — Anvil/level.dat (received)

Full read-only parse of all 3 Flatpak saves (1,895 chunks): golden seeds
recorded in WORLD_FORMAT.md/TESTING.md; standard palette-less 1.8.9 Anvil
(zlib chunks, `V=1`, no Add/DataVersion/PostProcessing); Forge FML/Forge
root compounds + numeric registries must be preserved opaquely; dual player
storage (level.dat Player == playerdata file); raw-NBT forcedchunks.dat
exception; level.dat_mcr template must be ignored. Round-trip risks and
unknowns (section packing order details, zlib byte-identity, session.lock
semantics) listed in the agent report — semantic diffing is the criterion.

## Agent 12/13 — registries (received)

- JAR verified: 340 blockstates (meta-expansion of 198 block IDs 0–197),
  1,080 block models + 515 item models (per-state geometry names, *not*
  registry entries), en_US.lang 2,553 lines (item.* 870 inflated by banner
  patterns; tile.* 342). 14 IDs have no blockstate JSON (air, fluids, chests,
  signs/banners, end_portal, piston_extension) — TESR/fluid rendering.
- ID structure: blocks 0–197 with 4-bit meta (`raw = id<<4|meta`); items
  256–431; discs 2256–2267 (medium confidence, verify); dual registration
  (block ID + item ID alias, e.g. door 64/324) — registry must keep raw
  numeric IDs, never assume id<256 ⇔ block.
- Property sources rated A (assets) / W (wiki+dataset behavioral tables) /
  T (differential test): hardness, harvest tier (wood/gold 0, stone 1,
  iron 2, diamond 3), light, opacity, render layer, bbox, tick flags,
  flammability, drops. Tier durabilities: wood 59, gold 32, stone 131,
  iron 250, diamond 1561. Pre-1.9 combat (no attack cooldown) tables noted;
  medium-confidence items flagged in agent report (food saturation details,
  enchanted golden apple, disc IDs, written_book stack anomaly).
- Crate proposal adopted in principle: opaque `BlockId(u8)`/`meta`/
  `BlockState(raw u16)` + const data tables + typed accessor enums
  (ToolClass/Tier/Material/RenderLayer…), sparse item table + discs table,
  CI assertions (198 blocks, disjoint ranges, meta ≤15, every blockstate
  filename accounted for). Registry generation needs per-table provenance.

## Agent 25 — Protocol 47 (received)

Behavioral spec complete: framing/compression/VarInt goldens, AES-CFB8
online flow (deferred) + fully-specified offline path, Slot/metadata/Pos/
chunk layouts, complete MUST-handle packet tables both directions,
movement semantics. Corrections to gai: KeepAlive = VarInt-i32,
chunk 0x21 AND 0x26 both exist, Pos pack x26|y12|z26, SpawnPlayer UUID
16-byte. CAP list (capture vs local offline server before trusting):
KeepAlive width, 0x21 bitmask-0 unload, bulk biome presence, nibble order,
placement cursor scale, SteerVehicle trailing byte, UpdateAttributes width.
Details frozen in PROTOCOL.md.

## Agents 5/6 — rendering/GUI (received)

1.8.9 = LWJGL2 immediate-mode-style GL, 4 sorted section layers
(solid/cutout-mipped/cutout/translucent), 16×16 lightmap texture (no chunk
rebuild for time/weather), JSON models variants-only (multipart is 1.9+),
single stitched atlas; GUI sheets separate. Pass order sky→solid→cutout→
entities→translucent→particles→clouds/weather (adjacency medium conf.)→
hand→HUD. Fast/Fancy changes layer assignment (leaves solid in Fast).
Decision: glow+glutin GL3.3 core, one shader (alpha-test/fog/lightmap).
Screenshot harness: frozen scenes at 854×480, per-category thresholds
(terrain ≥99.5% within ±2), lightmap/phase masking. Open measurements:
fog fractions, cloud/particle adjacency, first-person depth, entity
combined brightness, translucent resort threshold, PRIME context choice.

## Agent 2 — installation deep diff (received)

- Assets are a perfect partition: JAR holds textures/models/blockstates/
  shaders/lang-en_US (3,085 entries); 1.8.json index holds 734 objects
  (578 sounds, 74 lang, realms, icons) — zero overlap. Loader MUST merge
  both stores. Index: objects-only, no virtual/map_to_resources for 1.8.
  Object path objects/<hash[0..2]>/<hash>, SHA-1 verified.
- NAT missing meta/1.8.9.json: Prism component files fetched on demand;
  index.json in both installs hashes to FLAT files. Loader must not
  require NAT file; resolve relative to install root (FLAT JavaPath has
  bogus /home/zenitsu sandbox prefix — never trust literal).
- FLAT only: options.txt selects LT NITRO.zip (resourcePacks), patches/
  org.lwjgl.json (functionally redundant, ignore), crash-reports,
  CustomSkinLoader/MoreCosmetics data. Mods: 11 byte-identical common,
  FLAT-only CustomSkinLoader+MoreCosmetics, NAT-only CraftPresence+UniLib.
- Asset search order adopted: selected packs (options.txt resourcePacks,
  reverse/list-priority UNCERTAIN) -> mod jars (vanilla engine: skip) ->
  asset objects -> client JAR (last two disjoint for vanilla 1.8.9).

## Agents 28-30 — mods/JVM (received) -> MODDING.md decision

Data-driven mods first, Wasm (Wasmtime) primary code ABI second, native
dynlib only as trusted first-party escape hatch (never public ABI, Rust
ABI unstable). Registry freeze at world load; IDs tombstoned forever;
hot-unload only for passive no-content mods. Forge/Java mods: honest
estimate 3-7 person-years to boot vanilla-faithful Forge + one simple mod
(JVM + java.* + ASM/coremods + LWJGL shim + thousands of mirrored
Minecraft/Forge API signatures — mirror surface dominates). Installed
jars are client cheats/cosmetics/coremods/perf — none add content, poor
API test corpus. Promise capability, never jar compatibility.

## Agent 36 — integration slices (received) -> ROADMAP.md

M0 foundation (world chunk model + string-ID registry + noise + harness)
inside M1 entry -> M1 headless exact gen -> M2a Anvil read (write at M5)
-> M3 glow static chunk -> M4a headless physics -> M4b first-person
break/place -> M5a world backend -> M5b menus -> M6 survival -> M7
protocol (codec spike pulled to ~M3) -> M8 mods data-driven subset only.
String-ID registry layer must start at M1 (Forge saves use string IDs,
e.g. testdummy:Dummy=4096).

## Agents 14/15 — physics (received)

Constants HIGH: gravity 0.08, vy drag 0.98, jump 0.42 (+0.1/boost lvl),
terminal -3.92/tick asymptote, jump height 1.252 (gravity POST-move —
tick1 dy must be 0.42), walk 0.2159/tick, sprint x1.3, sneak input x0.3,
AABB 0.6x1.8 eye 1.62 (sneak 1.27), step 0.6, reach surv 4.5/creative 5.0.
Axis order Y->X->Z, client-authoritative movement (server setback only),
no teleport-confirm/is 1.9+. Ground accel decomposition disputed
(0.098 effective reproduces steady speed; 0.1*(0.6/S)^3 code-form gives
0.2203 — resolve by first-tick traces). UNKNOWN: creative fly vertical,
water/ladder exact caps, stair corner boxes, fall rounding ceil/floor.
Hunger: exhaustion drains 4.0 -> saturation/food, sprint locked <=6 food.
Differential scenarios 1-16 designed (copied worlds, dev mod traces).

## Agent 32 — testing harness (received) -> TESTING.md

Hashes committed, data local; semantic vs storage chunk hashes; seeds.txt
registry (user + synthetic edge incl i64min/max, 2^53+1); one golden file
per seed+dim; tiers L0-L5 (real-assets ignored/env-gated, never CI);
mc189-testutil with hand-rolled SHA256 (NIST vectors) streaming 8KiB;
packet goldens (<=512B hex, larger hash+structural), CAPTURE frames not
exact zlib bytes; screenshot tool isolated crate, tolerant mode max<=2.
User saves are Anvil-parse goldens only, NOT worldgen oracles (modified).

## Agent 39 — audit method (received) -> COMPATIBILITY/TESTING/KD rules

Status evidence packets per level; Verified requires differential EV
packet (commit, harness cmd, oracle JAR hash, inputs, tolerance
pre-registered, auditor != author). [x] only at Tested+. KD severities
S0 blocker/S1 major/S2 minor/S3 trivial-conditional (gaussian = S3 with
auto-escalation when a consumer is affected) + mandatory entry template
(repro, impact dimensions, tolerance class, lifecycle). Constants registry
+ 90-day/2-release Verified expiry; golden changes only via fresh oracle.

## Agent 1 — chief architect review (received) -> ARCHITECTURE.md DAG

Freeze boundaries/signatures/invariants now; freeze NO constants/tables/
pipelines yet. New DAG levels: leaf mc189-core (NEW: BlockPos/ChunkPos/
BlockState/ItemId/BiomeId/DimId) + java-math + nbt; registry+assets(raw)
on core; world on core+registry; anvil->world, worldgen->core/math/
registry/world, protocol47 wire-pure ->core+nbt only, sim (NEW: player/
entities/inventory/physics/redstone) ->world/registry/math; render->
core/registry/world/assets(raw); gui->assets/registry/render-trait;
mods deferred behind future mc189-mod-api leaf; game top, nothing
depends on it. Splits adopted: assets=raw bytes only (atlas in render);
world owns light arrays + pure propagate fn in glue (no world<->worldgen
cycle, worldgen never computes final lighting); registry pure const
tables no I/O (blockstate path mapping is assets/render glue); protocol
wire-pure (WireSlot/raw chunk sections, conversion in game glue);
java-math frozen to Random+wrapping(+sin table only on evidence) —
**ImprovedNoise moved to mc189-worldgen** per D13; threading v1
single-owner &mut ChunkStore + &Chunk snapshots, sync protocol polling
(no tokio), errors per-crate enums no anyhow in libs. D1 glow ADR
ratified in ARCHITECTURE (see below). P0 decisions before dependent
impl: D1,D2(core),D3(sim),D6(threading),D7(wire-pure),D10(populate guard
in server glue initially). Frozen v1 signatures: AssetResolver(read/
list_prefix/source_of, pack order injected not frozen), WorldAccess/
WorldAccessMut/ChunkStore semantics (unloaded != air distinguished),
WorldGen {generate_base, populate} determinism obligations, Registry
lookup shape (unknown/Forge IDs preserved raw, lookup None), FrameCodec/
Connection sync transport, Renderer trait (no glow types in signatures,
meshing headless-testable with neighbours explicit).

## Agent 9 — world storage/queue (received, partially adopted)

Adopted invariants: 3 phases (Base generate-or-load -> Populate needs
3x3 BASE neighbours only -> Light), populate-exactly-once via persisted
TerrainPopulated, singleflight, tickets (Player/Spawn16x16/Forced/
Transient), ticking = spawn|forced|watched&LitReady, save-before-evict,
single-writer tick thread + immutable snapshots for render, per-player
packet order chunk->changes->unload, bounded queues/memory caps, spawn
chunks 256 pinned. REJECTED/DEFERRED vs chief D6: async worker pool +
SplitMix decoration RNG (must be Java population Random stream per
Agent 10 — SplitMix would break exact parity), distance-priority async
dispatch is v-later optimization; v1 = single-threaded &mut store,
blocking provide semantics, snapshots as interfaces. New-extent Anvil
writes (write temp sectors, flip header) adopted as hardening deviation
to evaluate at M5 (format identical).

## Agent 38 — CI/build automation (received) -> decisions recorded

D38-1 BLOCKING before first external dep: pick exact pinned stable
toolchain (verify on runners; local 1.99.1 future-dated vs MSRV 1.74),
rust-toolchain.toml minimal+fmt/clippy; MSRV 1.74 job advisory until
green; first dep (glow/winit/clap) likely forces deliberate MSRV raise
+ lockfile v3/v4 decision — decide BEFORE dep PR. D38-2: committed
jobs=2 stays; CI overrides CARGO_BUILD_JOBS=4 via env only. CI jobs:
fmt/clippy(-D warnings)/test(--locked)/advisory msrv/asset-guard
(git ls-files grep jar/mca/level.dat/assets = fail). Cache rust-cache
save-if main only. Release (tag): reproducible flags SOURCE_DATE_EPOCH,
remap-path-prefix, debuginfo=0 build-id=none, deterministic tar, guard
tar listing for assets, SHA256SUMS. Binary ships bare: runtime contract
`--game-dir` > MC189_GAME_DIR env > documented defaults (Flatpak
primary, native secondary), never downloads/copies assets. No remote
repo exists yet — implement when created (scripts/ci-local.sh parity).

## Agent 4 — compatibility census (received) -> COMPATIBILITY.md 57 rows

en_US.lang census (2,553 keys): item 870 (banner-inflated), commands 363,
tile 342, options 138, potion 85, createWorld 74, achievement 72, stat 68,
entity 66, selectWorld 49, stream 48, death 43, key 41, enchantment 35,
container 23, menu 19, demo 19. Every namespace mapped to a COMPATIBILITY
row (57 systems): screens incl. Twitch streaming (19: 1.8.9 last version
with Twitch — must not silently drop/modernise; service behaviour Low),
snooper, demo mode, command groups (scoreboard 78 keys largest, worldborder,
fill/clone/setblock, execute/trigger/stats...), achievements(34 classic,
NO advancements), stats list, death causes (23), gamerule roster (Med —
names not in lang), Realms stub only. Details in COMPATIBILITY.md.

## Agent 33 — oracle extraction (received) -> TESTING.md tiers

CRITICAL: primary instance is a **FORGE oracle, never vanilla** (OptiFine/
BetterFps/EntityCulling invalidate render; ToggleSprint/SafeWalk/
HitDelayFix/Aimbot invalidate physics timing; LT NITRO pack active).
Vanilla claims require clean clone (Tier1: new instance, 1.8.9 component
only, no Forge/mods/packs) operated by human on COPIES; Tier2 headless
server is best automation but NO 1.8.9 server JAR exists locally (needs
one-time user-consent download to /tmp only, never redistributed).
Protocol: Tier0 offline parse today; Tier2 loopback capture resolves CAPs;
never capture online sessions/PikaNetwork. Safety: hash originals
before/after every run, cp -a to /tmp/opencode/oracle-work/<run-id>, edits
only to copy spawn/metadata to preset deterministic state, printed human
script (no xdotool required), manifests per run, worlds/PNGs/pcaps stay
local (repo gets parsed JSON/synthetic goldens only).

## Agent 35 — memory budgets (received)

Exact: section = 10,240 B (Blocks4096+Data2048+BlockLight2048+SkyLight2048);
dense chunk 161.25 KiB, typical 5-section plains chunk 51.25 KiB; storage
is CHEAP (1369 chunks Chebyshev-18 hysteresis worst 215.6 MiB). Mesh is the
unbounded term: non-indexed 128 B/quad proposed (vs indexed 152 B/quad in
Agents 5/6 32B-vertex plan — renderer must decide; faces share few verts).
Atlas default 1024 (5.33 MiB w/ mips), 4096 opt-in only (85 MiB, shares RAM
on HD5500). Caps: RSS soft 2 GiB (protect HDD page cache — page-cache
starvation precedes swap, swap on HDD catastrophic), mesh 640 MiB,
storage 320 MiB, decoded assets 64 MiB (never cache decoded audio; stream
OGG). Two-tier eviction: mesh circular-RD first, storage Chebyshev>18 last
after save ack; never evict player/spawn/forced. CPU mesh mirrors forbidden
(perfect double cost); atlas CPU copy freed after upload.

## Agent 3 — asset resolver modes (received)

Two caller modes (never sniff the string): Mode A direct file verbatim
(textures/gui/widgets.png, font/glyph_sizes.bin, blockstates/*.json);
Mode B atlas sprite id -> "textures/"+id+".png" BLINDLY (already-prefixed
ids double-prefix and miss in vanilla — replicate, don't smart-strip).
Pack chain: selected user packs -> server pack -> default JAR last;
every pack probed at assets/<domain>/<path>. NO blocks<->items fallback
in vanilla 1.8.9, no terrain.png legacy remap (pack_format=1 gate drops
incompatible packs). Model texture vars (#all) merged child-over-parent,
unresolvable/cycle -> "missingno". **missingno is procedural** (code
checkerboard sprite, no PNG exists anywhere) — synthesize in Rust;
missing model -> builtin/missing cube all faces missingno. Font:
glyph_sizes.bin = 65536 bytes, 1/UTF-16 code unit (no surrogate combining
in 1.8.9); pages textures/font/unicode_page_%02x.png lazy, 34 pages absent
(08, d8-f8) -> blank glyph advancing by glyph width, cached failure.
Sounds: index key minecraft/sounds.json (1 key) maps events to
minecraft/sounds/<name>.ogg objects (578). JAR textures: blocks382,
items229, font224 (222 unicode pages + ascii/sga), entity142, gui43,
colormap{grass,foliage}, environment{sun,moon,clouds,end_sky,rain,snow}.

## Agent 19 — redstone behavioral spec (received)

Core HIGH: strength 0-15; weak power activates but never relays, strong
power (repeater/comparator pointing in, torch/lever/button configs)
relays; dust decay -1/step, first cell free (15 cells from 15-source),
vertical up-1/down-corner rules, immediate 0-gt recursive flood (direction
order down/up/N/S/W/E, locational stuck-dust quirks possible).
Repeater: delay 2/4/6/8 gt, output hard 15, side-lock freezes.
Comparator: 1 gt delay, compare/subtract modes, container formula
floor(1+14*sum(count/maxStack)/Nslots) over ALL slots. Torch 1 gt,
burnout >8 toggles/60gt (no self-relight). Pistons: 12-block limit,
immovable incl. tile entities, sticky pulls exactly 1 (no slime neighbor
follow pre-1.12), quasi-connectivity (own+above cell, update-gated stuck
states — D14 matrix is differential-heaviest area). Dispenser random
non-empty slot; note block pitch 0-24, 5 instruments by block below.
Version guards: no observers, no manual dust dots, no pushable TEs.
Unknowns D1-D25 (button/plate exact gt, daylight curve/night plateau,
scheduled-tick tie-break/priorities, piston event timing, QC matrix,
per-item dispenser table) — listed in agent report, TESTING backlog.

## Established locally without agents

- `java.util.Random` exact stream verified vs Java oracle (`mc189-java-math`).
  Caveat: `nextGaussian` uses Math.log/sqrt — pattern exact, last-ulp may
  differ by JVM/libm; tracked in KNOWN_DIFFERENCES.md.
- NBT format implemented from public wire spec (`mc189-nbt`), unit-tested.
