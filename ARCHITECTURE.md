# Architecture

Status: `Researching` — interfaces below are the *planned* freeze points;
Batch-1 agent research (see RESEARCH.md) must confirm/adjust before dependent
implementation. Chief architect owns changes to shared interfaces.

## Principles

- Exact 1.8.9 behavior first; no modernization, no added features.
- Rust-only runtime (no Java/JVM/JNI; no launching/wrapping the original).
- Runtime asset loading from the user's installation — no bundled Mojang assets.
- Deterministic worldgen: identical seed ⇒ identical world (see TODO Phase 4).
- Small crates, few dependencies, builds capped at 2 jobs (4 GB RAM / HDD).

## Crate map (planned)

| Crate | Responsibility | Status |
|---|---|---|
| `mc189-java-math` | Exact `java.util.Random`, Java wrapping arithmetic, later noise | **Implemented + oracle-tested** (Random) |
| `mc189-nbt` | NBT wire format (tags 0–12, modified UTF-8) | **Implemented + tested** |
| `mc189-anvil` | Region files (.mca), chunk NBT, `level.dat`, gzip/zlib | Not started (Agent 31 inspecting real saves) |
| `mc189-assets` | Asset index (`1.8.json` legacy) + objects, client JAR, resource packs, atlas stitching | Not started (Agent 2/12/13) |
| `mc189-registry` | Block/item/entity/recipe/sound 1.8.9 registries (ID+meta era) | Not started |
| `mc189-world` | Chunk storage (16×16×256, sparse sections), block/light arrays, biome bytes, WorldAccess/ChunkStore | **Implemented + tested** (packing order candidate, golden self-test pending) |
| `mc189-worldgen` | Terrain, biomes, decoration, caves/ravines/ores/trees/structures, loot RNG order | Not started (Agent 10 researching exact algorithm) |
| `mc189-protocol47` | Protocol 47 client: framing, login, play packets, chunk/entity sync | Not started (Agent 25) |
| `mc189-render` | OpenGL renderer (glow vs wgpu decision pending Agent 5/6), chunk meshing, entities, sky/weather/particles | Not started |
| `mc189-audio` | OGG playback from user assets, positional attenuation, categories | Not started |
| `mc189-gui` | 1.8.9 screens/HUD/chat/debug, font from assets | Not started |
| `mc189-mods` | Native mod loader + API (WASM vs dylib decision pending Agents 28–30); Forge-Java feasibility documented separately | Not started |
| `mc189-game` | Binary: wires everything, singleplayer (integrated server = same world/rules code) | Not started |

## Frozen boundary decisions (Agent 1 chief architect, adopted)

Freeze signatures/invariants only — no constants/tables/pipelines yet.
Dependency DAG (no cycles): leaves `mc189-java-math`, `mc189-nbt`,
**`mc189-core`** (value types) -> `mc189-registry` (pure const tables,
no I/O), `mc189-assets` (**raw resolution only**; atlas stitching lives
in render) -> `mc189-world` (Chunk/ChunkStore, light arrays; lighting
propagation is a pure fn invoked by glue) -> `mc189-anvil` (->world),
`mc189-worldgen` (->core,math,registry,world; **noise lives here**),
`mc189-protocol47` (**wire-pure**, ->core+nbt only), **`mc189-sim`**
(player/entities/inventory/physics/redstone/tile-entities) -> `mc189-render`
(->core,registry,world,assets-raw), `mc189-audio`, `mc189-gui`
(->assets,registry,render-trait) -> mods deferred (future `mc189-mod-api`
leaf, create neither mods crate until ABI decision) -> `mc189-game` top.
Threading v1: single-owner `&mut ChunkStore`, `&Chunk` snapshots, sync
protocol poll (no tokio), per-crate error enums. Dimension v1: overworld
gen only; Nether/End chunks round-trip opaquely, gen returns
Err(UnsupportedDimension) — never fake terrain. Registry = static
vanilla tables; Forge runtime registries are opaque overlay in glue.

## Memory budgets (Agent 35, adopted targets)

Section storage 10,240 B; dense chunk 161.25 KiB, typical ~51 KiB.
RSS soft cap 2 GiB (HDD page-cache protection); mesh cap 640 MiB, storage
320 MiB, decoded-asset caches 64 MiB, atlas default 1024². Eviction:
mesh (circular RD) before storage (Chebyshev 18 + saved). Open renderer
decision: non-indexed 128 B/quad (Agent 35) vs indexed u32 152 B/quad
(Agents 5/6 32 B vertex) — faces share few vertices, benchmark at M3.
CPU mesh mirrors forbidden; atlas CPU copy freed after GPU upload.

## Key decisions pending (evidence first)

1. Render stack: **DECIDED — `glow` + winit/glutin, target OpenGL 3.3 core**
   (Agents 5/6: HD 5500 wgpu Vulkan/HasVK is weak, GL backend secondary;
   glow gives direct state control, no shader-compile startup on HDD).
   One small shader: texture × vcolor × lightmap sample, alpha-test discard,
   manual fog. Vertex: 32B interleaved (pos f32×3, RGBA8, UV u16×2,
   lightmap 2×0-15, normal i8×3+pad), u32 indices, translucent CPU quad list
   kept for resort. 1.8.9 = variants-only blockstates (NO multipart, 1.9+).
2. Mod ABI: WebAssembly guest vs native dylib vs data-driven-first — Agents 28–30.
3. Worldgen constants: every unverified constant stays flagged until
   differential tests against original-generated chunks confirm it.
