# Cascade v0.4.0 — Release Notes

Minecraft Java Edition 1.8.9 reimplementation in pure Rust. Protocol 47 offline multiplayer, Anvil-compatible saves, native mod support roadmap.

## What's new since v0.3.0

### Persistence (Wave 8)
- Crash-safe atomic writes for region files, `level.dat`, and player sidecars: temp-file staging → flush+fsync → atomic rename → parent-dir fsync. Previous save bytes stay intact until rename succeeds.
- Corrupt/truncated chunk recovery: `read_region_file_recovering` logs per-chunk errors once and falls back to generated terrain — never panics on a bad save.
- Corrupt `level.dat` gates world-open with a clear error instead of regenerating silently.
- Lossy `OsString` argv parsing — non-UTF8 command-line args no longer panic.
- `ensure_section` uses direct indexing (no `& 15` wrap alias) — section 16 can no longer silently alias section 0.

### Renderer (Waves 9–11)
- Block selection highlight wireframe (black, alpha 0.4, +0.002 expand) drawn on the raycasted target while captured.
- Block-atlas mipmap policy applied from settings (`mipmap_levels`: 0 = NEAREST/no mip, 1–4 = LINEAR_MIPMAP_LINEAR + generated chain + MAX_LEVEL clamp).
- Mining hit-puff particles on block break progress.
- Atlas gutter `BLOCK_GUTTER = 4` with edge-extrusion filtering to prevent texture bleeding.
- Grass side overlay at 0.005 offset to avoid z-fighting with FAR = 400.
- Fluid back-quad removed (no double-blend under disabled cull).
- Translucent chunks drawn back-to-front by chunk-centre distance (was insertion order).
- Block-model join: `BlockModelSet` loaded from assets and wired into `prepare_chunk` meshing via `set_block_models` (real slabs/stairs/fences/plants/torches/doors shapes).
- **Cloud layer plane** (Fast/Fancy) drawn after sky dome/celestials and before terrain, with time-based wind drift and `clouds.png` texture support.

### Audio (Wave 72+ groundwork)
- `mc189-audio` crate: sounds.json registry (246 vanilla events, 578 ogg files), gain/pitch mixer, 64-voice pool, `AudioSystem::resolve`.
- `playback` feature gate: dependency-free stub backend (no-op offline) with documented unblock path for `symphonia` + `cpal` vendoring.

### Multiplayer (Wave 62+ groundwork)
- Protocol 47 client crate: connection/framing/varint, login/status/play packet structs, offline-mode client (`OfflineClient`), join-flow audit with packet gap list.

### Animals (Waves 4–6)
- All 1.8.9 passive mobs: pig, sheep, cow, mooshroom, chicken, rabbit, horse/donkey/mule/skeleton-horse/zombie-horse, ocelot, wolf, squid, bat.
- Vanilla AI: wander, tempt, follow, panic, graze, breed (love mode/babies), feed, shear, milk, taming, sit.
- Original models/textures loaded at runtime from user's own assets.

### Build & tooling
- `gate.sh`: fmt/build/test/clippy/fallback/public-tree/smoke/release stages, `CARGO_BUILD_JOBS<=2`, `--offline`.
- `tools/screenshot_diff.py`: pixel-diff harness with self-test.
- 1363 tests passing across 37 crate suites; clippy `-D warnings` clean; fmt clean; `check_public_tree.py --history` PASS.

## Known limitations
- World generation is not yet bit-identical to vanilla 1.8.9: biome GenLayer stage-1 matches (100% biome match at spawn), heightmap matches, but density-shape (water/floor) requires vanilla-identical noise fitting (R3–R9 in progress).
- Audio playback is a stub until `symphonia`/`cpal` are vendored offline.
- Multiplayer client join flow is audited but not yet fully wired into the game loop.
- No Mojang assets are committed; assets load at runtime from the user's own prepared tree.

## Installation
See `README.md` for build instructions. Requires Rust 1.74+, `CARGO_BUILD_JOBS=2` recommended on 4 GB hosts.
