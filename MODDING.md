# Modding

Status: `Researching` (Agents 28–30). This file becomes the mod contract.

## Requirements (non-negotiable)

Native Rust mod system: discovery, metadata, dependencies, loading, init
lifecycle, events, custom blocks/items/entities/recipes/commands/GUI,
custom textures/resources, worldgen extensions, config files, compatibility
checks, error isolation, logging, versioning. Documented `mods/` directory
and install process. Stable/sandboxed ABI preferred (WebAssembly evaluated
first — native dylibs are not portable across Rust versions).

Unloading only "where technically safe": registry/worldgen mods are
load-time-only by design; document the safe subset.

## Java/Forge mods — honest scope

Native Rust mods do **not** support Java/Forge bytecode. Supporting existing
1.8.9 Forge mods without a JVM would require a Rust JVM subset + Forge/FML
compatibility layer — feasibility, scope, and limits are documented by
Agents 28–30 before any implementation claim. Installed mods in the user's
instance are inventoried in INSTALLATION_INVENTORY.md.
