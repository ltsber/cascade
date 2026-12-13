# Installation Inventory (evidence, 2026-12-13)

Read-only inspection. Originals never modified. Full JSON:
`/tmp/opencode/mc189_inventory.json` (regenerate with
`/tmp/opencode/mc189_inventory.py`).

## Primary: PineconeMC = ElyPrismLauncher Flatpak

Root: `~/.var/app/io.github.elyprismlauncher.ElyPrismLauncher/data/ElyPrismLauncher/`
(Deja confirms PineconeMC Steam/Irori entry launches this Flatpak app.)

- Instances: `1.21.1`, `1.8.9`, `26.3`, `26.4-snapshot-6`, `Fabulously Optimized`, `LC`
- `instances/1.8.9/mmc-pack.json`: Minecraft 1.8.9 + Forge 11.15.1.2318 + LWJGL 2.9.4-nightly-20150209
- Client JAR: `libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar`
  8,461,484 bytes, 5,597 entries (textures 1058, models 1595, blockstates 340,
  lang 1× en_US, sounds 0 in JAR — sounds come from asset objects)
- Meta: `meta/net.minecraft/1.8.9.json` present; asset indexes incl. legacy `1.8.json`; 10,195 asset objects total (all versions shared)
- Mods (14): Aimbot, Auto-Clicker, BetterFps, CustomSkinLoader, HitDelayFix,
  Hurt Animation Remover, MoreCosmetics-Forge-1.8.9, OptiFine 1.8.9 HD U M5,
  Advance Perspective, SafeWalk, blockhithelper, entityculling, togglesprint (+.index)
- Config: autoClicker, entityculling, forge, forgeChunkLoading, hitdelayfix, safewalk, splash, wtapcoach
- `patches/org.lwjgl.json` present (only Flatpak instance)
- Resource packs: `LT NITRO.zip`
- **Saves (3)**: `New World` (2 region files), `fps test cr` (2), `fps test world` (4);
  each has level.dat (+_old, _mcr), playerdata, DIM-1, DIM1, stats — golden differential seeds live here (Agent 31 extracting)

## Secondary: native ElyPrismLauncher

Root: `~/.local/share/ElyPrismLauncher/`

- Instances: `1.12.2`, `1.8.9`, `26.3`, `a1.2.4_01`
- Same `mmc-pack.json` components; client JAR **identical size** (8,461,484 B)
- No `meta/net.minecraft/1.8.9.json`; asset index `1.8.json` present; 6,919 objects
- Mods (14): same core set but CraftPresence + UniLib **instead of** CustomSkinLoader + MoreCosmetics
- **Saves: none** — confirms Flatpak/Pinecone is the played, primary installation

## System/toolchain (observed)

- rustc/cargo 1.99.1; system Java 27.0.1.1 (dev oracle only — final game needs no Java;
  ElyPrism `jre-legacy` is Java 8 for the original), 4 threads, 3.7 GiB RAM, 141 GB free disk
- Hardware per user: i3-5005U, 4 GB RAM, NVIDIA 930M 2 GB, Intel HD 5500, Arch, HDD
