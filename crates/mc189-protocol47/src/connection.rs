//! Connection state machine over a Read+Write stream (Agent B owns).

use super::framing::FrameCodec;
use super::ProtoError;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnState {
    Handshake,
    Status,
    Login,
    Play,
    Closed,
}

pub struct Connection<S: Read + Write> {
    pub stream: S,
    pub codec: FrameCodec,
    pub state: ConnState,
}

impl<S: Read + Write> Connection<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream,
            codec: FrameCodec::new(),
            state: ConnState::Handshake,
        }
    }

    pub fn set_state(&mut self, state: ConnState) {
        self.state = state;
    }

    pub fn send_packet(&mut self, id: i32, payload: &[u8]) -> Result<(), ProtoError> {
        let frame = self.codec.encode_packet(id, payload)?;
        self.stream.write_all(&frame)?;
        // TcpStream::flush is a no-op, but call it anyway so buffered
        // streams get the same contract.
        self.stream.flush()?;
        Ok(())
    }

    /// Read/decode exactly one packet (blocks until a full frame arrives
    /// or the stream errors/EOF). Callers set socket timeouts.
    ///
    /// A clean EOF at a frame boundary returns `Ok(None)` and moves the
    /// connection to `Closed`; an EOF in the middle of a frame is an
    /// error and leaves the state untouched.
    pub fn poll(&mut self) -> Result<Option<(i32, Vec<u8>)>, ProtoError> {
        if self.state == ConnState::Closed {
            return Ok(None);
        }
        match self.codec.decode_packet_opt(&mut self.stream) {
            Ok(Some(packet)) => Ok(Some(packet)),
            Ok(None) => {
                self.state = ConnState::Closed;
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }
}

impl Connection<TcpStream> {
    /// Resolve `host`, connect with `timeout`, disable Nagle, and apply
    /// 30s read/write timeouts. See the free [`connect_tcp`] function.
    pub fn connect_tcp(
        host: &str,
        port: u16,
        timeout: Duration,
    ) -> Result<Connection<TcpStream>, ProtoError> {
        connect_tcp(host, port, timeout)
    }
}

/// Resolve `host` (first address), connect with `timeout`, set
/// `TCP_NODELAY`, and apply 30s read/write timeout defaults.
pub fn connect_tcp(
    host: &str,
    port: u16,
    timeout: Duration,
) -> Result<Connection<TcpStream>, ProtoError> {
    let addr = (host, port)
        .to_socket_addrs()
        .map_err(|e| ProtoError::Io(e.to_string()))?
        .next()
        .ok_or_else(|| ProtoError::Io(format!("could not resolve {host}:{port}")))?;

    let stream = TcpStream::connect_timeout(&addr, timeout)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    Ok(Connection::new(stream))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::varint::encode_varint;
    use std::net::TcpListener;

    #[test]
    fn loopback_send_poll_with_set_compression_transition() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();

        let mut client =
            Connection::connect_tcp("127.0.0.1", port, Duration::from_secs(5)).unwrap();
        let (server_stream, _) = listener.accept().unwrap();
        let mut server = Connection::new(server_stream);
        server.set_state(ConnState::Play);
        assert_eq!(server.state, ConnState::Play);

        // Before the transition: plain framing only.
        client.send_packet(0x01, b"first").unwrap();
        assert_eq!(server.poll().unwrap(), Some((0x01, b"first".to_vec())));

        // The Set Compression packet (play 0x46) itself is still sent
        // under the old threshold; both sides apply it afterwards.
        let compression_payload = encode_varint(256);
        client.send_packet(0x46, &compression_payload).unwrap();
        assert_eq!(server.poll().unwrap(), Some((0x46, compression_payload)));
        client.codec.set_threshold(256);
        server.codec.set_threshold(256);

        // After the transition: a large packet goes zlib-compressed,
        // a small packet goes raw with DataLength=0 inside the stream.
        let large_payload = vec![b'x'; 1000];
        client.send_packet(0x21, &large_payload).unwrap();
        assert_eq!(server.poll().unwrap(), Some((0x21, large_payload)));

        client.send_packet(0x00, b"tiny").unwrap();
        assert_eq!(server.poll().unwrap(), Some((0x00, b"tiny".to_vec())));

        // Clean EOF at a frame boundary: Ok(None) and Closed.
        drop(client);
        assert_eq!(server.poll(), Ok(None));
        assert_eq!(server.state, ConnState::Closed);
        assert_eq!(server.poll(), Ok(None));
    }

    #[test]
    fn mid_frame_eof_is_error_not_close() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let mut raw = TcpStream::connect(addr).unwrap();
        // A lone continuation byte: EOF mid frame-length VarInt.
        raw.write_all(&[0x80]).unwrap();
        raw.flush().unwrap();
        drop(raw);

        let (stream, _) = listener.accept().unwrap();
        let mut conn = Connection::new(stream);
        assert_eq!(conn.poll(), Err(ProtoError::Truncated));
        assert_eq!(conn.state, ConnState::Handshake);
    }

    #[test]
    fn connect_tcp_to_closed_port_fails() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);

        let result = Connection::connect_tcp("127.0.0.1", port, Duration::from_secs(2));
        match result {
            Err(ProtoError::Io(_)) => {}
            Err(other) => panic!("expected io error, got {other:?}"),
            Ok(_) => panic!("expected io error, got a connection"),
        }
    }
}
