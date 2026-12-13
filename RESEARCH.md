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

## Established locally without agents

- `java.util.Random` exact stream verified vs Java oracle (`mc189-java-math`).
  Caveat: `nextGaussian` uses Math.log/sqrt — pattern exact, last-ulp may
  differ by JVM/libm; tracked in KNOWN_DIFFERENCES.md.
- NBT format implemented from public wire spec (`mc189-nbt`), unit-tested.
