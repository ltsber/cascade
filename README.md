# Cascade

[![Stars](https://img.shields.io/github/stars/ltsber/cascade?style=flat-square)](https://github.com/ltsber/cascade/stargazers)
[![Forks](https://img.shields.io/github/forks/ltsber/cascade?style=flat-square)](https://github.com/ltsber/cascade/network/members)
[![CI](https://img.shields.io/github/actions/workflow/status/ltsber/cascade/ci.yml?style=flat-square)](https://github.com/ltsber/cascade/actions)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg?style=flat-square)](LICENSE)
[![Latest release](https://img.shields.io/github/v/release/ltsber/cascade?style=flat-square)](https://github.com/ltsber/cascade/releases)
[![Downloads](https://img.shields.io/github/downloads/ltsber/cascade/total?style=flat-square)](https://github.com/ltsber/cascade/releases)

**Minecraft Java Edition 1.8.9, reimplemented from scratch in Rust — no Java at runtime.**

![Gameplay](showcase/gameplay.gif)

Cascade aims for exact compatibility with the original 1.8.9 client: identical
world generation for a given seed, vanilla movement and block physics,
Protocol 47 multiplayer, and Anvil saves the original can read. It's a
singleplayer-playable work in progress, not a finished product — see
[Status](#status) for what's implemented and what isn't yet.

| | |
|---|---|
| ![Terrain](showcase/terrain.png) | ![Animals](showcase/animals.png) |
| ![Spawn area](showcase/hero.png) | ![Pause menu](showcase/menu.png) |

## Quick start

You need your own copy of Minecraft Java Edition 1.8.9 (any launcher you
already use). Cascade ships no Mojang files; it prepares assets locally from
your installation and reads them at runtime.

```bash
# 1. Prepare assets locally (or use the launcher GUI, see below)
python3 tools/extract_assets.py

# 2. Build and run
cargo build --release -p mc189-game -p cascade-launcher
./target/release/cascade --play
```

The launcher does the same asset preparation with a GUI and can also be run
from source:

```bash
cargo run -p cascade-launcher
```

Controls: `WASD` move, mouse look, `Space` jump, `Shift` sneak, `F` toggle
fly, `G` toggle creative/survival, `1–9`/scroll select hotbar, middle-click
pick block (creative), `Esc` menu. Seed and gamemode can be passed on the
command line: `./target/release/cascade --play --seed 42 --gamemode survival`.

## What's implemented

- **World**: generated terrain with flowing water, chunk streaming with
  distance-based eviction, sky-light fill and relighting on block edits.
- **Blocks**: all 198 block IDs (0–197) with vanilla properties — hardness,
  blast resistance, harvest tools, drops — encoded in Rust. Rendering uses
  the real 1.8.9 blockstate/model JSON (340 blockstates, 1080 models):
  slabs, stairs, fences and torches get their actual shapes, with per-face
  textures, tintindex and cullface rules.
- **Gameplay**: first-person movement (walk/sprint/sneak/swim/fly), timed
  block breaking with crack overlay and particles (stone by hand takes
  150 ticks, as in the original), block placing, eating, hearts/hunger HUD.
- **Animals**: pig, sheep, cow, chicken, rabbit, horse family, wolf, ocelot,
  squid, bat and mooshroom with models, AI goals, breeding, taming,
  milking/shearing, and natural spawning.
- **Exact primitives**: bit-exact `java.util.Random` streams (including the
  `nextInt(1)` draw behaviour), wrapping arithmetic, and the GenLayer biome
  pipeline rebuilt to match the original's layer graph.

## Status

Under active development. Singleplayer creative/survival is playable;
world generation is being fitted stage by stage against the original
(biomes and noise construction match for tested seeds; terrain density,
caves, decoration and structures are next). Multiplayer currently covers
server status ping and offline-mode login; audio and mod support are
planned. Expect rough edges — nothing is marked compatible without
differential testing against the original game.

**Legal:** Cascade contains no Mojang code, textures, sounds or worlds, and
CI enforces this over both the tree and the full git history
(`tools/check_public_tree.py`). Assets are copied from your own installation
to a local, git-ignored directory at setup time. NOT AN OFFICIAL MINECRAFT
PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.

## Build & test

```bash
cargo test --workspace          # 988+ tests
cargo clippy --workspace --all-targets -- -D warnings
python3 tools/check_public_tree.py --history
```

## Layout

- `crates/mc189-core` — positions, IDs, block states
- `crates/mc189-java-math` — exact `java.util.Random` implementation
- `crates/mc189-worldgen` — terrain/biome generation
- `crates/mc189-world`, `crates/mc189-anvil` — chunk storage, Anvil/NBT I/O
- `crates/mc189-registry` — block/item/entity data tables
- `crates/mc189-render` — atlas, mesher, glow/OpenGL renderer, entity models
- `crates/mc189-sim` — player physics, entities, animals, fluids, breaking
- `crates/mc189-protocol47` — wire protocol (offline login)
- `crates/mc189-assets` — local asset resolution
- `crates/mc189-game` — the playable client (`cascade` binary)
- `crates/cascade-launcher` — setup/launcher GUI

License: MIT for Cascade's own code (see `LICENSE`).
