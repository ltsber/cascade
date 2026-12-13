# Cascade

**Minecraft Java Edition 1.8.9, reimplemented in Rust — no Java at runtime.**
(Cascade = the Rust client/launcher being built in this repo. Work in
progress: foundations + research; see `TODO.md` for the full tracker.)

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

Download a launcher build from this repository's Releases page when one is
published (the repo is currently private, so only people with repo access
can download until the owner makes it public), or build from source:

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

License: MIT for Cascade's own code (see `LICENSE`).
