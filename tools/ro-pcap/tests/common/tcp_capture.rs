//! A synthetic zone TCP capture: a client stream and a server stream that open as a zone
//! connection does (catalog `tcp.cipher.start`): the client's plain 0x79, the server's nonce
//! frame, then the first encrypted records, the client's login request and the server's answer.
//! Every record is in a TCP segment of its own, so the capture frame of a record is the number
//! `Zone::s2c` / `Zone::c2s` returned. Every value is invented for the tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

use bytes::BytesMut;
use ro_net_tcp::{
    CipherKey, Frame, FrameCodec, FrameType, Nonce, SessionCipher, nonce_frame, wrap_compressed,
};
use ro_protocol::TcpMessage;
use ro_protocol::tcp::{LoginPush, LoginRequest, LoginResult};
use ro_protocol::text::AnsiString;
use tokio_util::codec::Encoder;

/// The capture frames of the handshake of [`Zone::new`]: the client's plain 0x79, the nonce
/// frame, the login request and its answer.
pub const PUSH_FRAME: u64 = 1;
pub const NONCE_FRAME: u64 = 2;
pub const LOGIN_REQUEST_FRAME: u64 = 3;
pub const LOGIN_RESULT_FRAME: u64 = 4;
/// The records of that handshake (the nonce frame is no record), and how many are the client's.
pub const HANDSHAKE_RECORDS: usize = 3;
pub const HANDSHAKE_CLIENT_RECORDS: usize = 2;

fn encoded(message: TcpMessage) -> Vec<u8> {
    let mut bytes = Vec::new();
    message.encode(&mut bytes).unwrap();
    bytes
}

const SERVER: [u8; 4] = [203, 0, 113, 7];
const CLIENT: [u8; 4] = [198, 51, 100, 9];
const CLIENT_PORT: u16 = 53_613;
const SHB: u32 = 0x0a0d_0d0a;
const IDB: u32 = 1;
const EPB: u32 = 6;
const LINK_RAW: u16 = 101;
/// First sequence number of each direction.
const ISN: u32 = 1_000;

fn block(kind: u32, body: &[u8]) -> Vec<u8> {
    let mut body = body.to_vec();
    while !body.len().is_multiple_of(4) {
        body.push(0);
    }
    let len = u32::try_from(12 + body.len()).unwrap();
    let mut out = kind.to_le_bytes().to_vec();
    out.extend(len.to_le_bytes());
    out.extend(&body);
    out.extend(len.to_le_bytes());
    out
}

fn header() -> Vec<u8> {
    let mut shb = 0x1a2b_3c4d_u32.to_le_bytes().to_vec();
    shb.extend([1, 0, 0, 0]);
    shb.extend((-1i64).to_le_bytes());
    let mut file = block(SHB, &shb);
    let mut idb = LINK_RAW.to_le_bytes().to_vec();
    idb.extend([0, 0, 0, 0, 0, 0]);
    file.extend(block(IDB, &idb));
    file
}

fn tcp_packet(src: ([u8; 4], u16), dst: ([u8; 4], u16), seq: u32, payload: &[u8]) -> Vec<u8> {
    let total = u16::try_from(40 + payload.len()).unwrap();
    let mut ip = vec![0x45, 0];
    ip.extend(total.to_be_bytes());
    ip.extend([0, 0, 0, 0, 64, 6, 0, 0]);
    ip.extend(src.0);
    ip.extend(dst.0);
    ip.extend(src.1.to_be_bytes());
    ip.extend(dst.1.to_be_bytes());
    ip.extend(seq.to_be_bytes());
    ip.extend(0u32.to_be_bytes());
    ip.extend([0x50, 0x18, 0xff, 0xff, 0, 0, 0, 0]);
    ip.extend(payload);
    let mut body = 0u32.to_le_bytes().to_vec();
    body.extend(0u32.to_le_bytes());
    body.extend(1u32.to_le_bytes());
    let n = u32::try_from(ip.len()).unwrap();
    body.extend(n.to_le_bytes());
    body.extend(n.to_le_bytes());
    body.extend(&ip);
    block(EPB, &body)
}

fn wire(frame: Frame) -> Vec<u8> {
    let mut out = BytesMut::new();
    FrameCodec::new(u16::MAX).encode(frame, &mut out).unwrap();
    out.to_vec()
}

/// A zone connection being recorded.
pub struct Zone {
    file: Vec<u8>,
    frame: u64,
    server_port: u16,
    s2c_seq: u32,
    c2s_seq: u32,
    cipher: SessionCipher,
}

impl Zone {
    /// A zone connection after its handshake: the client's plain 0x79 (capture frame 1), the
    /// nonce frame (2), the encrypted login request (3) and the server's answer (4).
    pub fn new(server_port: u16) -> Self {
        let mut zone = Self::without_login(server_port);
        let request = zone.c2s(&encoded(TcpMessage::LoginRequest(LoginRequest {
            login_request_kv: b"invented".to_vec(),
            cipher_trailer: [0; 4],
            login_tail: Vec::new(),
        })));
        let result = zone.s2c(&encoded(TcpMessage::LoginResult(LoginResult {
            result_code: 1,
            session_guid: AnsiString::from_ascii("invented-guid").unwrap(),
        })));
        assert_eq!((request, result), (LOGIN_REQUEST_FRAME, LOGIN_RESULT_FRAME));
        zone
    }

    /// A connection that begins as a zone connection does (the client's plain 0x79, then the
    /// nonce frame) but has not logged in: what follows is whatever the test sends.
    pub fn without_login(server_port: u16) -> Self {
        let nonce = Nonce::from_bytes(*b"TESTNONC");
        let mut zone = Self {
            file: header(),
            frame: 0,
            server_port,
            s2c_seq: ISN,
            c2s_seq: ISN,
            cipher: SessionCipher::new(&CipherKey::from_facts(), &nonce),
        };
        // Before the nonce frame the client has no cipher: its 0x79 is a plain cipher-type frame.
        let push = wire(Frame {
            frame_type: FrameType::Cipher,
            payload: encoded(TcpMessage::LoginPush(LoginPush {})).into(),
        });
        let nonce_wire = wire(nonce_frame(&nonce));
        assert_eq!(zone.push_c2s(&push), PUSH_FRAME);
        assert_eq!(zone.push_s2c(&nonce_wire), NONCE_FRAME);
        zone
    }

    fn push_s2c(&mut self, bytes: &[u8]) -> u64 {
        self.file.extend(tcp_packet(
            (SERVER, self.server_port),
            (CLIENT, CLIENT_PORT),
            self.s2c_seq,
            bytes,
        ));
        self.s2c_seq = self
            .s2c_seq
            .wrapping_add(u32::try_from(bytes.len()).unwrap());
        self.frame += 1;
        self.frame
    }

    fn push_c2s(&mut self, bytes: &[u8]) -> u64 {
        self.file.extend(tcp_packet(
            (CLIENT, CLIENT_PORT),
            (SERVER, self.server_port),
            self.c2s_seq,
            bytes,
        ));
        self.c2s_seq = self
            .c2s_seq
            .wrapping_add(u32::try_from(bytes.len()).unwrap());
        self.frame += 1;
        self.frame
    }

    fn encrypted(&self, plain: &[u8]) -> Frame {
        let mut payload = plain.to_vec();
        self.cipher.apply(&mut payload);
        Frame {
            frame_type: FrameType::Cipher,
            payload: payload.into(),
        }
    }

    /// One s2c record in its own segment; returns the capture frame.
    pub fn s2c(&mut self, record: &[u8]) -> u64 {
        let bytes = wire(self.encrypted(record));
        self.push_s2c(&bytes)
    }

    /// One s2c record in a compression envelope.
    pub fn s2c_enveloped(&mut self, record: &[u8]) -> u64 {
        let bytes = wire(wrap_compressed(record).unwrap());
        self.push_s2c(&bytes)
    }

    /// One c2s record in its own segment.
    pub fn c2s(&mut self, record: &[u8]) -> u64 {
        let bytes = wire(self.encrypted(record));
        self.push_c2s(&bytes)
    }

    /// Two s2c records in one segment (one capture frame completes both).
    pub fn s2c_pair(&mut self, first: &[u8], second: &[u8]) -> u64 {
        let mut bytes = wire(self.encrypted(first));
        bytes.extend(wire(self.encrypted(second)));
        self.push_s2c(&bytes)
    }

    /// One s2c record cut in two segments; the second one completes it.
    pub fn s2c_split(&mut self, record: &[u8]) -> u64 {
        let bytes = wire(self.encrypted(record));
        let (head, tail) = bytes.split_at(bytes.len() / 2);
        self.push_s2c(head);
        self.push_s2c(tail)
    }

    /// The pcapng file.
    pub fn finish(self) -> Vec<u8> {
        self.file
    }
}
