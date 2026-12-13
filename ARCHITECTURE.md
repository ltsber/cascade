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
| `mc189-world` | Chunk storage (16×16×256, sections), block/light arrays, biome bytes | Not started |
| `mc189-worldgen` | Terrain, biomes, decoration, caves/ravines/ores/trees/structures, loot RNG order | Not started (Agent 10 researching exact algorithm) |
| `mc189-protocol47` | Protocol 47 client: framing, login, play packets, chunk/entity sync | Not started (Agent 25) |
| `mc189-render` | OpenGL renderer (glow vs wgpu decision pending Agent 5/6), chunk meshing, entities, sky/weather/particles | Not started |
| `mc189-audio` | OGG playback from user assets, positional attenuation, categories | Not started |
| `mc189-gui` | 1.8.9 screens/HUD/chat/debug, font from assets | Not started |
| `mc189-mods` | Native mod loader + API (WASM vs dylib decision pending Agents 28–30); Forge-Java feasibility documented separately | Not started |
| `mc189-game` | Binary: wires everything, singleplayer (integrated server = same world/rules code) | Not started |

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
