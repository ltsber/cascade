# Cascade

[![Stars](https://img.shields.io/github/stars/ltsber/cascade?style=flat-square)](https://github.com/ltsber/cascade/stargazers)
[![Forks](https://img.shields.io/github/forks/ltsber/cascade?style=flat-square)](https://github.com/ltsber/cascade/network/members)
[![CI](https://img.shields.io/github/actions/workflow/status/ltsber/cascade/ci.yml?style=flat-square)](https://github.com/ltsber/cascade/actions)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg?style=flat-square)](LICENSE)
[![Latest release](https://img.shields.io/github/v/release/ltsber/cascade?style=flat-square)](https://github.com/ltsber/cascade/releases)
[![Downloads](https://img.shields.io/github/downloads/ltsber/cascade/total?style=flat-square)](https://github.com/ltsber/cascade/releases)

**Minecraft Java Edition 1.8.9, rebuilt in Rust no Java at runtime.**

This project aims for exact compatibility with the original 1.8.9 client: identical
world generation for a given seed, vanilla movement and block physics and multiplayer.
It's not playable yet and is in progress 


[Status](#status) for what's implemented and what isn't yet.

| | |
|---|---|
| ![Terrain](showcase/terrain.png) | ![Animals](showcase/animals.png) |
| ![Spawn area](showcase/hero.png) | ![Pause menu](showcase/menu.png) |

## Quick start

You need your own copy of Minecraft Java Edition 1.8.9 (any launcher you
already use). Cascade ships no Mojang code; it prepares assets locally from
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

- **World**: world spawn matches with an 100% whilebiome match is 36%.

- **Blocks**: all 198 block (0–197)

- fully built in rust.
  Rendering uses the real 1.8.9 blockstate and model so slabs, stairs, fences and torches get their actual shapes instead of place holder.
- **Gameplay**: first-person movement (walk/sprint/sneak/swim/fly).
- **Animals**: pig, sheep, cow, chicken, rabbit, horse family, wolf, ocelot,
  squid, bat and mooshroom etc with models, AI goals, breeding, taming,
  milking/shearing, and natural spawning.


## Status

Under active development. Singleplayer creative/survival.
world generation is being fitted stage by stage against the original
(biomes and noise construction match for tested seeds; terrain density,
caves, decoration and structures are next).
Expect rough edges — nothing is marked compatible without testing against the original game.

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
