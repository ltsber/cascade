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
(e.g. installed via Prism launcher, Official Minecraft launcher, Multi MC or any other official launcher you already use). A prepare script then builds the local game
files on *your* machine from *your* installation:

```bash
python3 tools/extract_assets.py            # merges client JAR assets +
                                           # asset-index objects into
                                           # local-assets/vanilla-1.8.9/ (git-ignored)
python3 tools/extract_assets.py --dry-run  # preview counts/hashes only
```

The script verifies asset-object SHA-1 hashes against the index, writes a
manifest with the source JAR/index hashes, and `tools/check_public_tree.py`
(in CI) rejects game artifacts in the tree and in git history. For **1.8.9**
the legacy asset index `1.8.json` splits the game files in two: textures,
models, and blockstates live in the client JAR, while sounds and other
languages live in the object store — the script merges both. The prepare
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
