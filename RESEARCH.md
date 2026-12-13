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

## Agents 21+23 — input & options (received)

Input defaults are VANILLA, not the user's file (user sprint=19/R is a
remap + ToggleSprint mod; vanilla sprint=29/LCtrl — never clone user
options.txt as defaults). 33 bindings: WASD 17/30/31/32, jump57, sneak42,
attack/use/pick = mouse -100/-99/-98, hotbar 2-10, chat20, playerlist15,
command53, screenshot60/F2, perspective63/F5, fullscreen87/F11, stream
F6/F7. Hardcoded: Esc1, F1 59 hideGUI, F3 61 debug. F3 verified by
bytecode inspection (behavioral): F3+F INCREASES render distance
(Shift decreases), crash = hold Ctrl+F3 6000ms (no F3+C in 1.8.9),
F3+A reload/B hitboxes/D clear-chat/H tooltips/P pause/S,T refresh.
LWJGL codes are positional scancodes -> map to winit PhysicalKey by NAME
never numerically; extended keys (0x80+scancode) need explicit variants;
text via IME commit channel (mirrors getEventKey/getEventCharacter split);
unPressAllKeys on GUI open/focus loss; wheel = sign-per-event only.
Options.txt vanilla = 108 lines (59 scalar + 33 keys + 9 soundCategory +
7 modelPart); user file 113 = +5 mod keys. Save ORDER fixed as in agent
table; FOV stored normalized (internal = file*40+70); renderDistance
default 12 (32 iff 64-bit && maxMem>=1e9); NO clamping on load, per-line
skip on parse error, duplicates last-wins, unknown keys ignored.
Save triggers only on nav/Done/rebind/sound-drag (slider drags alone,
Controls Done/Reset, and F11 do NOT save — quirks to replicate or at
least document). No resolution picker in vanilla GUI; window drag-resize
never persisted (startup = CLI 854x480 or overrideWidth/Height both>0).

## Agents 24+26 — resource packs & networking transport (received)

Packs: pack_format=1, default-first then selected (top of Selected wins),
server pack above selected; incompatible = soft warning recorded in
incompatibleResourcePacks, still loadable. F3+T reload = restack + atlas
rebuild + lang/sound reload + chunk remesh + font rebuild. LT NITRO.zip
(801 entries) is MCPatcher/OptiFine-oriented: vanilla ignores
assets/minecraft/mcpatcher/ (76 entries) entirely. Zip-slip hardening:
reject .., absolute, backslash, symlinks, duplicates, encrypted; caps.
Transport DECISION (Agent 26, supersedes simple per-frame poll):
blocking std::net reader+writer THREADS with bounded mpsc channels
(game loop polls channel — no tokio, no mio dep). Compression per-packet
fresh zlib (flate2 default pure-Rust backend, level6), never stream.
Caps: frame <=2MiB-1, decompressed <=8MiB pre-validated. Encryption
designed-in but dep-gated to online phase later: aes 0.8.4 + cfb-mode
0.8.2 as a PAIR (cfb8 0.9-rc pairs cipher 0.5/MSRV churn — avoid),
rsa 0.9 deferred behind online-auth feature. TCP_NODELAY on, connect
10s, read 30s login/60-90s play (CAP vs real server cadence).

## Agent 34 — performance budgets (received)

Nothing measured yet; gates to validate: gen p50 8-12ms/chunk i3-5005U
(p95 <16.7ms), meshing <=1ms plains, tick p50 <=25ms (MSPT ceiling 50).
Frame gates @768p HD5500: RD8 p50<=16.7ms (default), RD12 <=25ms opt-in,
RD16 <=33ms floor — RD16 hard cap. Noise = priority #1 (40-60% of gen);
NO output-altering optimizations (no greedy meshing/f32/FMA/RNG changes).
Bench harness: mc189-bench modes gen/mesh/io/tick/frame, fixed scenes,
p50/p95/p99 (never mean alone), EVERY run hash-gated (mismatch = invalid
run). Tools: in-process timers first, samply/perf later (not installed).

## Agent 18 — inventory/crafting/containers (received)

Player window 45 slots (result0, grid1-4, armor5-8 head..feet, main9-35,
hotbar36-44), NO offhand. Container type strings + own-slot tables in
agent report (chest27/54, furnace3, dispenser/dropper9, brewing4 NO fuel
slot, enchanting2, beacon1, anvil3, hopper5, villager3, horse EntityHorse
string CAP). Click modes 0 pickup,1 shift,2 number-swap,3 clone(creative),
4 throw,5 drag,6 double-click [CAP mode byte]. Crafting: first-match,
horizontal mirror only, damage wildcard 32767 (Forge OreDictionary layer;
pure vanilla recipes are per-meta exact — mixed planks fail vanilla).
Furnace 200t/item, fuel table (lava20000...stick100), XP only on manual
take. Enchanting: per-slot Random(xpSeed) TWO draws recomputed each time,
shelves cap 15 (air gap required), modified level + lapis slot+1.
Anvil penalty seq 0,1,3,7,15,31 (2^c-1), Too Expensive >=40.
Brewing 400t, ingredient consumed on completion.

## Agent 11 — biomes corrected table (received, supersedes Agent 10 table)

61 biomes: IDs 0-39 base + mutants 129-134,140,149,151,155-158,160-167
(parent+128); unused ranges noted; unregistered byte falls back Ocean(0).
Agent 10's ID list for 23-49 was WRONG — corrected: 23 JungleEdge,24 Deep
Ocean,25 Stone Beach,26 Cold Beach,27 Birch Forest,28 Birch Birch Hills,
29 Roofed Forest,30 Cold Taiga,31 Cold Taiga Hills,32 Mega Taiga,
33 Mega Taiga Hills,34 Extreme Hills+,35 Savanna,36 Savanna Plateau,
37 Mesa,38 Mesa Plateau F,39 Mesa Plateau; 129 Sunflower,130 Desert M,
131 Gravelly Mts,132 Flower Forest,133 Taiga M,134 Swamp M,140 Ice Spikes.
Villages ONLY exact Plains(1)/Desert(2)/Savanna(35) in 1.8.9 (not hills/
plateau/taiga/snow). Snow-y phys: 10,11,12,13,26,30,31,140,158. Spawn caps
Monster70/Creature10/Ambient15/Water5; desert/snow/ocean creature lists
CLEARED; mushroom island keeps bat ambient. Jungle T=0.95 (gai 1.2 wrong).
Colour overrides: swamp grass noise-based + water #e0ffae (only non-white
water), mesa constants, roofed-forest darkened grass. ID161 temp md-vs-
source discrepancy (0.3 src vs 0.25 md) unresolved. (Agent derived facts
incl. decompiled-source consultation — Cascade implementation stays
behavioral/independent; only these factual tables are carried forward.)

## Agent 8 — lighting (received, modern contamination filtered)

Usable 1.8.9 core: section SkyLight/BlockLight 2048B nibbles, max15 decay1,
6-neighbour BFS, sun column 15 through non-filter transparents, emission
table (glowstone/lava15, torch14, redstone torch7, enchant table7,
brewing1...), ambient OW0/Nether0.1/End0.25, face factors top1/Z0.8/X0.6/
bottom0.5, entity brightness L/(60-3L) formula. LOW/CAP: filter-block sky
decrement (leaves/water/ice: 1 vs 2 vs 3 — gai self-contradicted, settle by
stored-array scans on copies), lightmap curve/flicker/gamma fits, AO step
factors. IGNORE modern rows (tinted glass, copper, shroomlights, 1.18+
heights/face-join occlusion — not 1.8.9). STORAGE vs WIRE nibble order
flag: Anvil section spec even-idx LOW nibble here vs Protocol Agent25
even-index HIGH nibble [CAP] for chunk-data wire — verify per-context
before coding either; do not unify blindly.

## Agent 42 — combat/survival (received)

Pipeline order HIP: immunity gate (20t, >lastDamage bypass) -> sword block
x0.5 -> armor x(1-min(pts,25)/25; vanilla max 20pts=80%) -> Resistance
x(1-0.2*lvl) -> EPF -> absorption. EPF roll uniform int [floor(total/2),
total] capped 20; per-level Prot1/Fire2/Blast2/Proj2/Feather3. Fall =
fallDistance-3-jumpBoostLvl (source fall: EPF+Resistance apply, armor not).
Rates landed: inFire 1HP/10t, lava 4HP/10t (+burn 300t), onFire 1HP/20t,
starve 1HP/80t floors Easy10/Normal1/Hard0 HP. Hunger: exhaustion>=4 drains
saturation else food; sprint needs food>6 both start+continue; exhaustion
jump.05/sprintjump.2/sprint.1/m/swim.01/m/break.005/attack.1(M, alt .3)/dmg.1.
XP cost L<16:2L+7, <31:5L-38, else 9L-158; orb denominations greedy;
death drop min(100,7*lvl). Knockback 2-stage (generic .4 + player extras
by attacker YAW .5 sprint / .5*lvl KB enchant, motionY cap .4 stage1).

## Agent 43 — enchantments/potions/brewing/anvil (received)

Enchant legacy IDs are NON-contiguous: 0 Prot,1 FireP,2 Feather,3 Blast,
4 Proj,7 Thorns,5 Resp,8 DepthStrider(1.8),6 Aqua,16 Sharp,17 Smite,
18 Bane,19 KB,20 FireAsp,21 Loot,32 Eff,33 Silk,34 Unbreak,35 Fortune,
48 Power,49 Punch,50 Flame,51 Infinity,61 LuckSea,62 Lure (25 total).
NO treasure enchants in 1.8.9 (1.9+). Effects ONLY 1-23 (24+ are 1.9+).
Brewing 400t, NO blaze fuel (1.9+), Thick=Water+Glowstone, splash keeps
FULL duration in Java. Potion DV bitfield (CORRECTS Agent18 swap):
bits0-3 effect offset, bit5(32)=LevelII, bit6(64)=Extended, 8192 drinkable,
16384 splash; e.g. Regen 8193/8257ext/8225II. Anvil: penalty 2^c-1,
new=max*2+1, unit repair floor(maxDmg/4) 25%, combine +12% bonus,
Too Expensive >=40 (creative bypass), rename-only cap39 (M).

## Agent 44 — loot/fishing/drops (received)

Chest rolls order load-bearing: [pre-rolled enchanted book at table-build]
-> count roll (e.g. 2+nextInt(5)) -> per roll item,nextInt(total) ->
size (nextInt ALWAYS consumed even min=max) -> slot nextInt(27) OVERWRITE.
Tables (weights): dungeon 8 fixed rolls total108; desert/jungle temples
identical 2-6 rolls total73 (gunpowder etc are 1.9 — absent); blacksmith
3+nextInt(6) total94 no book; bonus chest 10 fixed total64 meta0 only;
mineshaft 80, stronghold corridor99/library44(book wt2!)/crossing62,
nether bridge73. Fishing NOT weighted categories: single nextFloat vs
junkP=.10-.025*LotS-.01*Lure, treasureP=.05+.010*LotS-.01*Lure, then item
->damage(2 rolls, junk.9/treasure.25)->enchant->XP nextInt(6)+1.
Mob drops rare 2.5%+1%/Loot only if recentlyHit; equipment .085+.01L.
Block: grass BLOCK drops dirt (never seeds); tall grass each attempt
nextInt(2F+1) rolls of 1/8; 2-tall lower-grass 1 attempt Fortune ignored;
leaves sapling/apple denominators shrink with Fortune (floor10/40).

## Agent 16 — entity registry (received)

THREE namespaces never merge: registry/internalId, SpawnMob(0x0F) type u8
(=internalId for mobs), SpawnObject(0x0E) type i8 (DIFFERENT: Item obj2/
int1, Boat obj1/int41, PrimedTnt obj50/int20, EnderCrystal obj51/int200,
FallingSand obj70/int21 — file's duplicate obj74 suspect, minecart
10/11/12 file duplicates untrusted). Mobs 48-68,90-101,120 with 1.8 sizes
file-direct (Skeleton .6x1.95, Enderman .6x2.9, Guardian .85...). Player/
XPOrb/Painting/Lightning bypass type byte via own packets. Save `id` =
registry NAME (Horse not EntityHorse, Ocelot not Ozelot). Metadata indices
absolute per class: base0-4, living5-9 (6 health float), ageable12, NoAI15,
player skin flags at WIRE 10 (server registers 16 — classic trap), species
16+ overlays (creeper fuse/powered/ignited, item slot10, minecart17-22,
boat17-19...). Eye heights weakest data (only Player1.62/Enderman2.55 solid).

## Agent 22 — GUI widgets/font/chat (received)

GUI scale: auto = largest sf keeping >=320x240 (examples H), scaled coords
 everywhere, mouse = floor(raw*scaled/fb). Buttons 200x20 widgets.png
rects (disabled y46/normal66/hover86, centers measured locally), click on
mouse-DOWN, cycle buttons rebuild label from enum. Slider travel 8px:
value=clamp((mx-(x+4))/(w-8)). TextField max32 default, word=space-run
only, blink counter/6%2, no drag-select in 1.8.9 [U]. ScrollList content=
header+n*slotH+4, wheel px/notch UNRESOLVED. Font measured locally:
advance=inkWidth+1 (space=4), glyph_sizes.bin HIGH nibble first-ink /
LOW nibble last-ink per 16px cell; §-codes full table (color clears styles),
shadow (c&FCFCFC)>>2 offset+1+1, bold = +1 pass AND +1 advance.
Chat: 100-line caps, wrap=floor(widthPx/scale), fade 180->200 ticks closed,
input max100. Creative search: lowercase substring on localized display
name only, empty=all. Unknowns §11 (thumb sprite, button >200 split, CJK
advance 16vs17, wheel scaling, chat slider polynomials) = differential list.

## Agent 45 — time/weather/border/gamerules (received)

Noon/midnight PRESETS and /time query day ABSENT in 1.8.9 (day=1000,
night=13000 only). Time vs DayTime separate i64s, DayTime NOT moduloed in
storage. Celestial formula + checkpoints recorded. Sleep: brightness
isDaytime (I<4 blocks), fully-asleep >=100t, all non-spectators in dim,
skip resets weather timers (not clearWeatherTime). Weather tick EXACT
order thunder-then-rain with toggle/reroll SPLIT-TICK quirk and clear-timer
forcing timers to 1/2 (post-clear = thunderstorm in ~2t after expiry!);
strength ramp +-0.01/t (100t to full); /weather optional seconds (default
300+nextInt(600) fresh Random, clamp 1..1e6). Border lerp WALL-CLOCK ms
(saved remaining, load restarts), damage players-only beyond safezone,
warningBlocks/Time serialized Double but int internally. GameRules = the
15 observed stringly-typed rules (sorted map, unknown preserved ANY type).
Difficulty: hardcore forces Hard every tick; damage scaling only for
difficulty-flagged sources; starve floors Easy10/Normal1/Hard0 HP.
CORRECTION vs Agent42 regen: slow regen at food>=18 every 80t exhaust+3
(Agent42 said +6.0/HP — flag discrepancy: Agent45 bytecode-level says
exhaustion+=3 at heal tick in FoodStats; resolve by trace before coding.)

## Agent 27 — multiplayer sync (received)

Tracking: EntityTrackerEntry per entity; ranges vanilla (NOT 128):
player 512 (usually chunk-gated in practice), creatures 80, items/arrows
64, fireballs/TNT 160, xp32 [L-M per-type table needs T-E4 measurement].
Chunks SQUARE Chebyshev vd (default10), no unload packet in 47 (client
discards by own RD). Teleport correction: S08 flags=0 absolute in vanilla,
NO confirm packet, "moved wrongly" re-send loop, stale-packet race;
thresholds L (T-M3/T-M4 binary search). Inventory: H1 OPEN — vanilla S32
accepted may ALWAYS be false after clicks (client resyncs via S2F/S30)
vs generic true-on-valid; T-I1 capture discriminates BEFORE coding client
rollback. KeepAlive ~1s cadence/30s timeout [CAP measure]. Respawn/dim:
S07 forces client world teardown even same-dim; login sequence §6.1.

## Agent 7 — chunk mesher behavioral spec (received)

Bake buckets: face quads keyed by DECLARED cullface (not geometric normal);
no-cullface = general quads always drawn. Cull rule via bounds-inset +
neighbour opaque-cube test; glass/ice same-material, leaves Fancy-only.
Shade down.5/up1/NS.8/EW.6. AO path iff smooth && blocklight==0 &&
ambientocclusion; AO values .2 cube/1.0 else, vertex = mean4 (1/.8/.6/.4
practical), lightmap = mean4 with zero-samples replaced by center FIRST,
corner gating quirk (diagonal only consulted under conditions — known
off-by-one, replicate bug-compatibly after T2), partial side quads bilinear,
NO quad flipping in 1.8.9 (Agent8 flip claim rejected for 1.8). Tints:
3x3 XZ average first; grass (1-temp,1-rain*temp) colormap texel, spruce
#619961, birch #80A755, swamp grass #5C694E/foliage #496137 (note Agent41/
11 swamp values differ slightly by source — verify by pixel), water
#3F76E4 x3x3. Grass block = dirt element + overlay element sides-only
cutout-mipped tintindex0. Fluids: corner heights over 2x2 footprint,
deficit (lvl+1)/9 weight x10 at lvl0/>=8, top -0.001, sides NO 0.125 drop
in 1.8.9 (raw corner heights, inset .001, double-sided 8 verts, lower-half
V), underside top copy condition. Dirty: expand +-1 all axes then section
floor-div (corner edit = 8 sections), 18^3 snapshot, unloaded neighbour =>
EMPTY mesh. Translucent resort: >1.0 distSq moved, first 15 sections in
visibility order, stable far->near centroid sort. Tests T1-T10 designed.

## Agent 40 — structures deep research (received)

Empirical from user's saves: Village.dat [17,-19] (fps test world) BB 75x22x43,
23 children catalogued (ViStart well 6x15x6, roads, houses, church, smith,
shop w/ chest, lamp; stored child fields Terrace/C/T/Chest/crop CA-CD/Length/
GD/O/Desert must be replayed not re-rolled); Mineshaft.dat [-8,30] (fps test
cr) 106 children GD<=9 (corridors len 5/10/15/20 h3, crossings, stairs rise8);
Monument.dat [-15,9] BB 58x23x58 single OMB child, Processed=16 chunks.
Corrections: ONE scattered generator (desert/jungle/witch by candidate biome,
no per-type salts in 1.8), dungeon spawner = zombie/skeleton/spider ONLY,
End City confirmed absent (1.9+). Mineshaft: per-chunk nextInt(80)<max(|x|,|z|)
gate THEN nextDouble()<0.004 [M]. Stronghold 3 total (not 128 rings).
Monument: deep-ocean centre 32-grid, 3 elder guardians, gold core room.
data/*.dat schema frozen evidenced: Features{"[cx,cz]": id,ChunkX/Z,BB[6],
Children{...}, Valid/Processed} — villages.dat (lowercase) is a DIFFERENT
system (door/villager population, empty in samples). Salt-fitting NEGATIVE
result: remembered generic cell-seed formula does NOT reproduce either
empirical start — per-type salts/multipliers unknown P0, do not hardcode.

## Agent 17 — mob AI (received)

Architecture: goal+target task lists, lower priority first, mutex bits;
ground A* (integer node values in 1.8.9, named enum is later), fly/swim/
slime custom helpers bypass pathfinding. followRange: zombie40, most16,
enderman64, ghast/blaze100. Per-mob lists recorded (passive swim/panic/
mate/tempt/followParent/wander; skeleton ArrowAttack 40t/20t Hard fires
<=15 blocks, strafe/backoff<4 + sun flee; creeper swell 3blk/30t/power3
charged6; spider daylight-neutral unless provoked + wall climb, cave
spider always hostile+poison Normal+; enderman stare-aggro <=64 no pumpkin
+ teleport; blaze 3s charge volley3; ghast ~3s shots; slime hop cycle
split 4->4x2->4x1; bat hang/wake; villager door-based breeding
pop<floor(.35*doors), cooldown6000t; golem defends village, dmg 7-21).
Pathing: step1, planned fall <=3, fences/closed iron always blocked,
closed wood door navigator-flag dependent, water blocked for land mobs.
Spawning H: caps monster70/creature10/water5/ambient15, effective
floor(base*eligible/289), sphere 24..128 blocks from player, monster
light<=7, creature light>=9, bat y<=63 light<=3, squid y46-62 water,
slime chunks y<40. Despawn instant >128, 1/800/tick 32-128 (idle-timer
gating L), never <=32; named/tamed/passenger/item-holder persistent;
passives/villagers/golems never distance-despawn. Difficulty: HP/speed
do NOT scale; zombie door-break Hard only. Local difficulty = base +
inhabited-time (cap~1.5) + days (from day3 cap~2.25 day63) + moon(0-.25)
scales equipment/effects only (exact weights L). Breeding love600t/
cooldown6000t/growth24000t (-10%/feed); leash snaps >10 blocks.

## Agent 41 — terrain features deep-dive (received)

Ore table H (coal20/size17/Y<128, iron20/9/<64, gold2/9/<32 — mesa gold bonus
is 1.10+ ABSENT in 1.8.9, redstone8/8/<16, diamond1/8/<16, lapis1/7 triangular
center16 (roll composition L), emerald 3-8x size1 Y~4-31 extreme-hills biomes
only formula L). Caves: worm carvers (not noise), 15 attempts/origin with
nextInt(7) skip gate candidate M-L (~2.1 systems), startY candidate
nextInt(nextInt(120)+8) L, room/branch params L — golden-fit P0. Ravines:
probability candidate nextInt(50)==0 L, width~5 depth~40 L-M. Trees: shapes
per generator M (oak 4-6, fancy oak 5-16, birch 5-7, mega jungle 10-29,
acacia angled...), treesPerChunk per-biome mostly L (default 10 candidate,
jungle ~50?, savanna ~1, disabled biomes sentinel). Lakes water~1/4 lava~1/8
rolls L-M. Decorator defaults field values M (flowers2 grass1 mushrooms1
reeds10 lilypads10) x multipliers L. Ice Spikes ID140 CONFIRMED (not 160+).
Populate stage order candidate: lakes->dungeons->minables/ores->decorations.

## Agent 20 — audio (received, final Batch-2 report: 40/40)

sounds.json EXISTS in 1.8.9 (asset index, 37,731B, 246 events, 578 ogg
106.5MB; JAR has 0 sounds). Format: {event:{category,sounds[]}} entries
string|{name,volume,pitch,weight,stream}|{type:event} recursive (creative
music expands music.game). Vanilla: NO pitch/weight/subtitle keys in
entries (support pitch/weight for packs, ignore subtitle — subtitles are
1.9+ ABSENT in 1.8.9, do not implement). Categories 9: master(only
gui.button.press)/music/record/weather/block/hostile/neutral/player/
ambient — NO gui category (later). Quirks: step.* are NEUTRAL category,
swim.splash is BLOCK. Master=0 skips every play (bytecode).
No place.* events: place reuses dig.<material>; metal = stone sounds at
pitch 1.5 (no metal event); step vol=StepSound.vol*0.15, dig/place vol=
(StepSound.vol+1)/2 pitch*0.8, NO pitch RNG at those sites (gai 0.8+rand
claim rejected for 1.8.9). Mob pitch triangular base+(r1-r2)*0.2; baby
base1.5 CAP. Cave ambience vol.7 pitch .8+rand*.2 delay 6000+nextInt(12000)t.
Music ticker table (menu/game/creative/nether/end/endboss/credits delays)
+ 12 records (2256-2267 MED order). Attenuation TWO layers (HIGH):
MC maxDist = vol<=1 ? 16 : 16*vol (floor 16 — NOT modern 16*vol for quiet
sounds), Paulscode LINEAR gain = 1-dist/maxDist; pitch clamp [.5,2].
Rust rec: mc189-audio = symphonia(ogg,vorbis only) + cpal 0.16 (cached
locally! rodio/symphonia/lewton NOT cached) + own voice mixer (64 voices,
stream:true entries never whole-decoded). First-dep fetch triggers Agent38
D38-1 MSRV/lockfile decision deliberately.

## Established locally without agents

- `java.util.Random` exact stream verified vs Java oracle (`mc189-java-math`).
  Caveat: `nextGaussian` uses Math.log/sqrt — pattern exact, last-ulp may
  differ by JVM/libm; tracked in KNOWN_DIFFERENCES.md.
- NBT format implemented from public wire spec (`mc189-nbt`), unit-tested.
