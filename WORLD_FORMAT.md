# World Format (Anvil / NBT) Compatibility

Status: `Researching` (Agent 31 inspecting the user's Flatpak saves:
`New World`, `fps test cr`, `fps test world`).

Requirements: read existing 1.8.9 worlds; preserve player data, inventories,
entities, block entities, metadata; write files the original Java 1.8.9 can
load (documented limits only); reopen+resave must never silently regenerate
or alter terrain; identical-seed regeneration is covered by TODO Phase 4.

Already implemented: `mc189-nbt` (tag wire format 0–12 incl. LongArray,
modified UTF-8 strings, strict truncated/trailing checks).

## Evidence from user's saves (Agent 31, read-only full parse)

Golden differential seeds (`Data.RandomSeed`, gzip `level.dat`, root `""`
compound `{FML, Forge, Data}` — no `DataVersion` in 1.8.9; `version=19133`,
`generatorVersion=1`, `generatorName="default"`):

| World | Seed | GameType |
|---|---|---|
| `New World` | `-4731273322343239275` | Creative(1) |
| `fps test cr` | `3364116392406593341` | Creative(1) |
| `fps test world` | `-3369461037977538742` | Survival(0), no Player/playerdata |

- Regions: 8 `.mca`, 1,895 chunks, **all zlib(2)**, sector-aligned; chunk
  `Level` has exactly 12 keys (+optional TileTicks), `V=1`, sparse ascending
  sections `{Blocks[4096], Data/SkyLight/BlockLight[2048 nibbles], Y}` —
  **no `Add` array** (vanilla ids <256; Forge registry here = 198 blocks).
  Biome bytes observed incl. `129` (signed −127) — preserve raw bits.
- Forge siblings must be preserved verbatim (mod list, numeric registries
  K/V: blocks=198, items=337/338, fluids); string IDs in inventories
  (e.g. `testdummy:Dummy` id 4096 in New World).
- `playerdata/<uuid>.dat` root == `Data.Player` compound exactly; filename
  from UUIDMost/Least. `forcedchunks.dat` is **raw uncompressed NBT**
  (exception — sniff gzip magic vs raw). `session.lock` = BE i64 epoch-ms +
  OS lock. `level.dat_old` = previous save rotation; `level.dat_mcr` is a
  frozen pre-init template — **ignore on load**.
- DIM-1/DIM1 present only as skeletons (forcedchunks + villages .dat, no
  region dir) — tolerate/create lazily.
- Numeric tag types are exact (Health Short, Difficulty Byte, seeds/times
  Long, speeds Float…); empty lists carry element-type 0; compound order is
  Java HashMap order — diff semantically, preserve unknown NBT opaquely.
