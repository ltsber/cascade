# Compatibility Matrix

Evidence rules (Agent 39): one status word per cell; Verified rows link an
EV packet (commit + harness + oracle JAR hash + auditor != author);
dead link / open KD>=S1 in scope => row is invalid, demote to Incomplete.
`[x]` in TODO only at Tested+. Gaussian values scoped Incomplete (S3).

Rule: `Verified against original` requires a differential test vs. the
installed 1.8.9 (see TESTING.md). Anything else is a claim without evidence.

| System | Status | Evidence / tracker |
|---|---|---|
| java.util.Random stream | Verified against original (oracle) | `mc189-java-math` tests vs captured Java oracle vectors |
| NBT wire format | Implemented (unit-tested) | `mc189-nbt` tests; real-save verification pending (Agent 31) |
| World generation (exact seeds) | Not started | TODO Phase 4; research Agent 10 |
| Biomes / decoration / structures | Not started | TODO Phase 4 |
| Loot / RNG consumption order | Not started | TODO Phase 4 |
| Anvil read existing worlds | Not started | Agent 31 inspecting user's 3 saves |
| Anvil write (loadable by original) | Not started | TODO Phase 5 |
| Blocks/items registries (ID+meta) | Not started | Agents 12/13 |
| Player physics/collision | Not started | Agents 14/15 |
| Rendering/GUI/audio | Not started | Agents 5/6 |
| Protocol 47 multiplayer | Not started | Agent 25 |
| Native Rust mods | Not started | Agents 28–30 (ABI decision) |
| Java/Forge mod bytecode support | Researching (feasibility) | Agents 28–30; never claim from native mods |
