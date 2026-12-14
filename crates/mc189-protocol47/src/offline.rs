//! Offline-mode client (Agent C owns): status ping + login flow against
//! servers with online-mode=false. No encryption, no session-server calls.

use super::connection::{ConnState, Connection};
use super::packets::{
    Disconnect, Handshake, LoginStart, LoginSuccess, PingPong, SetCompression, StatusRequest,
    StatusResponse,
};
use super::varint::PacketReader;
use super::ProtoError;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub struct OfflineClient {
    pub conn: Connection<TcpStream>,
    pub username: String,
    pub uuid_string: Option<String>,
}

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const IO_TIMEOUT: Duration = Duration::from_secs(30);

fn resolve(host: &str, port: u16) -> Result<SocketAddr, ProtoError> {
    (host, port)
        .to_socket_addrs()
        .map_err(|e| ProtoError::Io(e.to_string()))?
        .next()
        .ok_or_else(|| ProtoError::Protocol(format!("cannot resolve {host}:{port}")))
}

fn connect_tcp(host: &str, port: u16) -> Result<TcpStream, ProtoError> {
    let addr = resolve(host, port)?;
    let stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
        .map_err(|e| ProtoError::Io(e.to_string()))?;
    stream
        .set_nodelay(true)
        .map_err(|e| ProtoError::Io(e.to_string()))?;
    stream
        .set_read_timeout(Some(IO_TIMEOUT))
        .map_err(|e| ProtoError::Io(e.to_string()))?;
    stream
        .set_write_timeout(Some(IO_TIMEOUT))
        .map_err(|e| ProtoError::Io(e.to_string()))?;
    Ok(stream)
}

fn next_packet<S: std::io::Read + std::io::Write>(
    conn: &mut Connection<S>,
) -> Result<(i32, Vec<u8>), ProtoError> {
    conn.poll()?
        .ok_or_else(|| ProtoError::Protocol("connection closed".to_string()))
}

impl OfflineClient {
    /// Connect + Handshake(next=Login) + LoginStart, then drive login
    /// packets (Set Compression / Login Success) through `poll`.
    pub fn connect_offline(host: &str, port: u16, username: &str) -> Result<Self, ProtoError> {
        let stream = connect_tcp(host, port)?;
        let mut conn = Connection::new(stream);
        conn.state = ConnState::Login;
        let handshake = Handshake {
            protocol: 47,
            host: host.to_string(),
            port,
            next_state: 2,
        };
        conn.send_packet(Handshake::ID, &handshake.encode())?;
        let login_start = LoginStart {
            username: username.to_string(),
        };
        conn.send_packet(LoginStart::ID, &login_start.encode())?;

        let mut client = Self {
            conn,
            username: username.to_string(),
            uuid_string: None,
        };
        // Bound the login loop: a peer streaming SetCompression forever
        // must not spin us indefinitely (socket timeouts also apply).
        for _ in 0..32 {
            let (id, payload) = next_packet(&mut client.conn)?;
            match id {
                3 => {
                    let sc = SetCompression::decode(&mut PacketReader::new(&payload))?;
                    client.conn.codec.set_threshold(sc.threshold);
                }
                2 => {
                    let success = LoginSuccess::decode(&mut PacketReader::new(&payload))?;
                    client.uuid_string = Some(success.uuid);
                    client.conn.state = ConnState::Play;
                    return Ok(client);
                }
                0 => {
                    let disc = Disconnect::decode(&mut PacketReader::new(&payload))?;
                    return Err(ProtoError::Protocol(disc.reason));
                }
                1 => {
                    return Err(ProtoError::Protocol(
                        "online-mode/encryption required".to_string(),
                    ));
                }
                other => {
                    return Err(ProtoError::UnexpectedPacket {
                        state: "login",
                        id: other,
                    });
                }
            }
        }
        Err(ProtoError::Protocol(
            "too many packets during login".to_string(),
        ))
    }

    pub fn set_timeouts(&self, read: Duration, write: Duration) -> Result<(), ProtoError> {
        self.conn
            .stream
            .set_read_timeout(Some(read))
            .map_err(|e| ProtoError::Io(e.to_string()))?;
        self.conn
            .stream
            .set_write_timeout(Some(write))
            .map_err(|e| ProtoError::Io(e.to_string()))?;
        Ok(())
    }
}

/// Status flow: Handshake(next=Status) + Request -> Response JSON String,
/// then Ping(i64) -> Pong(same i64). Returns (json, ping_millis_measured).
pub fn status_ping(host: &str, port: u16) -> Result<(String, i64), ProtoError> {
    let stream = connect_tcp(host, port)?;
    let mut conn = Connection::new(stream);
    conn.state = ConnState::Status;
    let handshake = Handshake {
        protocol: 47,
        host: host.to_string(),
        port,
        next_state: 1,
    };
    conn.send_packet(Handshake::ID, &handshake.encode())?;
    conn.send_packet(StatusRequest::ID, &StatusRequest.encode())?;

    let (id, payload) = next_packet(&mut conn)?;
    if id != StatusResponse::ID {
        return Err(ProtoError::UnexpectedPacket {
            state: "status",
            id,
        });
    }
    let response = StatusResponse::decode(&mut PacketReader::new(&payload))?;

    let ping_value = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let started = Instant::now();
    let ping = PingPong { value: ping_value };
    conn.send_packet(PingPong::ID, &ping.encode())?;

    let (id, payload) = next_packet(&mut conn)?;
    if id != PingPong::ID {
        return Err(ProtoError::UnexpectedPacket {
            state: "status",
            id,
        });
    }
    let pong = PingPong::decode(&mut PacketReader::new(&payload))?;
    if pong.value != ping_value {
        return Err(ProtoError::Protocol(format!(
            "pong mismatch: sent {ping_value}, got {}",
            pong.value
        )));
    }
    let elapsed_ms = started.elapsed().as_millis() as i64;
    Ok((response.json, elapsed_ms))
}

/// Offline UUID derivation (server-side rule, for tests/mocks):
/// MD5("OfflinePlayer:" + name) with version/variant bits, hyphenated.
pub fn offline_uuid_string(username: &str) -> String {
    use md5::Digest;
    let mut h = md5::Md5::new();
    h.update(b"OfflinePlayer:");
    h.update(username.as_bytes());
    let mut bytes = h.finalize().to_vec();
    bytes[6] = (bytes[6] & 0x0F) | 0x30;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framing::FrameCodec;
    use std::io::Write;
    use std::net::TcpListener;
    use std::thread;

    /// Spawn a one-client mock server on 127.0.0.1:0; `serve` drives it
    /// using the crate FrameCodec (Agent B framing). Returns the port and
    /// the server thread handle — tests MUST join it so server-side
    /// assertion failures surface instead of being swallowed (RMC review).
    fn mock_server<F>(serve: F) -> (u16, thread::JoinHandle<()>)
    where
        F: FnOnce(&mut FrameCodec, &mut TcpStream) + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_nodelay(true);
                let mut codec = FrameCodec::new();
                serve(&mut codec, &mut stream);
            }
        });
        (port, handle)
    }

    fn recv(codec: &mut FrameCodec, stream: &mut TcpStream) -> (i32, Vec<u8>) {
        codec.decode_packet(stream).expect("mock: decode_packet")
    }

    fn send(codec: &FrameCodec, stream: &mut TcpStream, id: i32, payload: &[u8]) {
        let frame = codec
            .encode_packet(id, payload)
            .expect("mock: encode_packet");
        stream.write_all(&frame).expect("mock: write");
        stream.flush().expect("mock: flush");
    }

    fn expect_handshake(codec: &mut FrameCodec, stream: &mut TcpStream, next: i32) {
        let (id, payload) = recv(codec, stream);
        assert_eq!(id, 0, "handshake id");
        let hs = Handshake::decode(&mut PacketReader::new(&payload)).unwrap();
        assert_eq!(hs.protocol, 47);
        assert_eq!(hs.next_state, next);
        assert_eq!(hs.host, "127.0.0.1");
    }

    fn expect_login_start(codec: &mut FrameCodec, stream: &mut TcpStream, username: &str) {
        let (id, payload) = recv(codec, stream);
        assert_eq!(id, 0, "login start id");
        let ls = LoginStart::decode(&mut PacketReader::new(&payload)).unwrap();
        assert_eq!(ls.username, username);
    }

    #[test]
    fn mock_status_ping_roundtrip() {
        let (port, server) = mock_server(|codec, stream| {
            expect_handshake(codec, stream, 1);
            let (id, payload) = recv(codec, stream);
            assert_eq!(id, 0, "status request id");
            assert!(payload.is_empty());
            let json = "{\"version\":{\"name\":\"1.8.9\",\"protocol\":47},\
                        \"players\":{\"max\":20,\"online\":0},\
                        \"description\":{\"text\":\"127.0.0.1 mock\"}}";
            let resp = StatusResponse {
                json: json.to_string(),
            };
            send(codec, stream, 0, &resp.encode());
            let (id, payload) = recv(codec, stream);
            assert_eq!(id, 1, "ping id");
            let ping = PingPong::decode(&mut PacketReader::new(&payload)).unwrap();
            assert!(ping.value > 0, "ping is millis since epoch");
            send(codec, stream, 1, &ping.encode());
        });
        let (json, elapsed_ms) = status_ping("127.0.0.1", port).expect("status_ping");
        assert!(json.contains("127.0.0.1"), "json: {json}");
        assert!(json.contains("47"), "json: {json}");
        assert!(json.contains("1.8.9"), "json: {json}");
        assert!(elapsed_ms >= 0);
        server.join().expect("mock server thread");
    }

    #[test]
    fn mock_offline_login_with_compression() {
        let (port, server) = mock_server(|codec, stream| {
            expect_handshake(codec, stream, 2);
            expect_login_start(codec, stream, "Steve");
            // Set Compression (256) uncompressed, then enable on our codec.
            let sc = SetCompression { threshold: 256 };
            send(codec, stream, 3, &sc.encode());
            codec.set_threshold(256);
            let success = LoginSuccess {
                uuid: offline_uuid_string("Steve"),
                username: "Steve".into(),
            };
            send(codec, stream, 2, &success.encode());
        });
        let client =
            OfflineClient::connect_offline("127.0.0.1", port, "Steve").expect("connect_offline");
        assert_eq!(client.conn.state, ConnState::Play);
        assert_eq!(
            client.uuid_string.as_deref(),
            Some(offline_uuid_string("Steve").as_str())
        );
        assert_eq!(client.username, "Steve");
        // set_timeouts is a real TcpStream setter pass-through.
        client
            .set_timeouts(Duration::from_secs(1), Duration::from_secs(2))
            .unwrap();
        server.join().expect("mock server thread");
    }

    #[test]
    fn mock_encryption_request_rejected() {
        let (port, server) = mock_server(|codec, stream| {
            expect_handshake(codec, stream, 2);
            expect_login_start(codec, stream, "Steve");
            // Encryption Request (login 0x01): payload ignored by client,
            // which keys solely off the packet id.
            send(codec, stream, 1, &[]);
        });
        let err = match OfflineClient::connect_offline("127.0.0.1", port, "Steve") {
            Ok(_) => panic!("online-mode server must be rejected"),
            Err(e) => e.to_string(),
        };
        assert!(
            err.contains("encryption"),
            "error should mention encryption, got: {err}"
        );
        server.join().expect("mock server thread");
    }

    #[test]
    fn mock_login_disconnect_reason() {
        let (port, server) = mock_server(|codec, stream| {
            expect_handshake(codec, stream, 2);
            expect_login_start(codec, stream, "Steve");
            let disc = Disconnect {
                reason: "banned: no Steve".into(),
            };
            send(codec, stream, 0, &disc.encode());
        });
        let err = match OfflineClient::connect_offline("127.0.0.1", port, "Steve") {
            Ok(_) => panic!("disconnect must be an error"),
            Err(e) => e.to_string(),
        };
        assert!(err.contains("banned: no Steve"), "got: {err}");
        server.join().expect("mock server thread");
    }
}
