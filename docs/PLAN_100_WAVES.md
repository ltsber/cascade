# Cascade — 100-Wave / 2,100-Agent Quality Plan

Status: **DRAFT — awaiting user approval. Nothing in this plan has launched.**
Scope exclusions: waves/agents launched before this plan (incl. current Wave 1/2
and reviewers RP1–RP5) are NOT counted in the 100 waves / 2,100 agents below.

## Hard guarantees

- **100 waves, 21 agents per wave = 2,100 agents** (> 2,000 minimum, never fewer).
- Every wave launches **more than 10 agents** (21).
- After Wave 100: **50 additional test agents, launched one-by-one** (sequential,
  not parallel), each testing one game area end-to-end. These 50 are extra,
  on top of the 2,100.
- Quality over speed: no wave is "done" on an agent's say-so. Gates below.
- During execution: **do not stop, do not ask the user questions** (user does not
  answer). Only stop-conditions are the safety ones in §5.
- Repo stays **private** until the user says otherwise. No Mojang assets, source,
  or server jars are ever committed; assets load at runtime from the user's own
  prepared tree only.

## Effort estimate (honest)

A single agent on this machine typically takes ~10–40 minutes of wall-clock.
2,100 agents at ~6-way concurrency ≈ **120–350 hours** of machine time, plus
integrator build/test between waves. Tokens: prior waves averaged roughly
0.3–1.5M effective tokens per agent → this program is plausibly
**0.6B–3B tokens**. User has stated unlimited tokens/time; this estimate exists
so approval is informed.

## Per-wave template (21 agents, fixed roles)

Waves run internally in sub-batches (dependencies inside a wave are sequenced;
concurrency cap §4). Roles:

| # | Role | Count | Duty |
|---|---|---:|---|
| 1 | Specifier | 1 | Turns the wave topic into exact per-agent briefs: files owned, APIs frozen, acceptance tests. Blocks implementers until written. |
| 2–9 | Implementers I1–I8 | 8 | Disjoint file ownership each. Scoped tests must pass. No commits. |
| 10–13 | Reviewers R1–R4 | 4 | Each reviews 2 implementers: correctness, spec fidelity, no collateral edits, no placeholder-as-final. |
| 14–15 | Testers T1–T2 | 2 | Independent tests: unit/integration + golden or screenshot/LSP diffs as applicable. Try to break the code. |
| 16–17 | Perf auditors | 2 | Bench before/after. Optimization rule: outputs bit-identical (f64 order in noise/worldgen/sim never changes; no fast-math). |
| 18–19 | Docs agents | 2 | Update TODO.md, KNOWN_DIFFERENCES.md, specs, wave log. Record every deviation honestly. |
| 20 | Safety/compat auditor | 1 | Legal assets, public-tree check (`tools/check_public_tree.py`), protocol/API compat, no signature breakage without integrator sign-off. |
| 21 | Final verifier | 1 | Full scoped build + test + clippy on touched crates, smoke run where relevant, gate report to integrator. |

**Wave gate (all required before next wave starts):**
1. All 8 implementer diffs reviewed PASS (or fixed + re-reviewed).
2. Scoped tests green; texture-existence test and golden tests green where touched.
3. Clippy `-D warnings` clean on touched crates (pre-existing debt is burned down
   in Waves 1–5, then enforced).
4. Perf auditors record numbers; any regression >5% must be explained or reverted.
5. Integrator (main agent) independently rebuilds + retests + updates wave log.
   No agent self-certifies integration.

## Phases (100 waves)

### Waves 4–6 — Animals, all of them (63 agents) *(user directive 2026-12-14)*
All 1.8.9 animals in Rust with vanilla AI + original models/textures loaded
at runtime from the user's own assets: pig, sheep, cow, mooshroom, chicken,
rabbit, horse, donkey, mule, skeleton/zombie horse, ocelot, wolf, squid, bat.
Wave 4: entity framework + model renderer (entity texture boxes) + pig/sheep/
cow/chicken wander AI. Wave 5: rabbit/horse family/wolf/ocelot/squid/bat,
breeding (love mode, babies), feeding/shearing/milking/egg interactions,
tempt/follow/panic goals. Wave 6: mooshroom + variants polish, natural
spawning rules, screenshot-compare per animal. Mechanics Wave 39+ keeps
non-animal entities (hostiles, projectiles, villagers).

### Waves 1–3 + 7–8 — Foundation & safety (105 agents)
Workspace unification (all crates into root members, TEMP tables removed),
clippy-zero sweep, fmt, shared test harness + golden-capture tooling,
release-build FPS baseline with the FPS probe, CI-style gate scripts,
`check_public_tree.py --history` in the gate. Exit: one command builds/tests
the whole repo clean.

### Waves 9–18 — Renderer quality (210 agents)
Per-chunk GPU buffers hardening, registry/model join (real block models:
slabs, stairs, fences, plants, torches, doors…), cullface-correct meshing,
transparency sorting, liquid corner heights, sky/sun/moon/stars, clouds,
fog curves, particle system, block-highlight box, hand/item rendering,
mipmap policy, screenshot-diff harness vs original-equivalent scenes.
Exit: screenshot diffs on a fixed scene set reviewed wave by wave.

### Waves 19–28 — Worldgen exactness (210 agents)
P0: permutation-shuffle variant + octave seeding fit against fresh original
golden worlds. P1: density constants, selector blend, biome kernel/weights,
heightmap semantics. Then: caves/carve fidelity, ores, trees/decorate,
structures (villages/mineshafts/monuments placement + writer), loot tables
consumption order, spawn-point selection, slime chunks. Each feature lands
with a golden chunk diff (bit-identical hash per chunk for test seeds).
Exit: golden hash suite green for the golden seeds.

### Waves 29–38 — GUI & home screen (210 agents)
Main menu same-to-same from `docs/HOME_SCREEN_SPEC.md`: panorama cube draw,
logo halves, splash (yellow, tilt, pulse) from real `texts/splashes.txt`,
exact 5-row layout, button states from `widgets.png`. Then: options screens,
controls rebinding, pause menu, inventory/crafting screens, chat overlay,
death screen, loading/progress screens, font rendering parity (mc189-gui
font vs vanilla glyphs), accessibility contrast. Exit: menu screenshot-diff
checklist signed per element.

### Waves 39–51 — Gameplay mechanics, non-animal (273 agents)
Gamemode wiring (creative flight/immunity/insta-break/reach, survival damage/
hunger/starve/regen/eat, adventure, spectator) into the real game loop;
break/place timing + highlight; inventory/hotbar mechanics; crafting;
smelting; XP; combat basics; entities (item drops, passive mobs, hostiles
basic AI); redstone D3/D8 remaining bugs + full PowerGrid world wiring;
fluids (water/lava flow); ladders/vines; doors/trapdoors/fences collision;
fall damage, swimming, sprint FOV; day cycle + sleeping; weather hooks.
Exit: scripted mechanic test suite (headless sim scenarios) green.

### Waves 52–61 — World persistence (210 agents)
Anvil writer↔reader roundtrip byte tests, save-slot creation in singleplayer,
player data save/load, chunk streaming with unload + dirty tracking,
existing-save loading (user's Flatpak saves read-only → copies in tests),
autosave, crash-safety (atomic writes). Exit: save → edit → reload → identical
world hash; real save opens in engine.

### Waves 62–71 — Multiplayer (210 agents)
Protocol 47 client completion: login sequence polish, chunk column packets,
block-change packets, entity spawn/move, chat, keepalive/compression edge
cases, disconnect handling; join flow from the home/multiplayer screens;
local offline-mode 1.8.9 server integration tests (server jar stays outside
repo); latency/FPS under network load. Exit: joins a real offline 1.8.9
server, walks around, breaks/places, chat visible.

### Waves 72–81 — Audio (210 agents)
Sound registry from prepared assets (sounds.json mapping), playback backend
(device output behind feature flag), positional mixing, footsteps/break/place
hooks into mechanics, entity sounds, music menu/world tracks, volume options
wiring. Exit: audible events match actions in a scripted test; silent-safe
when no device.

### Waves 82–91 — Modding (210 agents)
Frozen mod API traits (blocks/items/recipes/loot registries), data-driven
mods (JSON) loading, Wasm component mods with sandbox + capability limits,
example mods (one data, one Wasm), mod-loader errors surfaced in UI,
compatibility documentation (honest Java/Forge boundary — never claimed).
Exit: example mods load, alter a block/recipe, and unload cleanly.

### Waves 92–97 — Optimization sweeps (126 agents)
One wave per crate hot path (render upload/mesher, worldgen noise/terrain,
sim collision/redstone, protocol buffers, assets atlas/patch, launcher
prepare, binary size/startup). Every change bit-identical; bench evidence
before/after in the wave log. Exit: FPS at radius 3+ in release ≥60 on this
machine, zero output diffs vs pre-wave golden hashes.

### Waves 98–100 — Hardening & release (63 agents)
Full regression (all test suites, golden hashes, screenshot diffs, live
offline-server session), public-tree/history audit, launcher release build
+ tarball + checksums, documentation final pass (README, TODO, known
differences honest list), private-repo push + GitHub Release assets.
Exit: release candidate tagged; repo still private unless user says public.

## Final test phase — 50 agents, one-by-one (after Wave 100)

Sequential (one agent at a time — each launches only after the previous
agent's report is integrated). Each agent actually runs the game/suite in its
area and files PASS/FAIL with evidence (logs, FPS, screenshots/hashes):

1. Boot → main menu panorama/logo/splash render
2. Menu buttons (all five) + hover/disabled states
3. Options screen open/close/persist
4. Singleplayer create world (seed A)
5. Singleplayer create world (seed B) + golden hash compare
6. Load existing save (copy) — chunks/entities intact
7. Mouse capture/hide/look (X11 + Wayland notes)
8. WASD movement + collision vs walls/stairs/slabs
9. Jump, sprint, sneak, fly toggle
10. Break blocks (insta-break creative) + highlight alignment
11. Place blocks (all hotbar types) + no self-intersection
12. Block physics edge cases (border chunks, y=0/255)
13. Survival: damage, fall damage, death/respawn
14. Survival: hunger, eating, starvation, regen
15. Creative: immunity, no hunger loss, flight
16. Inventory: pick up, hotbar switch, drop
17. Crafting basics (planks→sticks→crafting table→pickaxe) if mechanics landed
18. Fluids: water flow, lava, swimming
19. Redstone: torch/lamp/lever circuit, piston push
20. Entities: drops despawn, passive mob wander
21. Day/night cycle + time commands/hooks
22. Save world → quit → reload → identical hash
23. Chunk streaming radius/FPS at radius 3, 5, 8
24. Release-build FPS measurement (probe) at spawn + in motion
25. Texture audit: every block id renders non-missingno (top 60 ids visual)
26. Lighting: caves dark, surface bright, smooth-lighting toggle
27. Sky/sun/moon/clouds render
28. Panorama rotation smoothness (menu idle 60 s)
29. Splash text changes per menu visit; logo halves align
30. Audio: break/place/footstep sounds fire
31. Audio: no-device fallback silent-safe
32. Multiplayer: status ping against local offline server
33. Multiplayer: login + chunk sync + walk
34. Multiplayer: break/place sync-visible (second instance or server log)
35. Multiplayer: chat send/receive + keepalive over 10 min idle
36. Protocol fuzz re-run (no panics)
37. Worldgen golden seeds (3 user seeds) chunk hashes
38. Structures: village/mineshaft presence in a fitted seed world
39. Performance: terrain gen time per chunk (p50/p95)
40. Performance: memory (RSS) after 10 min roaming
41. Launcher: auto-detect jar, prepare, verify end-to-end on clean dir
42. Launcher: manual finder path + settings persistence + concurrent-save race
43. Mods: data mod loads and changes a recipe/block
44. Mods: Wasm mod loads under sandbox; hostile mod denied writes
45. Error paths: missing assets dir, corrupted chunk, bad seed string
46. Alt-Tab/focus loss + mouse recapture; window resize
47. Long soak: 30 min roaming, no crash/leak growth
48. Public-tree + history audit (no assets/secrets ever committed)
49. Documentation accuracy spot-check (README/TODO vs actual behavior)
50. Final acceptance run: build from clean checkout state, launch, play 5 min,
    compile the go/no-go report

Any FAIL files a fix brief; fixes land as integrator-scoped changes with a
reviewer, then that test agent re-runs. The 50 are sequential by design.

## Execution discipline (§4–§5)

§4 Concurrency: max ~6 agents running at once (machine: 4 GB RAM, HDD,
`CARGO_BUILD_JOBS=2`, `TMPDIR=/home/ltsber/.cache/mc189-tmp`). Agents are
launched in sub-batches respecting in-wave dependencies
(specifier → implementers → reviewers → testers/perf → docs/auditor → verifier).
Agents never commit; never edit outside owned files; never run parallel cargo.

§5 Stop conditions (only these): (a) risk of committing Mojang assets/secrets,
(b) build corruption that would destroy others' work, (c) hardware failure.
Everything else: log it in KNOWN_DIFFERENCES / wave log and keep going.
Questions to the user: **none** during execution — decisions are made from
specs/goldens in-repo and recorded.

Progress tracking: this file gets a wave log table (wave, agents launched,
gate result, FPS/test headlines) updated by the integrator after each wave.
Count rule: subagent launches are counted when spawned; reviewers/testers
count the same as implementers. Target: ≥2,100 before the 50-agent test phase,
each wave ≥10 (exactly 21 by template).
