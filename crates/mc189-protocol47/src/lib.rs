//! Protocol 47 (Minecraft 1.8.9) wire client.
//!
//! Wire-pure crate (chief-architect freeze): only `mc189-core` (BlockPos
//! packing) and `mc189-nbt` (Slot NBT raw spans) are depended on. Chunk
//! sections / slots stay raw here; conversion to world/sim types is game
//! glue. Offline-mode servers are the v1 target; online auth/encryption
//! is deferred and documented in PROTOCOL.md — never fabricated.

pub mod connection;
pub mod framing;
pub mod offline;
pub mod packets;
pub mod types;
pub mod varint;

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtoError {
    Io(String),
    Truncated,
    InvalidVarint,
    InvalidLength(i32),
    FrameTooLarge(usize),
    DecompressedTooLarge(usize),
    InvalidUtf8,
    /// Packet id not expected in the current connection state.
    UnexpectedPacket {
        state: &'static str,
        id: i32,
    },
    Protocol(String),
    NotImplemented(&'static str),
}

impl fmt::Display for ProtoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtoError::Io(m) => write!(f, "io error: {m}"),
            ProtoError::Truncated => write!(f, "truncated packet data"),
            ProtoError::InvalidVarint => write!(f, "invalid/overlong varint"),
            ProtoError::InvalidLength(n) => write!(f, "invalid length {n}"),
            ProtoError::FrameTooLarge(n) => write!(f, "frame too large: {n} bytes"),
            ProtoError::DecompressedTooLarge(n) => {
                write!(f, "decompressed packet too large: {n} bytes")
            }
            ProtoError::InvalidUtf8 => write!(f, "invalid UTF-8 string"),
            ProtoError::UnexpectedPacket { state, id } => {
                write!(f, "unexpected packet 0x{id:02x} in state {state}")
            }
            ProtoError::Protocol(m) => write!(f, "protocol error: {m}"),
            ProtoError::NotImplemented(what) => write!(f, "not implemented yet: {what}"),
        }
    }
}
impl std::error::Error for ProtoError {}

impl From<std::io::Error> for ProtoError {
    fn from(e: std::io::Error) -> Self {
        ProtoError::Io(e.to_string())
    }
}

pub use connection::{ConnState, Connection};
pub use framing::FrameCodec;
pub use offline::{offline_uuid_string, status_ping, OfflineClient};
pub use types::{MetadataEntry, MetadataValue, Slot};
pub use varint::{PacketReader, PacketWriter};
