//! Strangers at the side services, over real sockets (Phase 8 Task 34, R-PROTO-7): request heads,
//! WebSocket frames and Socket.IO packets no client sends. Every service goes on serving the next
//! client, an oversized message costs nobody any memory, and one socket cannot drown the others' chat.

use std::net::SocketAddr;

use futures::SinkExt;
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{RngAlgorithm, TestRng, TestRunner};
use ro_social::MAX_MESSAGE_BYTES;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;

use super::support::{
    QUIET, Running, SioClient, TestCert, WAIT, http_get, open, raw_upgrade, start, wait_for_log,
};
use super::{AUCTION, CLAN, GAME_EVENTS};

const CHAT: &str = "chat.riseonlineworld.com";
const SUBEVENT: &str = "subevent.riseonlineworld.com";
const TARGET: &[u8] = b"/socket.io/?EIO=4&transport=websocket";

/// One service: its address, host and certificate.
type Door<'a> = (SocketAddr, &'static str, Option<&'a TestCert>);

/// Every service, chat and auction apart.
fn doors(server: &Running) -> [Door<'_>; 5] {
    let cert = Some(&server.cert);
    [
        (server.chat_auction, CHAT, cert),
        (server.chat_auction, AUCTION, cert),
        (server.clan, CLAN, cert),
        (server.subevent, SUBEVENT, cert),
        (server.game_events, GAME_EVENTS, None),
    ]
}

fn runner() -> TestRunner {
    TestRunner::new_with_rng(
        ProptestConfig {
            failure_persistence: None,
            ..ProptestConfig::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    )
}

/// The service still takes an ordinary client.
async fn assert_serves((addr, host, cert): Door<'_>) {
    assert!(
        SioClient::try_connect(addr, host, cert, "").await.is_some(),
        "{host} serves nobody any more"
    );
}

/// Sends `messages` over a fresh, upgraded WebSocket; the server may close it at any of them.
async fn send_all((addr, host, cert): Door<'_>, messages: Vec<Message>) {
    let (status, io) = raw_upgrade(addr, host, cert, TARGET).await;
    assert!(status.contains("101"), "{host}: {status}");
    let mut ws = WebSocketStream::from_raw_socket(io, Role::Client, None).await;
    for message in messages {
        if ws.send(message).await.is_err() {
            break;
        }
    }
    let _ = ws.close(None).await;
}

/// Packets no client sends, each on a connection of its own.
fn nasty_packets() -> Vec<Vec<Message>> {
    let text = |text: &str| Message::text(text.to_owned());
    let mut cases: Vec<Vec<Message>> = [
        // Engine.IO: no packet, unknown types, a server's packets, an upgrade nobody asked for.
        "",
        "9",
        "0",
        "1",
        "2",
        "3",
        "5",
        "6",
        "2probe",
        "3probe",
        "b",
        "bAAAA",
        "\u{e9}",
        // Socket.IO without a connect.
        "4",
        "49",
        "42",
        "42[]",
        "42[1]",
        "42{}",
        "42[\"x\"",
        "41",
        "43",
        "431[]",
        "44",
        "45",
        "451-",
        // Namespaces: unknown, unfinished, not ASCII.
        "40/",
        "40/nobody,",
        "40/\u{e9}",
        "42/nobody,[\"x\"]",
        // Attachments: more than a number holds, never sent.
        "4599999999999999999999999-[\"x\"]",
        "451-[\"x\",{\"_placeholder\":true,\"num\":0}]",
        "450-[\"x\"]",
    ]
    .iter()
    .map(|packet| vec![text(packet)])
    .collect();
    // After the connect.
    let deep = format!("42[\"message\",{}1{}]", "[".repeat(5000), "]".repeat(5000));
    let keys: Vec<String> = (0..1000).map(|n| format!("\"k{n}\":{n}")).collect();
    let wide = format!("42[\"message\",{{{}}}]", keys.join(","));
    for packet in [
        deep.as_str(),
        wide.as_str(),
        "42[\"\"]",
        "42[\"\u{1b}[31m\\n\\u0000\",null]",
        "42[\"chatMessage\",[]]",
        "42[\"chatMessage\",{\"Message\":1e999}]",
        "42[\"chatMessage\",{\"Message\":\"\\ud800\"}]",
        "42[\"get-server\",\"x\"]",
        "42[\"LuckyDraw_Open\",{\"success\":false,\"sessionId\":[]}]",
        "42999999999999999999999[\"x\"]",
        "431[\"nobody asked\"]",
    ] {
        cases.push(vec![text("40"), text(packet), text("42[\"after\"]")]);
    }
    // Connect, leave and connect again, many times.
    cases.push((0..50).flat_map(|_| [text("40"), text("41")]).collect());
    cases.push((0..200).map(|_| text("40")).collect());
    cases.push((0..200).map(|n| text(&format!("40/n{n},"))).collect());
    cases.push(vec![text("40"), Message::binary(vec![0u8; 100])]);
    cases
}

#[tokio::test]
async fn the_side_services_survive_nasty_packets() {
    let server = start().await;
    let cases = nasty_packets();
    assert!(cases.len() >= 40, "vacuum: {}", cases.len());
    for door in doors(&server) {
        for case in &cases {
            send_all(door, case.clone()).await;
        }
        assert_serves(door).await;
    }
}

#[tokio::test]
async fn the_side_services_survive_generated_packets() {
    const CASES: usize = 60;
    let server = start().await;
    let message = prop_oneof![
        1 => prop::collection::vec(any::<u8>(), 0..200).prop_map(Message::binary),
        2 => ".{0,60}".prop_map(Message::text),
        // Near a packet: type digits, then anything.
        4 => "4[0-6]?[0-9]{0,3}-?(/[a-z]{0,4},)?[0-9]{0,2}[\\[{]?.{0,40}[\\]}]?"
            .prop_map(Message::text),
    ];
    let strategy = prop::collection::vec(message, 1..8);
    let mut runner = runner();
    for door in doors(&server) {
        for _ in 0..CASES {
            let mut messages = strategy.new_tree(&mut runner).unwrap().current();
            messages.insert(0, Message::text("40"));
            send_all(door, messages).await;
        }
        assert_serves(door).await;
    }
}

#[tokio::test]
async fn the_side_services_survive_hostile_request_heads() {
    let server = start().await;
    let line = "GET / HTTP/1.1\r\n";
    let many: String = (0..500).map(|n| format!("h{n}: x\r\n")).collect();
    let mut heads: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"\r\n\r\n".to_vec(),
        b"G".to_vec(),
        b"GET".to_vec(),
        b"GET / HTTP/9.9\r\n\r\n".to_vec(),
        b"get / http/1.1\r\n\r\n".to_vec(),
        // A line that never ends, and one longer than the server reads ahead.
        vec![b'G'; 40 * 1024],
        [b"GET /".as_slice(), &[b'{'; 20 * 1024], b" HTTP/1.1\r\n\r\n"].concat(),
        [b"GET /?".as_slice(), &b"&".repeat(10_000), b" HTTP/1.1\r\n\r\n"].concat(),
        [b"GET /".as_slice(), &[0xff, 0x00, 0x7f], b" HTTP/1.1\r\n\r\n"].concat(),
        format!("{line}{many}\r\n").into_bytes(),
        format!("{line}h: {}\r\n\r\n", "x".repeat(600 * 1024)).into_bytes(),
        format!("{line}Content-Length: 99999999999999999999999\r\n\r\n").into_bytes(),
        format!("{line}Content-Length: 5\r\nContent-Length: 6\r\n\r\nhello").into_bytes(),
        b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffffff\r\n".to_vec(),
        // An upgrade without its key, with a short one, of another version, of another transport.
        format!("GET {} HTTP/1.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n", "/socket.io/?EIO=4&transport=websocket").into_bytes(),
        b"GET /socket.io/?EIO=4&transport=websocket HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 1\r\nSec-WebSocket-Key: x\r\n\r\n".to_vec(),
        b"GET /socket.io/?EIO=99&transport=websocket HTTP/1.1\r\nHost: x\r\n\r\n".to_vec(),
        b"GET /socket.io/?EIO=4&transport=polling HTTP/1.1\r\nHost: x\r\n\r\n".to_vec(),
        b"POST /socket.io/?EIO=4&transport=websocket&sid=nobody HTTP/1.1\r\nHost: x\r\nContent-Length: 2\r\n\r\n40".to_vec(),
        b"GET /socket.io/ HTTP/1.1\r\nHost: x\r\n\r\n".to_vec(),
    ];
    let mut runner = runner();
    let random = prop::collection::vec(any::<u8>(), 0..400);
    heads.extend((0..60).map(|_| random.new_tree(&mut runner).unwrap().current()));
    assert!(heads.len() >= 80, "vacuum: {}", heads.len());
    for (addr, host, cert) in doors(&server) {
        for head in &heads {
            let mut io = open(addr, host, cert).await.unwrap();
            // The server may answer and close before it has read everything.
            let _ = io.write_all(head).await;
            let _ = io.shutdown().await;
            let mut answer = Vec::new();
            let _ = tokio::time::timeout(WAIT, io.read_to_end(&mut answer))
                .await
                .unwrap_or_else(|_| {
                    let start = head.get(..40).unwrap_or(head);
                    panic!("{host} holds the connection: {start:?}")
                });
        }
        assert_serves((addr, host, cert)).await;
    }
    let (status, _) = http_get(server.game_events, GAME_EVENTS, None, "/").await;
    assert!(status.contains("200"), "{status}");
}

/// A text frame of `len` bytes that is an event of the game events service, which ignores it.
fn event_of(len: usize) -> String {
    let (start, end) = ("42[\"x\",\"", "\"]");
    format!("{start}{}{end}", "a".repeat(len - start.len() - end.len()))
}

#[tokio::test]
async fn a_message_above_the_limit_closes_its_connection() {
    let server = start().await;
    let connect = || SioClient::connect(server.game_events, GAME_EVENTS, None, "");
    let mut largest = connect().await;
    largest.send_raw(&event_of(MAX_MESSAGE_BYTES)).await;
    assert!(
        !largest.closed_within(QUIET).await,
        "a message of the limit is taken"
    );
    let mut larger = connect().await;
    larger.send_raw(&event_of(MAX_MESSAGE_BYTES + 1)).await;
    assert!(larger.closed_within(WAIT).await, "one byte more is not");
}

/// The length a frame's header claims is refused at once: the server neither waits for the bytes nor
/// makes room for them.
#[tokio::test]
async fn a_frame_that_claims_a_large_length_closes_its_connection() {
    let server = start().await;
    for (addr, host, cert) in doors(&server) {
        for claimed in [
            MAX_MESSAGE_BYTES as u64 + 1,
            1 << 24,
            1 << 40,
            u64::MAX >> 1,
        ] {
            let (status, mut io) = raw_upgrade(addr, host, cert, TARGET).await;
            assert!(status.contains("101"), "{host}: {status}");
            // A final text frame, masked, with a 64-bit length; then its mask and nothing more.
            let mut header = vec![0x81, 0x80 | 127];
            header.extend_from_slice(&claimed.to_be_bytes());
            header.extend_from_slice(&[0; 4]);
            io.write_all(&header).await.unwrap();
            let mut rest = Vec::new();
            let _ = tokio::time::timeout(WAIT, io.read_to_end(&mut rest))
                .await
                .unwrap_or_else(|_| panic!("{host} waits for {claimed} bytes"));
        }
    }
}

/// A message in many small frames is bounded like one in a single frame.
#[tokio::test]
async fn a_message_of_endless_fragments_closes_its_connection() {
    let server = start().await;
    let (_, mut io) = raw_upgrade(server.game_events, GAME_EVENTS, None, TARGET).await;
    // The first fragment opens a text message, none of the others ends it; the mask is zero.
    let fragment = |opcode: u8| {
        let mut frame = vec![opcode, 0x80 | 100];
        frame.extend_from_slice(&[0; 4]);
        frame.extend_from_slice(&[b'4'; 100]);
        frame
    };
    let mut wire = fragment(0x01);
    for _ in 0..2 * MAX_MESSAGE_BYTES / 100 {
        wire.extend(fragment(0x00));
    }
    let _ = io.write_all(&wire).await;
    let mut rest = Vec::new();
    let _ = tokio::time::timeout(WAIT, io.read_to_end(&mut rest))
        .await
        .expect("the endless message is still collected");
}

#[tokio::test]
async fn a_packet_that_announces_attachments_closes_its_connection() {
    let server = start().await;
    let mut client = SioClient::connect(server.game_events, GAME_EVENTS, None, "").await;
    client
        .send_raw("451-[\"x\",{\"_placeholder\":true,\"num\":0}]")
        .await;
    assert!(client.closed_within(WAIT).await);
}

/// The chat task's queue is every player's: a socket that never says who it is gets its own rate in
/// front of it.
#[tokio::test]
async fn a_flood_of_an_unbound_chat_socket_stops_before_the_queue() {
    let server = start().await;
    let mut stranger = SioClient::connect(server.chat_auction, CHAT, Some(&server.cert), "").await;
    for _ in 0..500 {
        stranger
            .emit("chatMessage", json!({"Message": "x", "MessageType": 1}))
            .await;
    }
    wait_for_log(&["kind=\"flood\"", "client events over the intake rate"]).await;
}
