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

## Lang-census system rows (Agent 4, 57 systems)

| System | Status | Evidence |
|---|---|---|
| Main menu/title (+old-GL, Realms buttons) | Not started | menu.*19 |
| Loading/generating/converting screens | Not started | menu.generating* |
| Select/create/edit world (hardcore, bonus chest, cheats) | Not started | selectWorld.*49 |
| Flat world customiser | Not started | createWorld.customize.flat.*9 |
| Customized world customiser (toggles/presets) | Not started | custom.*60 presets.*5 |
| Generator types (default/flat/largeBiomes/amplified/customized/debug) | Not started | generator.*7 |
| Multiplayer server list/add/direct | Researching | selectServer/addServer/multiplayer |
| Open to LAN | Not started | lanServer.*4 |
| Pause menu | Not started | menu.game* |
| Options core+video (138 keys: RD/graphics/AO/clouds/mipmap/VBO/FOV...) | Not started | options.* |
| Options chat + reducedDebugInfo + realmsNotifications | Not started | options.chat.* |
| Options skin/model parts | Not started | options.modelPart.* |
| Options difficulty/lock | Not started | options.difficulty.* |
| Audio categories (9: master/music/record/weather/hostile/neutral/player/block/ambient) | Not started | soundCategory.*9 |
| Language + force-unicode-font | Not started | language.* translation.test.* |
| Streaming/Twitch legacy UI (1.8.9 last; no modernisation, service Low) | Not started | stream.*48 options.stream.*29 |
| Snooper settings | Not started | options.snooper.* |
| Controls/keybinds (41 keys, sprint present) | Not started | key.*41 |
| HUD/chat/common buttons | Not started | chat.*14 gui.*13 |
| Death screen+messages (23 causes, fell variants) | Not started | death.*43 deathScreen.*9 |
| Container GUIs (23 keys) | Not started | container.* |
| Creative inventory tabs (12 itemGroups) | Not started | itemGroup.*12 |
| Book/sign/command-block UIs | Not started | book.* advMode.* |
| Resource packs screen (format 1) | Not started | resourcePack.*11 |
| Demo mode (5-day) | Not started | demo.*19 |
| Disconnect/login failures | Researching | disconnect.*14 connect.*3 |
| Achievements classic tree (34; NO advancements) | Not started | achievement.*72 |
| Statistics (68 keys; stats/*.json in saves) | Not started | stat.*68 |
| Commands: scoreboard (78 keys) | Not started | commands.scoreboard.* |
| Commands: worldborder/time/weather/gamerule/title/particle/etc | Not started | commands.* (see RESEARCH) |
| Commands: chat/messaging (help/me/say/msg/tellraw) | Not started | commands.generic/message/tellraw |
| Commands: server admin (ban/op/whitelist/publish/save) | Not started | commands.ban/op/whitelist... |
| Commands: block/world (setblock/fill/clone/compare/testforblock/blockdata/replaceitem) | Not started | commands.setblock/fill/clone... |
| Commands: entity/player (summon/effect/enchant/give/clear/xp/tp/execute/trigger/stats/testfor) | Not started | commands.summon/effect/... |
| Gamerules roster (names not in lang; Med conf) | Not started | via level.dat GameRules observed |
| Potion effects (23) + brewing naming | Not started | potion.*85 |
| Enchantments (35 keys) | Not started | enchantment.* |
| Entity attributes (13 keys) | Researching | attribute.* (protocol 0x20 CAP) |
| Blocks tile.* (198 IDs, see registry research) | Not started | tile.*342 |
| Items item.* (IDs 256-431+discs Med) | Not started | item.*870 banner-inflated |
| Survival loop pre-1.9 combat/hunger/XP/tiers | Not started | WEB+Agent12/13 tables |
| Entities roster (bosses/horses/golem/villager professions) | Not started | entity.*66 |
| Redstone (components High, timing Low) | Not started | itemGroup.redstone+tile census |
| Dimensions Overworld/Nether/End | Not started | generator+save DIM evidence |
| Weather (overworld only) | Not started | commands.weather/downfall |
| Time/day cycle/sleep | Not started | commands.time.* |
| Anvil persistence (read Researching, write Not started) | Researching | Agent31: 1895 chunks |
| Worldgen/biomes/structures/loot (exact seed) | Not started | Agent10 P0 list |
| Protocol 47 multiplayer | Researching | Agent25 spec + CAP list |
| Audio (OGG from asset objects; 0 in JAR) | Not started | 1.8.json sounds 578 |
| Screenshot/debug overlay (+reducedDebugInfo) | Not started | screenshot.* commands.debug.* |
| Realms entry stub / misc singletons | Not started | mcoServer.title etc — Realms scoped out honestly |
| Loot RNG-driven gameplay (tables Low) | Not started | stat.fish* + chest keys |

Confidence = existence/scope unless noted in RESEARCH.md. Statuses use Agent-39 evidence rules above.
