//! Packet structs for Protocol 47 (Minecraft 1.8.9).
//!
//! Encoders produce payload bytes only (no packet-id varint, no framing);
//! decoders consume a [`PacketReader`] over one packet's payload. Layouts
//! follow PROTOCOL.md / minecraft-data pc/1.8 (cross-checked 2026-12-13).

use super::types::{decode_metadata, encode_metadata, MetadataEntry, Slot};
use super::varint::{PacketReader, PacketWriter};
use super::ProtoError;
use mc189_core::BlockPos;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

pub fn decode_block_pos(r: &mut PacketReader) -> Result<BlockPos, ProtoError> {
    Ok(BlockPos::unpack_protocol47(r.i64()?))
}

pub fn encode_block_pos(w: &mut PacketWriter, pos: BlockPos) {
    w.i64(pos.pack_protocol47());
}

/// Fixed-point i32 coordinates (1/32 block) used by spawn/teleport packets.
pub fn fixed_to_f64(v: i32) -> f64 {
    v as f64 / 32.0
}

pub fn f64_to_fixed(v: f64) -> i32 {
    (v * 32.0).round() as i32
}

/// Angle byte -> degrees (256 steps per revolution).
pub fn angle_to_degrees(a: i8) -> f32 {
    a as f32 * 360.0 / 256.0
}

pub fn degrees_to_angle(deg: f32) -> i8 {
    (deg * 256.0 / 360.0).round() as i8
}

fn count_varint(r: &mut PacketReader) -> Result<usize, ProtoError> {
    let n = r.varint()?;
    if n < 0 {
        return Err(ProtoError::InvalidLength(n));
    }
    Ok(n as usize)
}

fn read_uuid(r: &mut PacketReader) -> Result<[u8; 16], ProtoError> {
    let b = r.take(16)?;
    let mut out = [0u8; 16];
    out.copy_from_slice(b);
    Ok(out)
}

fn write_uuid(w: &mut PacketWriter, uuid: &[u8; 16]) {
    w.raw(uuid);
}

fn opt_string(r: &mut PacketReader) -> Result<Option<String>, ProtoError> {
    if r.boolean()? {
        Ok(Some(r.string()?))
    } else {
        Ok(None)
    }
}

fn write_opt_string(w: &mut PacketWriter, v: &Option<String>) {
    match v {
        Some(s) => {
            w.boolean(true);
            w.string(s);
        }
        None => w.boolean(false),
    }
}

// ---------------------------------------------------------------------------
// Handshake / Login / Status
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handshake {
    pub protocol: i32,
    pub host: String,
    pub port: u16,
    pub next_state: i32, // 1 = status, 2 = login
}

impl Handshake {
    pub const ID: i32 = 0x00;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.protocol);
        w.string(&self.host);
        w.u16(self.port);
        w.varint(self.next_state);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            protocol: r.varint()?,
            host: r.string()?,
            port: r.u16()?,
            next_state: r.varint()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginStart {
    pub username: String,
}

impl LoginStart {
    pub const ID: i32 = 0x00;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.string(&self.username);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            username: r.string()?,
        })
    }
}

/// KeepAlive: VarInt-encoded i32 in Protocol 47 (echo exact value back).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeepAlive {
    pub id: i32,
}

impl KeepAlive {
    pub const ID: i32 = 0x00;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.id);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self { id: r.varint()? })
    }
}

/// Status Request (clientbound-of-status, serverbound id 0x00): empty payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusRequest;

impl StatusRequest {
    pub const ID: i32 = 0x00;
    pub fn encode(&self) -> Vec<u8> {
        Vec::new()
    }
    pub fn decode(_r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusResponse {
    pub json: String,
}

impl StatusResponse {
    pub const ID: i32 = 0x00;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.string(&self.json);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self { json: r.string()? })
    }
}

/// Status Ping/Pong: one i64, echoed exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PingPong {
    pub value: i64,
}

impl PingPong {
    pub const ID: i32 = 0x01;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.i64(self.value);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self { value: r.i64()? })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginSuccess {
    pub uuid: String,
    pub username: String,
}

impl LoginSuccess {
    pub const ID: i32 = 0x02;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.string(&self.uuid);
        w.string(&self.username);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            uuid: r.string()?,
            username: r.string()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetCompression {
    pub threshold: i32,
}

impl SetCompression {
    pub const LOGIN_ID: i32 = 0x03;
    pub const PLAY_ID: i32 = 0x46;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.threshold);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            threshold: r.varint()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disconnect {
    pub reason: String,
}

impl Disconnect {
    pub const LOGIN_ID: i32 = 0x00;
    pub const PLAY_ID: i32 = 0x40;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.string(&self.reason);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            reason: r.string()?,
        })
    }
}

// ---------------------------------------------------------------------------
// Play clientbound decoders (encode provided for roundtrip/mock use)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct JoinGame {
    pub entity_id: i32,
    pub gamemode: u8,
    pub dimension: i8,
    pub difficulty: u8,
    pub max_players: u8,
    pub level_type: String,
    pub reduced_debug_info: bool,
}

impl JoinGame {
    pub const ID: i32 = 0x01;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.i32(self.entity_id);
        w.u8(self.gamemode);
        w.i8(self.dimension);
        w.u8(self.difficulty);
        w.u8(self.max_players);
        w.string(&self.level_type);
        w.boolean(self.reduced_debug_info);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            entity_id: r.i32()?,
            gamemode: r.u8()?,
            dimension: r.i8()?,
            difficulty: r.u8()?,
            max_players: r.u8()?,
            level_type: r.string()?,
            reduced_debug_info: r.boolean()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub message: String,
    pub position: i8,
}

pub type ChatMessageC = ChatMessage;

impl ChatMessage {
    pub const ID: i32 = 0x02;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.string(&self.message);
        w.i8(self.position);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            message: r.string()?,
            position: r.i8()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UpdateHealth {
    pub health: f32,
    pub food: i32,
    pub food_saturation: f32,
}

impl UpdateHealth {
    pub const ID: i32 = 0x06;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.f32(self.health);
        w.varint(self.food);
        w.f32(self.food_saturation);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            health: r.f32()?,
            food: r.varint()?,
            food_saturation: r.f32()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Respawn {
    pub dimension: i32,
    pub difficulty: u8,
    pub gamemode: u8,
    pub level_type: String,
}

impl Respawn {
    pub const ID: i32 = 0x07;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.i32(self.dimension);
        w.u8(self.difficulty);
        w.u8(self.gamemode);
        w.string(&self.level_type);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            dimension: r.i32()?,
            difficulty: r.u8()?,
            gamemode: r.u8()?,
            level_type: r.string()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerPosLookC {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub flags: i8,
}

pub type PlayerPositionLookC = PlayerPosLookC;

impl PlayerPosLookC {
    pub const ID: i32 = 0x08;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.f64(self.x);
        w.f64(self.y);
        w.f64(self.z);
        w.f32(self.yaw);
        w.f32(self.pitch);
        w.i8(self.flags);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            x: r.f64()?,
            y: r.f64()?,
            z: r.f64()?,
            yaw: r.f32()?,
            pitch: r.f32()?,
            flags: r.i8()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldItemChangeC {
    pub slot: i8,
}

impl HeldItemChangeC {
    pub const ID: i32 = 0x09;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.i8(self.slot);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self { slot: r.i8()? })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetExperience {
    pub experience: f32,
    pub level: i32,
    pub total_experience: i32,
}

impl SetExperience {
    pub const ID: i32 = 0x1F;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.f32(self.experience);
        w.varint(self.level);
        w.varint(self.total_experience);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            experience: r.f32()?,
            level: r.varint()?,
            total_experience: r.varint()?,
        })
    }
}

// --- Chunk data -------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionWire {
    /// Section index 0..=15 (y = index * 16).
    pub y: u8,
    /// 4096 block states, big-endian u16 `id << 4 | meta`, index y*256+z*16+x within section.
    pub blocks: Vec<u16>,
    /// 2048 nibbles (even index = high nibble).
    pub block_light: Vec<u8>,
    /// 2048 nibbles when sky light was sent, else None.
    pub sky_light: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkColumn {
    pub sections: Vec<SectionWire>,
    pub biomes: Option<[u8; 256]>,
}

pub fn expected_chunk_column_len(bitmask: u16, ground_up: bool, sky_light_sent: bool) -> usize {
    let n = bitmask.count_ones() as usize;
    let per = 4096 * 2 + 2048 + if sky_light_sent { 2048 } else { 0 };
    n * per + if ground_up { 256 } else { 0 }
}

/// Decode one chunk column's concatenated section payload.
/// Validates the byte length exactly: 1 section + sky + biomes = 12544.
pub fn decode_chunk_column(
    bytes: &[u8],
    bitmask: u16,
    ground_up: bool,
    sky_light_sent: bool,
) -> Result<ChunkColumn, ProtoError> {
    let expected = expected_chunk_column_len(bitmask, ground_up, sky_light_sent);
    if bytes.len() != expected {
        return Err(ProtoError::Protocol(format!(
            "chunk column length {} != expected {expected} (bitmask {bitmask:#06x}, ground_up {ground_up}, sky {sky_light_sent})",
            bytes.len()
        )));
    }
    let mut off = 0usize;
    let mut sections = Vec::with_capacity(bitmask.count_ones() as usize);
    for y in 0..16u8 {
        if bitmask & (1u16 << y) == 0 {
            continue;
        }
        let mut blocks = Vec::with_capacity(4096);
        for i in 0..4096 {
            let b0 = bytes[off + i * 2];
            let b1 = bytes[off + i * 2 + 1];
            blocks.push(u16::from_be_bytes([b0, b1]));
        }
        off += 8192;
        let block_light = bytes[off..off + 2048].to_vec();
        off += 2048;
        let sky_light = if sky_light_sent {
            let v = bytes[off..off + 2048].to_vec();
            off += 2048;
            Some(v)
        } else {
            None
        };
        sections.push(SectionWire {
            y,
            blocks,
            block_light,
            sky_light,
        });
    }
    let biomes = if ground_up {
        let mut arr = [0u8; 256];
        arr.copy_from_slice(&bytes[off..off + 256]);
        Some(arr)
    } else {
        None
    };
    Ok(ChunkColumn { sections, biomes })
}

/// Encode a column's concatenated section payload (inverse of
/// [`decode_chunk_column`]); sky presence is the caller's `sky_light_sent`
/// (dimension-aware glue owns it, matching the decode side — RMC review).
pub fn encode_chunk_column(column: &ChunkColumn, sky_light_sent: bool) -> Vec<u8> {
    let sky = sky_light_sent;
    let mut out = Vec::new();
    for s in &column.sections {
        for b in &s.blocks {
            out.extend_from_slice(&b.to_be_bytes());
        }
        out.extend_from_slice(&s.block_light);
        if sky {
            match &s.sky_light {
                Some(v) => out.extend_from_slice(v),
                None => out.extend(std::iter::repeat(0u8).take(2048)),
            }
        }
    }
    if let Some(biomes) = &column.biomes {
        out.extend_from_slice(biomes);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkData {
    pub x: i32,
    pub z: i32,
    pub ground_up: bool,
    pub bitmask: u16,
    /// NOT on the 0x21 wire; caller (dimension-aware glue) supplies it so
    /// section decoding knows whether sky-light nibbles are present.
    pub sky_light_sent: bool,
    pub column: ChunkColumn,
}

impl ChunkData {
    pub const ID: i32 = 0x21;
    pub fn decode(r: &mut PacketReader, sky_light_sent: bool) -> Result<Self, ProtoError> {
        let x = r.i32()?;
        let z = r.i32()?;
        let ground_up = r.boolean()?;
        let bitmask = r.u16()?;
        let data = r.bytes()?;
        let column = decode_chunk_column(&data, bitmask, ground_up, sky_light_sent)?;
        Ok(Self {
            x,
            z,
            ground_up,
            bitmask,
            sky_light_sent,
            column,
        })
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.i32(self.x);
        w.i32(self.z);
        w.boolean(self.ground_up);
        w.u16(self.bitmask);
        w.bytes(&encode_chunk_column(&self.column, self.sky_light_sent));
        w.finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkChunkEntry {
    pub x: i32,
    pub z: i32,
    pub bitmask: u16,
    pub column: ChunkColumn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkChunk {
    pub sky_light_sent: bool,
    pub chunks: Vec<BulkChunkEntry>,
}

pub type BulkChunkC = BulkChunk;

impl BulkChunk {
    pub const ID: i32 = 0x26;
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        let sky_light_sent = r.boolean()?;
        let count = count_varint(r)?;
        // Cap reservation: a bogus count must not pre-allocate huge memory;
        // the truncated-entry reads below fail fast on real bounds.
        let mut metas = Vec::new();
        for _ in 0..count {
            let x = r.i32()?;
            let z = r.i32()?;
            let bitmask = r.u16()?;
            metas.push((x, z, bitmask));
        }
        // Rest buffer: concatenated columns, each ground_up (biomes present).
        let rest = r.take(r.remaining())?.to_vec();
        let mut off = 0usize;
        let mut chunks = Vec::with_capacity(metas.len());
        for (x, z, bitmask) in metas {
            let len = expected_chunk_column_len(bitmask, true, sky_light_sent);
            if rest.len() < off + len {
                return Err(ProtoError::Truncated);
            }
            let column = decode_chunk_column(&rest[off..off + len], bitmask, true, sky_light_sent)?;
            off += len;
            chunks.push(BulkChunkEntry {
                x,
                z,
                bitmask,
                column,
            });
        }
        if off != rest.len() {
            return Err(ProtoError::Protocol(format!(
                "bulk chunk data {} trailing bytes unconsumed",
                rest.len() - off
            )));
        }
        Ok(Self {
            sky_light_sent,
            chunks,
        })
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.boolean(self.sky_light_sent);
        w.varint(self.chunks.len() as i32);
        for c in &self.chunks {
            w.i32(c.x);
            w.i32(c.z);
            w.u16(c.bitmask);
        }
        for c in &self.chunks {
            w.raw(&encode_chunk_column(&c.column, self.sky_light_sent));
        }
        w.finish()
    }
}

// --- Blocks / entities ------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockChange {
    pub pos: BlockPos,
    /// VarInt block state: `id << 4 | meta`.
    pub block_id: i32,
}

impl BlockChange {
    pub const ID: i32 = 0x23;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        encode_block_pos(&mut w, self.pos);
        w.varint(self.block_id);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            pos: decode_block_pos(r)?,
            block_id: r.varint()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MultiBlockRecord {
    /// `(local_x << 4) | local_z`.
    pub horizontal_pos: u8,
    pub y: u8,
    pub block_id: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiBlockChange {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub records: Vec<MultiBlockRecord>,
}

impl MultiBlockChange {
    pub const ID: i32 = 0x22;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.i32(self.chunk_x);
        w.i32(self.chunk_z);
        w.varint(self.records.len() as i32);
        for rec in &self.records {
            w.u8(rec.horizontal_pos);
            w.u8(rec.y);
            w.varint(rec.block_id);
        }
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        let chunk_x = r.i32()?;
        let chunk_z = r.i32()?;
        let count = count_varint(r)?;
        let mut records = Vec::new();
        for _ in 0..count {
            records.push(MultiBlockRecord {
                horizontal_pos: r.u8()?,
                y: r.u8()?,
                block_id: r.varint()?,
            });
        }
        Ok(Self {
            chunk_x,
            chunk_z,
            records,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpawnPlayer {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Angle bytes (wire i8).
    pub yaw: i8,
    pub pitch: i8,
    pub current_item: i16,
    pub metadata: Vec<MetadataEntry>,
}

impl SpawnPlayer {
    pub const ID: i32 = 0x0C;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_id);
        write_uuid(&mut w, &self.uuid);
        w.i32(f64_to_fixed(self.x));
        w.i32(f64_to_fixed(self.y));
        w.i32(f64_to_fixed(self.z));
        w.i8(self.yaw);
        w.i8(self.pitch);
        w.i16(self.current_item);
        encode_metadata(&mut w, &self.metadata);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            entity_id: r.varint()?,
            uuid: read_uuid(r)?,
            x: fixed_to_f64(r.i32()?),
            y: fixed_to_f64(r.i32()?),
            z: fixed_to_f64(r.i32()?),
            yaw: r.i8()?,
            pitch: r.i8()?,
            current_item: r.i16()?,
            metadata: decode_metadata(r)?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpawnMob {
    pub entity_id: i32,
    pub type_id: u8,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: i8,
    pub pitch: i8,
    pub head_pitch: i8,
    pub velocity: [i16; 3],
    pub metadata: Vec<MetadataEntry>,
}

impl SpawnMob {
    pub const ID: i32 = 0x0F;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_id);
        w.u8(self.type_id);
        w.i32(f64_to_fixed(self.x));
        w.i32(f64_to_fixed(self.y));
        w.i32(f64_to_fixed(self.z));
        w.i8(self.yaw);
        w.i8(self.pitch);
        w.i8(self.head_pitch);
        w.i16(self.velocity[0]);
        w.i16(self.velocity[1]);
        w.i16(self.velocity[2]);
        encode_metadata(&mut w, &self.metadata);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            entity_id: r.varint()?,
            type_id: r.u8()?,
            x: fixed_to_f64(r.i32()?),
            y: fixed_to_f64(r.i32()?),
            z: fixed_to_f64(r.i32()?),
            yaw: r.i8()?,
            pitch: r.i8()?,
            head_pitch: r.i8()?,
            velocity: [r.i16()?, r.i16()?, r.i16()?],
            metadata: decode_metadata(r)?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpawnObject {
    pub entity_id: i32,
    pub type_id: i8,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Wire order is pitch then yaw (minecraft-data pc/1.8 spawn_entity).
    pub pitch: i8,
    pub yaw: i8,
    pub data: i32,
    /// Present iff `data != 0`.
    pub velocity: Option<[i16; 3]>,
}

impl SpawnObject {
    pub const ID: i32 = 0x0E;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_id);
        w.i8(self.type_id);
        w.i32(f64_to_fixed(self.x));
        w.i32(f64_to_fixed(self.y));
        w.i32(f64_to_fixed(self.z));
        w.i8(self.pitch);
        w.i8(self.yaw);
        w.i32(self.data);
        if self.data != 0 {
            let v = self.velocity.unwrap_or([0; 3]);
            w.i16(v[0]);
            w.i16(v[1]);
            w.i16(v[2]);
        }
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        let entity_id = r.varint()?;
        let type_id = r.i8()?;
        let x = fixed_to_f64(r.i32()?);
        let y = fixed_to_f64(r.i32()?);
        let z = fixed_to_f64(r.i32()?);
        let pitch = r.i8()?;
        let yaw = r.i8()?;
        let data = r.i32()?;
        let velocity = if data != 0 {
            Some([r.i16()?, r.i16()?, r.i16()?])
        } else {
            None
        };
        Ok(Self {
            entity_id,
            type_id,
            x,
            y,
            z,
            pitch,
            yaw,
            data,
            velocity,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EntityTeleport {
    pub entity_id: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: i8,
    pub pitch: i8,
    pub on_ground: bool,
}

impl EntityTeleport {
    pub const ID: i32 = 0x18;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_id);
        w.i32(f64_to_fixed(self.x));
        w.i32(f64_to_fixed(self.y));
        w.i32(f64_to_fixed(self.z));
        w.i8(self.yaw);
        w.i8(self.pitch);
        w.boolean(self.on_ground);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            entity_id: r.varint()?,
            x: fixed_to_f64(r.i32()?),
            y: fixed_to_f64(r.i32()?),
            z: fixed_to_f64(r.i32()?),
            yaw: r.i8()?,
            pitch: r.i8()?,
            on_ground: r.boolean()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityRelMove {
    pub entity_id: i32,
    /// i8 deltas in 1/32-block units.
    pub dx: i8,
    pub dy: i8,
    pub dz: i8,
    pub on_ground: bool,
}

impl EntityRelMove {
    pub const ID: i32 = 0x15;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_id);
        w.i8(self.dx);
        w.i8(self.dy);
        w.i8(self.dz);
        w.boolean(self.on_ground);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            entity_id: r.varint()?,
            dx: r.i8()?,
            dy: r.i8()?,
            dz: r.i8()?,
            on_ground: r.boolean()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityLook {
    pub entity_id: i32,
    pub yaw: i8,
    pub pitch: i8,
    pub on_ground: bool,
}

pub type LookC = EntityLook;

impl EntityLook {
    pub const ID: i32 = 0x16;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_id);
        w.i8(self.yaw);
        w.i8(self.pitch);
        w.boolean(self.on_ground);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            entity_id: r.varint()?,
            yaw: r.i8()?,
            pitch: r.i8()?,
            on_ground: r.boolean()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityLookRelMove {
    pub entity_id: i32,
    pub dx: i8,
    pub dy: i8,
    pub dz: i8,
    pub yaw: i8,
    pub pitch: i8,
    pub on_ground: bool,
}

impl EntityLookRelMove {
    pub const ID: i32 = 0x17;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_id);
        w.i8(self.dx);
        w.i8(self.dy);
        w.i8(self.dz);
        w.i8(self.yaw);
        w.i8(self.pitch);
        w.boolean(self.on_ground);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            entity_id: r.varint()?,
            dx: r.i8()?,
            dy: r.i8()?,
            dz: r.i8()?,
            yaw: r.i8()?,
            pitch: r.i8()?,
            on_ground: r.boolean()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityVelocity {
    pub entity_id: i32,
    pub velocity: [i16; 3],
}

impl EntityVelocity {
    pub const ID: i32 = 0x12;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_id);
        w.i16(self.velocity[0]);
        w.i16(self.velocity[1]);
        w.i16(self.velocity[2]);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            entity_id: r.varint()?,
            velocity: [r.i16()?, r.i16()?, r.i16()?],
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestroyEntities {
    pub entity_ids: Vec<i32>,
}

impl DestroyEntities {
    pub const ID: i32 = 0x13;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_ids.len() as i32);
        for id in &self.entity_ids {
            w.varint(*id);
        }
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        let count = count_varint(r)?;
        let mut entity_ids = Vec::new();
        for _ in 0..count {
            entity_ids.push(r.varint()?);
        }
        Ok(Self { entity_ids })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EntityMetadataPacket {
    pub entity_id: i32,
    pub metadata: Vec<MetadataEntry>,
}

pub type EntityMetadataC = EntityMetadataPacket;
pub type MetadataPacket = EntityMetadataPacket;

impl EntityMetadataPacket {
    pub const ID: i32 = 0x1C;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_id);
        encode_metadata(&mut w, &self.metadata);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            entity_id: r.varint()?,
            metadata: decode_metadata(r)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeadLook {
    pub entity_id: i32,
    pub head_yaw: i8,
}

impl HeadLook {
    pub const ID: i32 = 0x19;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_id);
        w.i8(self.head_yaw);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            entity_id: r.varint()?,
            head_yaw: r.i8()?,
        })
    }
}

// --- Windows / abilities / player list / plugin -----------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowItems {
    pub window_id: u8,
    pub items: Vec<Slot>,
}

impl WindowItems {
    pub const ID: i32 = 0x30;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.u8(self.window_id);
        w.i16(self.items.len() as i16);
        for it in &self.items {
            it.encode(&mut w);
        }
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        let window_id = r.u8()?;
        let count = r.i16()?;
        if count < 0 {
            return Err(ProtoError::InvalidLength(count as i32));
        }
        let mut items = Vec::new();
        for _ in 0..count {
            items.push(Slot::decode(r)?);
        }
        Ok(Self { window_id, items })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetSlot {
    pub window_id: i8,
    pub slot: i16,
    pub item: Slot,
}

impl SetSlot {
    pub const ID: i32 = 0x2F;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.i8(self.window_id);
        w.i16(self.slot);
        self.item.encode(&mut w);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            window_id: r.i8()?,
            slot: r.i16()?,
            item: Slot::decode(r)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmTransactionC {
    pub window_id: i8,
    pub action: i16,
    pub accepted: bool,
}

impl ConfirmTransactionC {
    pub const ID: i32 = 0x32;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.i8(self.window_id);
        w.i16(self.action);
        w.boolean(self.accepted);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            window_id: r.i8()?,
            action: r.i16()?,
            accepted: r.boolean()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AbilitiesC {
    pub flags: i8,
    pub flying_speed: f32,
    pub walking_speed: f32,
}

pub type PlayerAbilitiesC = AbilitiesC;

impl AbilitiesC {
    pub const ID: i32 = 0x39;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.i8(self.flags);
        w.f32(self.flying_speed);
        w.f32(self.walking_speed);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            flags: r.i8()?,
            flying_speed: r.f32()?,
            walking_speed: r.f32()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerProperty {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerListData {
    Add {
        name: String,
        properties: Vec<PlayerProperty>,
        gamemode: i32,
        ping: i32,
        display_name: Option<String>,
    },
    UpdateGameMode {
        gamemode: i32,
    },
    UpdateLatency {
        ping: i32,
    },
    UpdateDisplayName {
        display_name: Option<String>,
    },
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerListEntry {
    pub uuid: [u8; 16],
    pub data: PlayerListData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerListItem {
    pub action: i32,
    pub entries: Vec<PlayerListEntry>,
}

impl PlayerListItem {
    pub const ID: i32 = 0x38;
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        let action = r.varint()?;
        if !(0..=4).contains(&action) {
            return Err(ProtoError::Protocol(format!("player list action {action}")));
        }
        let count = count_varint(r)?;
        let mut entries = Vec::new();
        for _ in 0..count {
            let uuid = read_uuid(r)?;
            let data = match action {
                0 => {
                    let name = r.string()?;
                    let pcount = count_varint(r)?;
                    let mut properties = Vec::new();
                    for _ in 0..pcount {
                        properties.push(PlayerProperty {
                            name: r.string()?,
                            value: r.string()?,
                            signature: opt_string(r)?,
                        });
                    }
                    PlayerListData::Add {
                        name,
                        properties,
                        gamemode: r.varint()?,
                        ping: r.varint()?,
                        display_name: opt_string(r)?,
                    }
                }
                1 => PlayerListData::UpdateGameMode {
                    gamemode: r.varint()?,
                },
                2 => PlayerListData::UpdateLatency { ping: r.varint()? },
                3 => PlayerListData::UpdateDisplayName {
                    display_name: opt_string(r)?,
                },
                _ => PlayerListData::Remove,
            };
            entries.push(PlayerListEntry { uuid, data });
        }
        Ok(Self { action, entries })
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.action);
        w.varint(self.entries.len() as i32);
        for e in &self.entries {
            write_uuid(&mut w, &e.uuid);
            match &e.data {
                PlayerListData::Add {
                    name,
                    properties,
                    gamemode,
                    ping,
                    display_name,
                } => {
                    w.string(name);
                    w.varint(properties.len() as i32);
                    for p in properties {
                        w.string(&p.name);
                        w.string(&p.value);
                        write_opt_string(&mut w, &p.signature);
                    }
                    w.varint(*gamemode);
                    w.varint(*ping);
                    write_opt_string(&mut w, display_name);
                }
                PlayerListData::UpdateGameMode { gamemode } => w.varint(*gamemode),
                PlayerListData::UpdateLatency { ping } => w.varint(*ping),
                PlayerListData::UpdateDisplayName { display_name } => {
                    write_opt_string(&mut w, display_name)
                }
                PlayerListData::Remove => {}
            }
        }
        w.finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginMessageC {
    pub channel: String,
    pub data: Vec<u8>,
}

pub type PluginMessage = PluginMessageC;

impl PluginMessageC {
    pub const ID: i32 = 0x3F;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.string(&self.channel);
        w.raw(&self.data);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        let channel = r.string()?;
        let data = r.take(r.remaining())?.to_vec();
        Ok(Self { channel, data })
    }
}

// ---------------------------------------------------------------------------
// Serverbound encoders
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessageS {
    pub message: String,
}

impl ChatMessageS {
    pub const ID: i32 = 0x01;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.string(&self.message);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            message: r.string()?,
        })
    }
}

/// Player movement (serverbound 0x03..0x06). Positions are feet position
/// (vanilla sends feet Y; eye is +1.62 server-side).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerMovement {
    Flying {
        on_ground: bool,
    },
    Position {
        x: f64,
        y: f64,
        z: f64,
        on_ground: bool,
    },
    Look {
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    PositionLook {
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
}

impl PlayerMovement {
    pub fn packet_id(&self) -> i32 {
        match self {
            PlayerMovement::Flying { .. } => 0x03,
            PlayerMovement::Position { .. } => 0x04,
            PlayerMovement::Look { .. } => 0x05,
            PlayerMovement::PositionLook { .. } => 0x06,
        }
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        match *self {
            PlayerMovement::Flying { on_ground } => {
                w.boolean(on_ground);
            }
            PlayerMovement::Position { x, y, z, on_ground } => {
                w.f64(x);
                w.f64(y);
                w.f64(z);
                w.boolean(on_ground);
            }
            PlayerMovement::Look {
                yaw,
                pitch,
                on_ground,
            } => {
                w.f32(yaw);
                w.f32(pitch);
                w.boolean(on_ground);
            }
            PlayerMovement::PositionLook {
                x,
                y,
                z,
                yaw,
                pitch,
                on_ground,
            } => {
                w.f64(x);
                w.f64(y);
                w.f64(z);
                w.f32(yaw);
                w.f32(pitch);
                w.boolean(on_ground);
            }
        }
        w.finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Digging {
    pub status: i32,
    pub pos: BlockPos,
    pub face: i8,
}

pub type BlockDigging = Digging;

impl Digging {
    pub const ID: i32 = 0x07;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.status);
        encode_block_pos(&mut w, self.pos);
        w.i8(self.face);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            status: r.varint()?,
            pos: decode_block_pos(r)?,
            face: r.i8()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockPlacement {
    pub pos: BlockPos,
    pub direction: i8,
    pub held_item: Slot,
    pub cursor: [i8; 3],
}

impl BlockPlacement {
    pub const ID: i32 = 0x08;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        encode_block_pos(&mut w, self.pos);
        w.i8(self.direction);
        self.held_item.encode(&mut w);
        w.i8(self.cursor[0]);
        w.i8(self.cursor[1]);
        w.i8(self.cursor[2]);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            pos: decode_block_pos(r)?,
            direction: r.i8()?,
            held_item: Slot::decode(r)?,
            cursor: [r.i8()?, r.i8()?, r.i8()?],
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldItemChangeS {
    pub slot: i16,
}

impl HeldItemChangeS {
    pub const ID: i32 = 0x09;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.i16(self.slot);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self { slot: r.i16()? })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArmAnimation;

impl ArmAnimation {
    pub const ID: i32 = 0x0A;
    pub fn encode(&self) -> Vec<u8> {
        Vec::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityAction {
    pub entity_id: i32,
    pub action: i32,
    pub jump_boost: i32,
}

impl EntityAction {
    pub const ID: i32 = 0x0B;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.entity_id);
        w.varint(self.action);
        w.varint(self.jump_boost);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            entity_id: r.varint()?,
            action: r.varint()?,
            jump_boost: r.varint()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClickWindow {
    pub window_id: u8,
    pub slot: i16,
    pub mouse_button: i8,
    pub action: i16,
    pub mode: i8,
    pub item: Slot,
}

impl ClickWindow {
    pub const ID: i32 = 0x0E;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.u8(self.window_id);
        w.i16(self.slot);
        w.i8(self.mouse_button);
        w.i16(self.action);
        w.i8(self.mode);
        self.item.encode(&mut w);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            window_id: r.u8()?,
            slot: r.i16()?,
            mouse_button: r.i8()?,
            action: r.i16()?,
            mode: r.i8()?,
            item: Slot::decode(r)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmTransactionS {
    pub window_id: i8,
    pub action: i16,
    pub accepted: bool,
}

impl ConfirmTransactionS {
    pub const ID: i32 = 0x0F;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.i8(self.window_id);
        w.i16(self.action);
        w.boolean(self.accepted);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            window_id: r.i8()?,
            action: r.i16()?,
            accepted: r.boolean()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientSettings {
    pub locale: String,
    pub view_distance: i8,
    pub chat_flags: i8,
    pub chat_colors: bool,
    pub skin_parts: u8,
}

impl ClientSettings {
    pub const ID: i32 = 0x15;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.string(&self.locale);
        w.i8(self.view_distance);
        w.i8(self.chat_flags);
        w.boolean(self.chat_colors);
        w.u8(self.skin_parts);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            locale: r.string()?,
            view_distance: r.i8()?,
            chat_flags: r.i8()?,
            chat_colors: r.boolean()?,
            skin_parts: r.u8()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientCommand {
    pub payload: i32,
}

impl ClientCommand {
    pub const ID: i32 = 0x16;
    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.varint(self.payload);
        w.finish()
    }
    pub fn decode(r: &mut PacketReader) -> Result<Self, ProtoError> {
        Ok(Self {
            payload: r.varint()?,
        })
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{MetadataEntry, MetadataValue};

    fn dec<T>(bytes: &[u8], f: impl Fn(&mut PacketReader) -> Result<T, ProtoError>) -> T {
        let mut r = PacketReader::new(bytes);
        let v = f(&mut r).unwrap();
        assert!(r.is_empty(), "trailing bytes remain");
        v
    }

    #[test]
    fn login_status_roundtrips() {
        assert_eq!(StatusRequest.encode(), Vec::<u8>::new());
        let s = StatusResponse {
            json: "{\"version\":{\"protocol\":47}}".into(),
        };
        assert_eq!(dec(&s.encode(), StatusResponse::decode), s);
        let p = PingPong { value: -42 };
        assert_eq!(dec(&p.encode(), PingPong::decode), p);
        let ls = LoginSuccess {
            uuid: "069a79f4-44e9-4726-a5be-fca90e38aaf5".into(),
            username: "Steve".into(),
        };
        assert_eq!(dec(&ls.encode(), LoginSuccess::decode), ls);
        let sc = SetCompression { threshold: 256 };
        assert_eq!(dec(&sc.encode(), SetCompression::decode), sc);
        assert_eq!(sc.encode(), vec![0x80, 0x02]); // varint 256
        let d = Disconnect {
            reason: "kicked".into(),
        };
        assert_eq!(dec(&d.encode(), Disconnect::decode), d);
        assert_eq!(dec(&KeepAlive { id: 7 }.encode(), KeepAlive::decode).id, 7);
    }

    #[test]
    fn join_game_handbuilt_golden() {
        // entityId i32 BE = 42, gamemode 1, dimension -1, difficulty 2,
        // maxPlayers 20, levelType "default", reducedDebug false.
        let mut bytes = vec![0x00, 0x00, 0x00, 0x2A, 0x01, 0xFF, 0x02, 0x14];
        bytes.push(7);
        bytes.extend_from_slice(b"default");
        bytes.push(0x00);
        let j = dec(&bytes, JoinGame::decode);
        assert_eq!(
            j,
            JoinGame {
                entity_id: 42,
                gamemode: 1,
                dimension: -1,
                difficulty: 2,
                max_players: 20,
                level_type: "default".into(),
                reduced_debug_info: false,
            }
        );
        assert_eq!(j.encode(), bytes);
    }

    #[test]
    fn play_scalars_roundtrip() {
        let c = ChatMessage {
            message: "{\"text\":\"hi\"}".into(),
            position: 1,
        };
        assert_eq!(dec(&c.encode(), ChatMessage::decode), c);
        let h = UpdateHealth {
            health: 19.5,
            food: 18,
            food_saturation: 4.25,
        };
        assert_eq!(dec(&h.encode(), UpdateHealth::decode), h);
        let r = Respawn {
            dimension: -1,
            difficulty: 2,
            gamemode: 1,
            level_type: "flat".into(),
        };
        assert_eq!(dec(&r.encode(), Respawn::decode), r);
        let p = PlayerPosLookC {
            x: 1.5,
            y: 64.0,
            z: -2.25,
            yaw: 90.0,
            pitch: -10.0,
            flags: 0x05,
        };
        assert_eq!(dec(&p.encode(), PlayerPosLookC::decode), p);
        let h2 = HeldItemChangeC { slot: 3 };
        assert_eq!(dec(&h2.encode(), HeldItemChangeC::decode), h2);
        let xp = SetExperience {
            experience: 0.75,
            level: 12,
            total_experience: 300,
        };
        assert_eq!(dec(&xp.encode(), SetExperience::decode), xp);
    }

    #[test]
    fn chunk_column_one_section_exact_12544() {
        assert_eq!(expected_chunk_column_len(0x0001, true, true), 12544);
        assert_eq!(expected_chunk_column_len(0x0001, true, false), 10496);
        assert_eq!(expected_chunk_column_len(0xFFFF, true, true), 196864);
        let mut bytes = Vec::with_capacity(12544);
        // blocks: first entry 18 (id1<<4|2), rest 0
        bytes.extend_from_slice(&18u16.to_be_bytes());
        bytes.extend(std::iter::repeat(0u8).take(8192 - 2));
        bytes.extend(std::iter::repeat(0xAB).take(2048)); // block light
        bytes.extend(std::iter::repeat(0xCD).take(2048)); // sky light
        let mut biomes = [0u8; 256];
        for (i, b) in biomes.iter_mut().enumerate() {
            *b = i as u8;
        }
        bytes.extend_from_slice(&biomes);
        assert_eq!(bytes.len(), 12544);
        let col = decode_chunk_column(&bytes, 0x0001, true, true).unwrap();
        assert_eq!(col.sections.len(), 1);
        assert_eq!(col.sections[0].y, 0);
        assert_eq!(col.sections[0].blocks.len(), 4096);
        assert_eq!(col.sections[0].blocks[0], 18);
        assert_eq!(col.sections[0].blocks[1], 0);
        assert_eq!(col.sections[0].block_light, vec![0xAB; 2048]);
        assert_eq!(col.sections[0].sky_light, Some(vec![0xCD; 2048]));
        assert_eq!(col.biomes, Some(biomes));
        assert_eq!(encode_chunk_column(&col, true), bytes);
        // exact-length validation both ways
        assert!(decode_chunk_column(&bytes[..12543], 0x0001, true, true).is_err());
        let mut long = bytes.clone();
        long.push(0);
        assert!(decode_chunk_column(&long, 0x0001, true, true).is_err());
        // no-sky / no-ground_up size
        let short = decode_chunk_column(&bytes[..10496 - 256], 0x0001, false, false).unwrap();
        assert_eq!(short.biomes, None);
        assert_eq!(short.sections[0].sky_light, None);
    }

    #[test]
    fn chunk_data_and_bulk_roundtrip() {
        let mut col = ChunkColumn {
            sections: vec![SectionWire {
                y: 2,
                blocks: vec![0x1234; 4096],
                block_light: vec![0x11; 2048],
                sky_light: Some(vec![0x22; 2048]),
            }],
            biomes: Some([9u8; 256]),
        };
        col.sections[0].blocks[5] = 7;
        let cd = ChunkData {
            x: 3,
            z: -4,
            ground_up: true,
            bitmask: 0x0004,
            sky_light_sent: true,
            column: col.clone(),
        };
        let back = dec(&cd.encode(), |r| ChunkData::decode(r, true));
        assert_eq!(back, cd);

        let bulk = BulkChunk {
            sky_light_sent: true,
            chunks: vec![BulkChunkEntry {
                x: 3,
                z: -4,
                bitmask: 0x0004,
                column: col,
            }],
        };
        let back = dec(&bulk.encode(), BulkChunk::decode);
        assert_eq!(back, bulk);
        // Hand-built bulk header pins field order: sky bool, count varint,
        // x i32, z i32, bitmask u16, then concatenated column bytes.
        let enc = bulk.encode();
        assert_eq!(enc[0], 1);
        assert_eq!(enc[1], 1);
        assert_eq!(&enc[2..6], &3i32.to_be_bytes());
        assert_eq!(&enc[6..10], &(-4i32).to_be_bytes());
        assert_eq!(&enc[10..12], &0x0004u16.to_be_bytes());
        assert_eq!(enc.len(), 12 + 12544);
    }

    #[test]
    fn block_and_entity_packets() {
        let bc = BlockChange {
            pos: BlockPos::new(1, 2, 3),
            block_id: 18,
        };
        // pos golden (1,2,3) -> 0000004008000003, then varint 18
        let mut expect = vec![0x00, 0x00, 0x00, 0x40, 0x08, 0x00, 0x00, 0x03, 0x12];
        assert_eq!(bc.encode(), expect);
        assert_eq!(dec(&bc.encode(), BlockChange::decode), bc);
        expect.clear();

        let mb = MultiBlockChange {
            chunk_x: -1,
            chunk_z: 2,
            records: vec![
                MultiBlockRecord {
                    horizontal_pos: 0x35,
                    y: 64,
                    block_id: 257,
                },
                MultiBlockRecord {
                    horizontal_pos: 0x00,
                    y: 0,
                    block_id: 0,
                },
            ],
        };
        assert_eq!(dec(&mb.encode(), MultiBlockChange::decode), mb);

        let meta = vec![MetadataEntry {
            index: 0,
            value: MetadataValue::Byte(5),
        }];
        let sp = SpawnPlayer {
            entity_id: 9,
            uuid: [7u8; 16],
            x: 1.0,
            y: -2.0,
            z: 3.0,
            yaw: 64,
            pitch: -32,
            current_item: 267,
            metadata: meta.clone(),
        };
        let back = dec(&sp.encode(), SpawnPlayer::decode);
        assert_eq!(back, sp);
        assert_eq!(angle_to_degrees(64), 90.0);

        let sm = SpawnMob {
            entity_id: 10,
            type_id: 54,
            x: 0.5,
            y: 64.0,
            z: -0.5,
            yaw: 0,
            pitch: 0,
            head_pitch: 16,
            velocity: [1, -2, 3],
            metadata: meta.clone(),
        };
        assert_eq!(dec(&sm.encode(), SpawnMob::decode), sm);

        let so = SpawnObject {
            entity_id: 11,
            type_id: 60,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            pitch: 10,
            yaw: 20,
            data: 5,
            velocity: Some([1, 2, 3]),
        };
        assert_eq!(dec(&so.encode(), SpawnObject::decode), so);
        let so0 = SpawnObject {
            data: 0,
            velocity: None,
            ..so.clone()
        };
        assert_eq!(dec(&so0.encode(), SpawnObject::decode), so0);

        let tp = EntityTeleport {
            entity_id: 12,
            x: 32.0,
            y: 64.0,
            z: -32.0,
            yaw: -64,
            pitch: 32,
            on_ground: true,
        };
        assert_eq!(dec(&tp.encode(), EntityTeleport::decode), tp);
        let rm = EntityRelMove {
            entity_id: 12,
            dx: 1,
            dy: -1,
            dz: 2,
            on_ground: false,
        };
        assert_eq!(dec(&rm.encode(), EntityRelMove::decode), rm);
        let lk = EntityLook {
            entity_id: 12,
            yaw: 1,
            pitch: 2,
            on_ground: true,
        };
        assert_eq!(dec(&lk.encode(), EntityLook::decode), lk);
        let lm = EntityLookRelMove {
            entity_id: 12,
            dx: 1,
            dy: 2,
            dz: 3,
            yaw: 4,
            pitch: 5,
            on_ground: true,
        };
        assert_eq!(dec(&lm.encode(), EntityLookRelMove::decode), lm);
        let vel = EntityVelocity {
            entity_id: 12,
            velocity: [100, -200, 300],
        };
        assert_eq!(dec(&vel.encode(), EntityVelocity::decode), vel);
        let dest = DestroyEntities {
            entity_ids: vec![1, 300, -5],
        };
        assert_eq!(dec(&dest.encode(), DestroyEntities::decode), dest);
        let md = EntityMetadataPacket {
            entity_id: 12,
            metadata: meta,
        };
        assert_eq!(dec(&md.encode(), EntityMetadataPacket::decode), md);
        let hl = HeadLook {
            entity_id: 12,
            head_yaw: -8,
        };
        assert_eq!(dec(&hl.encode(), HeadLook::decode), hl);
    }

    #[test]
    fn window_abilities_playerlist_plugin() {
        let wi = WindowItems {
            window_id: 0,
            items: vec![
                Slot::empty(),
                Slot {
                    id: 1,
                    count: 64,
                    damage: 0,
                    nbt_raw: None,
                },
            ],
        };
        assert_eq!(dec(&wi.encode(), WindowItems::decode), wi);
        let ss = SetSlot {
            window_id: -1,
            slot: 5,
            item: Slot::empty(),
        };
        assert_eq!(dec(&ss.encode(), SetSlot::decode), ss);
        let ct = ConfirmTransactionC {
            window_id: 1,
            action: 7,
            accepted: true,
        };
        assert_eq!(dec(&ct.encode(), ConfirmTransactionC::decode), ct);
        let ab = AbilitiesC {
            flags: 0x0F,
            flying_speed: 0.05,
            walking_speed: 0.1,
        };
        assert_eq!(dec(&ab.encode(), AbilitiesC::decode), ab);

        let uuid = [3u8; 16];
        let add = PlayerListItem {
            action: 0,
            entries: vec![PlayerListEntry {
                uuid,
                data: PlayerListData::Add {
                    name: "Steve".into(),
                    properties: vec![PlayerProperty {
                        name: "textures".into(),
                        value: "abc".into(),
                        signature: Some("sig".into()),
                    }],
                    gamemode: 1,
                    ping: 42,
                    display_name: Some("Stevie".into()),
                },
            }],
        };
        assert_eq!(dec(&add.encode(), PlayerListItem::decode), add);
        for (action, data) in [
            (1, PlayerListData::UpdateGameMode { gamemode: 2 }),
            (2, PlayerListData::UpdateLatency { ping: 9 }),
            (3, PlayerListData::UpdateDisplayName { display_name: None }),
            (4, PlayerListData::Remove),
        ] {
            let p = PlayerListItem {
                action,
                entries: vec![PlayerListEntry { uuid, data }],
            };
            assert_eq!(dec(&p.encode(), PlayerListItem::decode), p);
        }
        let pm = PluginMessageC {
            channel: "MC|Brand".into(),
            data: vec![1, 2, 3, 255],
        };
        assert_eq!(dec(&pm.encode(), PluginMessageC::decode), pm);
    }

    #[test]
    fn serverbound_encoders_exact() {
        let chat = ChatMessageS {
            message: "hello".into(),
        };
        assert_eq!(dec(&chat.encode(), ChatMessageS::decode), chat);

        let fly = PlayerMovement::Flying { on_ground: true };
        assert_eq!(fly.packet_id(), 0x03);
        assert_eq!(fly.encode(), vec![1]);
        let pos = PlayerMovement::Position {
            x: 1.0,
            y: 64.0,
            z: 2.0,
            on_ground: false,
        };
        assert_eq!(pos.packet_id(), 0x04);
        assert_eq!(pos.encode().len(), 25);
        let look = PlayerMovement::Look {
            yaw: 90.0,
            pitch: 0.0,
            on_ground: true,
        };
        assert_eq!(look.packet_id(), 0x05);
        let pl = PlayerMovement::PositionLook {
            x: 1.0,
            y: 64.0,
            z: 2.0,
            yaw: 90.0,
            pitch: 0.0,
            on_ground: true,
        };
        assert_eq!(pl.packet_id(), 0x06);
        assert_eq!(pl.encode().len(), 33);

        let dig = Digging {
            status: 2,
            pos: BlockPos::new(1, 2, 3),
            face: 1,
        };
        // varint status 2, packed pos golden, face 1
        assert_eq!(
            dig.encode(),
            vec![0x02, 0x00, 0x00, 0x00, 0x40, 0x08, 0x00, 0x00, 0x03, 0x01]
        );
        assert_eq!(dec(&dig.encode(), Digging::decode), dig);

        let bp = BlockPlacement {
            pos: BlockPos::new(-1, -1, -1),
            direction: 1,
            held_item: Slot::empty(),
            cursor: [8, 16, 24],
        };
        assert_eq!(dec(&bp.encode(), BlockPlacement::decode), bp);
        assert_eq!(bp.encode()[..8], [0xFFu8; 8]);

        let hi = HeldItemChangeS { slot: 4 };
        assert_eq!(hi.encode(), vec![0x00, 0x04]);
        assert_eq!(dec(&hi.encode(), HeldItemChangeS::decode), hi);
        assert_eq!(ArmAnimation.encode(), Vec::<u8>::new());

        let ea = EntityAction {
            entity_id: 12,
            action: 3,
            jump_boost: 0,
        };
        assert_eq!(dec(&ea.encode(), EntityAction::decode), ea);

        let cw = ClickWindow {
            window_id: 0,
            slot: 5,
            mouse_button: 0,
            action: 1,
            mode: 0,
            item: Slot::empty(),
        };
        assert_eq!(dec(&cw.encode(), ClickWindow::decode), cw);

        let ct = ConfirmTransactionS {
            window_id: 1,
            action: 7,
            accepted: true,
        };
        let ctc = ConfirmTransactionC {
            window_id: 1,
            action: 7,
            accepted: true,
        };
        assert_eq!(ct.encode(), ctc.encode());

        let cs = ClientSettings {
            locale: "en_US".into(),
            view_distance: 8,
            chat_flags: 0,
            chat_colors: true,
            skin_parts: 0x7F,
        };
        assert_eq!(dec(&cs.encode(), ClientSettings::decode), cs);
        let cmd = ClientCommand { payload: 0 };
        assert_eq!(cmd.encode(), vec![0x00]);
        assert_eq!(dec(&cmd.encode(), ClientCommand::decode), cmd);
        let ka = KeepAlive { id: 123 };
        assert_eq!(dec(&ka.encode(), KeepAlive::decode), ka);
    }
}
