# Modding

Status: `Researching` — Agents 28–30 decision received (see below).

## Decision (Agents 28-30)

- **Phase 1: data-driven mods** (JSON content w/ host behaviour presets) —
  zero toolchain, cannot crash host, forces registry/save design first.
- **Phase 2: Wasm code mods on Wasmtime** — primary code ABI. Flat host
  functions (register content, typed events, world queries by ID), pinned
  host/guest versions; Component Model only where it buys checkability.
- Native dynlibs: trusted first-party escape hatch ONLY (extern "C",
  repr(C), explicit ABI version). Never the public ABI — Rust ABI is
  unstable across rustc versions and dlclose is unsafe with live callbacks.
- Lifecycle: discover -> validate deps (topological, fail fast) ->
  register -> **registry freeze** -> world load -> events/tick.
  Content IDs are namespaced strings allocated by host, persisted in save;
  removed mods tombstone IDs forever. Hot-unload safe ONLY for passive
  no-registered-content observer mods between frames.
- Capabilities denied by default (network/fs per-manifest opt-in).
- Forge/Java bytecode without a JVM = building a JVM + mirroring
  thousands of vanilla/Forge Java API signatures + ASM/coremod/Mixin +
  LWJGL shims: estimated 3-7 person-years to boot faithful Forge with one
  simple mod. Documented in RESEARCH.md; do not promise it.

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
