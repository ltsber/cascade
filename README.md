# Minecraft Java 1.8.9 → Rust Reimplementation

Faithful, independent Rust reimplementation of the user's installed
Minecraft Java Edition 1.8.9 (PineconeMC / ElyPrismLauncher Flatpak
instance). Same look, behavior, world generation (exact seeds), save format
(Anvil/NBT), and Protocol 47 multiplayer — in pure Rust, no Java/JVM at
runtime. Original Mojang source/assets are never copied or redistributed;
the game loads the user's own legally obtained assets at runtime.

**Start here:** [`TODO.md`](TODO.md) is the canonical tracker (every
requirement, statuses, acceptance criteria). Nothing is marked compatible
without differential evidence against the original — see
`KNOWN_DIFFERENCES.md`.

Primary reference installation (read-only):
`~/.var/app/io.github.elyprismlauncher.ElyPrismLauncher/data/ElyPrismLauncher/instances/1.8.9/`
(secondary native duplicate: `~/.local/share/ElyPrismLauncher/instances/1.8.9/`).

Build (target machine is modest: i3-5005U / 4 GB / HDD — jobs capped at 2
in `.cargo/config.toml`):
```
cargo test --workspace
```
