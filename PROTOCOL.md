# Protocol 47 (Minecraft 1.8.9) — Behavioral Spec

Status: `Researching` — Agent 25 report received (gai + minecraft-data
pc/1.8 cross-checked, confidence-marked). Full packet tables are in that
report (RESEARCH.md pointers); key facts frozen here. Items marked CAP must
be verified by capture against a local offline 1.8.9 server (dev oracle)
before implementation claims.

## Framing / types (high confidence)

- Frame: VarInt length ‖ VarInt packet ID ‖ payload; unknown IDs skippable
  by frame length. TCP fragmentation must be handled.
- Compression (after Set Compression, login 0x03 / play 0x46): plain packet
  shorter than threshold sent raw with DataLength=0; otherwise zlib
  (RFC1950, not gzip) with VarInt uncompressed length. Vanilla threshold ~256.
- VarInt/VarLong: 7-bit LE groups, signed reinterpretation, no ZigZag,
  max 5/10 bytes. Goldens: -1→ffffffff0f, 300→ac02, INT_MAX→ffffffff07.
- Encryption (online only): AES-128-CFB8, key=IV=secret, whole framed stream,
  enabled by client immediately after Encryption Response. Offline-mode
  path fully specified (no encryption request; offline UUIDv3 from
  MD5("OfflinePlayer:"+name) with version/variant bits) — implementation target.
- KeepAlive 0x00: VarInt-encoded i32 (NOT a long, NOT fixed-4) — echo exact
  value serverbound 0x00. [CAP payload width]
- BlockPos packed i64 BE: `x26 | y12 | z26` ((x&0x3FFFFFF)<<38|(y&0xFFF)<<26|(z&...));
  goldens (1,2,3)→0000004008000003, (-1,-1,-1)→ffffffffffffffff.
- Slot: id i16; if id>=0: count i8, damage i16, NBT (0x00 = empty, else raw
  uncompressed named root — retain bytes opaquely). Empty slot = FFFF.
- Entity metadata: (type<<5|index) key + value, terminator 0x7F; types 0..7
  (byte,short,int,float,string,slot,vec3i,rotations pitch/yaw/roll f32).
- UUID: String in Login Success; 16-byte binary in Spawn Player/Player List.
- Chunk Data: 0x21 single column, 0x26 bulk (both exist). Height 256 always;
  16-bit primary bitmask selects sections; per section 4096×u16 blocks
  (id<<4|meta, index y*256+z*16+x), 2048 block-light nibbles (even=high),
  2048 sky-light if sent; then 256 biome bytes (z*16+x) for full columns.
  Sizes: 1 section+sky+biome=12544, 16 sections+sky+biome=196864.

## Packet tables (Agent 25 §3, confidence H unless noted)

- Clientbound MUST-handle: KeepAlive 00, JoinGame 01, Chat 02, EntityEquip 04,
  SpawnPos 05, UpdateHealth 06, Respawn 07 (dimension i32), PlayerPosLook 08
  (flags rel bits 1/2/4/8/16, NO teleport-confirm in 47), HeldItem 09,
  Animation 0B, SpawnPlayer 0C (16B uuid), SpawnObject 0E, SpawnMob 0F,
  SpawnPainting 10, SpawnXPOrb 11, EntityVelocity 12, DestroyEntities 13,
  RelMove 15, Look 16, Look+RelMove 17, Teleport 18, HeadLook 19,
  EntityStatus 1A (i32 eid), AttachEntity 1B, Metadata 1C, Effects 1D/1E,
  SetExperience 1F, UpdateAttributes 20 (propertyCount i32! [CAP]),
  ChunkData 21, MultiBlockChange 22, BlockChange 23, BulkChunk 26,
  SpawnGlobalEntity 2C, Open/CloseWindow 2D/2E, SetSlot 2F, WindowItems 30,
  WindowProperty 31, ConfirmTransaction 32, PlayerListItem 38, Abilities 39,
  PluginMessage 3F, Disconnect 40, SetCompression 46, ResourcePackSend 48.
- Serverbound MUST-send: KeepAlive 00, Chat 01 (plain, 100 chars),
  UseEntity 02, Player{03}/Position{04}/Look{05}/PosLook{06} (feet Y +1.62 eye),
  Digging 07, BlockPlacement 08 (cursor scale [CAP]), HeldItemChange 09 (i16),
  ArmAnimation 0A, EntityAction 0B, SteerVehicle 0C [CAP trailing byte],
  CloseWindow 0D, ClickWindow 0E, ConfirmTransaction 0F, CreativeSlot 10,
  EnchantItem 11, UpdateSign 12, Abilities 13, TabComplete 14, ClientSettings 15,
  ClientCommand 16, PluginMessage 17, Spectate 18, ResourcePackStatus 19.
- Deferrable clientbound (skip by frame length until implemented): TimeUpdate,
  Explosion, Effect/Sound/Particle, GameState, Sign/Map/BlockEntity updates,
  Scoreboard family, ServerDifficulty, CombatEvent, Camera, WorldBorder,
  Title, Header/Footer, EntityNBT. Field layouts NOT asserted — CAP first.

## Movement semantics

Per-tick client packet choice (vanilla): changed pos+look→06, pos→04,
look→05, onGround-only→03. Clientbound 08 flag bits make components relative.
Send feet position + truthful onGround byte; validate finite coords.

## Testing plan (Agent 25 §5)

Golden vectors (VarInt/Pos/Slot/metadata/compression framing/AES-CFB8
OpenSSL vectors) as unit tests; loopback mock-server scripted scenarios
(status ping, offline login+compression, relative teleport, chunk parse,
window NBT echo, fuzz robustness); later live capture vs local offline
1.8.9 server oracle to resolve all CAP items. Online Microsoft/Mojang auth
explicitly deferred — do not fabricate.
## Live offline-server evidence (2026-12-13, Agent C + RMC review)

The offline client was verified against a real vanilla 1.8.9 server
(official server jar SHA-1 `b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd`,
downloaded to local scratch only — never in this repo; Java 8 runtime from
the user's launcher install, dev-oracle only): `online-mode=false`,
FLAT world, view-distance 3. `status_ping` returned the real 1.8.9/47
status JSON and `OfflineClient::connect_offline("SteveTest")` reached Play
(server logged the join; UUID matched the offline derivation). Server was
stopped afterwards and the port freed. Mock-server tests (real FrameCodec
on both ends, joined threads) cover status/login/encryption-rejection/
disconnect without a live server.
