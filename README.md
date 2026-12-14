# Cascade

[![Stars](https://img.shields.io/github/stars/ltsber/cascade?style=flat-square)](https://github.com/ltsber/cascade/stargazers)
[![Forks](https://img.shields.io/github/forks/ltsber/cascade?style=flat-square)](https://github.com/ltsber/cascade/network/members)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg?style=flat-square)](LICENSE)
[![Latest release](https://img.shields.io/github/v/release/ltsber/cascade?style=flat-square)](https://github.com/ltsber/cascade/releases)
[![Downloads](https://img.shields.io/github/downloads/ltsber/cascade/total?style=flat-square)](https://github.com/ltsber/cascade/releases)

**Minecraft Java Edition 1.8.9, reimplemented in Rust — no Java at runtime.**

> 🚧 **Status: under active development — this project is NOT finished and
> is still in the building stage.** The launcher works (asset preparation
> from your own 1.8.9 install), and a playable singleplayer slice exists
> (first-person movement, break/place blocks, generated terrain), but most
> systems are incomplete: world generation is not yet bit-identical to the
> original for a given seed, there is no survival gameplay loop, menus/
> multiplayer/audio/mods are in progress. Expect missing features and
> rough edges. See `TODO.md` / `KNOWN_DIFFERENCES.md` for the honest
> tracker, and `docs/PROGRESS.md` for wave-by-wave status.

> NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH
> MOJANG OR MICROSOFT. Minecraft is a trademark of Mojang Synergies AB; its
> code and assets belong to Mojang and Microsoft under the
> [Minecraft EULA](https://www.minecraft.net/en-us/eula).

## Assets, legally

Cascade ships **no Minecraft files** — no Mojang code, textures, sounds, or
worlds in this repository (enforced by `tools/check_public_tree.py` in CI).

To run Cascade you need **your own copy of Minecraft Java Edition 1.8.9**
(e.g. installed via Prism launcher, Official Minecraft launcher, MultiMC or any other launcher you already use). Cascade Launcher then builds the
local game files on *your* machine from *your* installation.

## Launcher

**Cascade Launcher is the primary way to set up Cascade.** It finds your
existing 1.8.9 installation (or accepts a path you paste), merges the client
JAR assets and asset-index objects into `local-assets/vanilla-1.8.9/`
(git-ignored), verifies hashes, and can apply Cascade patch bundles. It
ships no Minecraft files, downloads nothing from Mojang, and never executes
Java/Mojang code. See [`docs/LAUNCHER.md`](docs/LAUNCHER.md) for the full
first-run flow, patch bundles, and troubleshooting.

Download a launcher build from this repository's Releases page, or build
from source:

```bash
cargo build -p cascade-launcher
cargo run -p cascade-launcher
```

### CLI fallback (developers)

The prepare script remains as the command-line fallback for developers; it
performs the same merge the launcher performs:

```bash
python3 tools/extract_assets.py            # merges client JAR assets +
                                           # asset-index objects into
                                           # local-assets/vanilla-1.8.9/ (git-ignored)
python3 tools/extract_assets.py --dry-run  # preview counts/hashes only
```

Both paths verify asset-object SHA-1 hashes against the index and write a
manifest with the source JAR/index hashes, and `tools/check_public_tree.py`
(in CI) rejects game artifacts in the tree and in git history. For **1.8.9**
the legacy asset index `1.8.json` splits the game files in two: textures,
models, and blockstates live in the client JAR, while sounds and other
languages live in the object store — preparation merges both. The prepare
step is a pure file copy that **never executes Mojang code/Java**.

Extracted files in `local-assets/` are yours, for your machine only.
Never commit or redistribute them.

## Build / test

```bash
cargo test --workspace        # jobs capped at 2 (.cargo/config.toml)
python3 tools/check_public_tree.py --history
```

Faithful-reimplementation rules (exact 1.8.9 world generation incl. seeds,
Anvil save compatibility, Protocol 47 multiplayer, native Rust mods) and
the no-shortcuts process are in `TODO.md`. Architecture in
`ARCHITECTURE.md`; per-subsystem research in `RESEARCH.md` and the
`COMPATIBILITY.md` / `KNOWN_DIFFERENCES.md` trackers. Nothing is marked
compatible without differential evidence against the original game.

## Layout

- `crates/mc189-core` — leaf value types (positions, IDs, BlockState)
- `crates/mc189-java-math` — exact `java.util.Random` stream
- `crates/mc189-nbt` — NBT wire format
- `crates/mc189-worldgen` — 1.8.9 world generation (candidate noise so far)
- more crates per `ARCHITECTURE.md` (world, anvil, assets, registry,
  protocol47, render, sim, gui, audio, mods, game)

## Performance goals

Measured on the development machine (Intel i3-5005U, Intel HD 5500,
60 Hz panel): release build holds the 60 FPS vsync cap at spawn
(radius-3 chunks, ~369k vertices). Uncapped-FPS targets are staged
honestly: **500 FPS at spawn (radius 3, uncapped) is the parity goal**
(the original Java client reaches ~500 FPS there on this machine);
**2,000–4,000 FPS is a stretch goal** pursued only at minimal settings
(tiny render distance, fancy graphics off) — it is not claimed for
full-radius play. See `docs/waves/wave-02-fps-runbook.md` for the
measurement method and `docs/PROGRESS.md` for current numbers.

License: MIT for Cascade's own code (see `LICENSE`).
