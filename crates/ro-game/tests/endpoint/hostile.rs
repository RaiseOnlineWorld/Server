//! Strangers at a zone endpoint, over real sockets (Phase 8 Task 34, R-PROTO-7): whatever they send
//! before the login, the endpoint goes on serving the next client, nothing reaches the instance and no
//! connection or link stays behind. What each layer does with the bytes is tested where the layer is
//! (`ro-net-tcp::hostile`, `ro-net-ue::hostile`); here it is the endpoint's own tasks that must live,
//! because the end of one of them stops the whole server (`ro-server/src/tasks.rs`).

use super::*;
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{RngAlgorithm, TestRng, TestRunner};

/// Strangers per test: each is a real connection or a batch of datagrams.
const STRANGERS: usize = 200;

/// Generates with a fixed seed.
fn runner() -> TestRunner {
    TestRunner::new_with_rng(
        ProptestConfig {
            failure_persistence: None,
            ..ProptestConfig::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    )
}

/// First bytes of a connection, and payloads of frames after the nonce.
fn stranger() -> impl Strategy<Value = (bool, Vec<u8>)> {
    prop_oneof![
        1 => prop::collection::vec(any::<u8>(), 0..300).prop_map(|bytes| (false, bytes)),
        1 => prop::collection::vec(any::<u8>(), 0..40).prop_map(|bytes| {
            // A start marker first, so that the length is read.
            (false, [&[0x74, 0x19][..], &bytes].concat())
        }),
        2 => prop::collection::vec(any::<u8>(), 0..300).prop_map(|bytes| (true, bytes)),
        // A login whose text is anything.
        2 => prop::collection::vec(any::<u8>(), 4..300).prop_map(|bytes| {
            (true, [&[0x01][..], &bytes].concat())
        }),
    ]
}

/// Reads until the server closes the connection.
async fn until_closed(io: &mut TcpStream) {
    let mut rest = Vec::new();
    // A reset is a close too.
    let _ = tokio::time::timeout(WAIT, io.read_to_end(&mut rest))
        .await
        .expect("the server closes the stranger's connection");
}

#[tokio::test]
async fn zone_tcp_before_the_login_survives_hostile_input() {
    let mut f = fixture().await;
    let (account, character, _key) = f.selected("Ali").await;
    let (addr, metrics) = start_tcp(&f);
    let strategy = stranger();
    let mut runner = runner();
    let mut after_nonce = 0;
    for _ in 0..STRANGERS {
        let (has_nonce, bytes) = strategy.new_tree(&mut runner).unwrap().current();
        if has_nonce {
            after_nonce += 1;
            let mut client = TcpClient::connect(addr).await;
            let mut payload = bytes;
            client.cipher.apply(&mut payload);
            let mut wire = BytesMut::new();
            let frame = Frame {
                frame_type: FrameType::Cipher,
                payload: Bytes::from(payload),
            };
            client.codec.encode(frame, &mut wire).unwrap();
            let _ = client.io.write_all(&wire).await;
            until_closed(&mut client.io).await;
        } else {
            let mut io = TcpStream::connect(addr).await.unwrap();
            let _ = io.write_all(&bytes).await;
            let _ = io.shutdown().await;
            until_closed(&mut io).await;
        }
    }
    assert!(
        (50..STRANGERS).contains(&after_nonce),
        "vacuum: {after_nonce} after the nonce"
    );
    f.assert_no_input();
    // None of them is still held, and the next client is answered.
    wait_for_sample(&metrics, "ro_zone_tcp_connections", &[], 0.0).await;
    let mut client = TcpClient::connect(addr).await;
    client
        .send(&login(
            account.id.0,
            character,
            &account.login_name,
            "00112233445566778899aabbccddeeff",
        ))
        .await;
    assert_refused_and_closed(&mut client).await;
}

/// A login string of thousands of options is refused by their number, not worked through.
#[tokio::test]
async fn a_login_of_endless_options_is_refused() {
    let mut f = fixture().await;
    let (addr, _metrics) = start_tcp(&f);
    let mut client = TcpClient::connect(addr).await;
    let options: String = (0..400).map(|n| format!("?o{n}=1")).collect();
    client
        .send(&TcpMessage::LoginRequest(LoginRequest {
            login_request_kv: options.into_bytes(),
            cipher_trailer: [0; 4],
            login_tail: Vec::new(),
        }))
        .await;
    assert_refused_and_closed(&mut client).await;
    f.assert_no_input();
}

/// The endpoint answers a new client's InitialPacket.
async fn assert_serves(server: SocketAddr) {
    let client = UdpClient::new(server).await;
    client
        .send(&handshake_datagram(&client_packet(
            EHandshakePacketType::InitialPacket,
        )))
        .await;
    let challenge = client.recv_handshake().await;
    assert_eq!(challenge.packet_type, EHandshakePacketType::Challenge);
}

#[tokio::test]
async fn zone_udp_before_the_join_survives_hostile_input() {
    let mut f = fixture().await;
    let (server, metrics) = start_udp(&f);
    let mut runner = runner();
    // Without a link. A batch is small enough for the socket's buffer, and the honest client after it
    // waits until the endpoint has read it.
    let datagrams = prop::collection::vec(
        prop_oneof![
            4 => prop::collection::vec(any::<u8>(), 0..200),
            // Above the largest datagram (1,024 bytes).
            1 => prop::collection::vec(any::<u8>(), 1000..1400),
        ],
        16..17,
    );
    for _ in 0..STRANGERS / 4 {
        let stranger = UdpClient::new(server).await;
        for datagram in datagrams.new_tree(&mut runner).unwrap().current() {
            stranger.send(&datagram).await;
        }
        assert_serves(server).await;
    }
    // With a link that never says what its login needs.
    let tail = prop::collection::vec(any::<u8>(), 0..300);
    for n in 0..STRANGERS / 4 {
        let mut stranger = UdpClient::new(server).await;
        stranger.handshake().await;
        match n % 4 {
            // A login before the Hello.
            0 => {
                stranger
                    .send_control(&nmt_login("nobody", AccountId(1)))
                    .await
            }
            // A login of endless options.
            1 => {
                stranger.send_control(&hello()).await;
                let _challenge = stranger.recv_control().await;
                let options: String = (0..100).map(|n| format!("?o{n}=1")).collect();
                stranger
                    .send_control(&nmt_login(&options, AccountId(1)))
                    .await;
            }
            // A GuidHash nobody has.
            2 => {
                stranger.send_control(&hello()).await;
                let _challenge = stranger.recv_control().await;
                stranger
                    .send_control(&nmt_login("nobody", AccountId(1)))
                    .await;
            }
            // Random bits instead of a packet, of the right client id or not.
            _ => {
                let mut bytes = tail.new_tree(&mut runner).unwrap().current();
                bytes.push(1);
                stranger.send(&bytes).await;
                stranger
                    .send_control(&nmt_login("nobody", AccountId(1)))
                    .await;
            }
        }
        assert_serves(server).await;
    }
    f.assert_no_input();
    // Every link was closed.
    wait_for_sample(&metrics, "ro_zone_udp_links", &["stage=\"login\""], 0.0).await;
    wait_for_attached_links(&metrics, 0.0).await;
}
