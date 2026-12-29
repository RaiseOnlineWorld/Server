//! The limits of the zone endpoints (Phase 8 Task 4): a flood hurts only whoever sends it. Each client
//! address of the loopback network counts as an address of its own here ([`Sources::counting_loopback`]);
//! in production loopback is not limited.

use super::*;
use ro_game::world::{ClaimedIdentity, WorldError};
use ro_game::zone::{UdpConnector, UdpInboundLimit};
use ro_net_ue::{Bits, InitialSequences, RefusedBunch, UeConnection, WireBunch};
use std::num::NonZeroU32;
use tokio::net::TcpSocket;

const FIRST: IpAddr = LOOPBACK;
const SECOND: IpAddr = IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2));

fn non_zero(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap()
}

fn limits(players_per_address: u32) -> EndpointLimits {
    EndpointLimits {
        players_per_address: non_zero(players_per_address),
        udp_poll_interval_ms: NonZeroU64::new(1).unwrap(),
        // Real time: far beyond the length of a test.
        tcp_handshake_timeout_ms: NonZeroU64::new(60_000).unwrap(),
        ..EndpointLimits::default()
    }
}

fn refused(metrics: &PrometheusHandle, limit: &str) -> f64 {
    let label = format!("limit=\"{limit}\"");
    sample_opt(metrics, "ro_source_refused_total", &[&label]).unwrap_or(0.0)
}

fn dropped(metrics: &PrometheusHandle, reason: &str) -> f64 {
    let label = format!("reason=\"{reason}\"");
    sample_opt(metrics, "ro_zone_udp_dropped_total", &[&label]).unwrap_or(0.0)
}

/// Waits until `done` holds.
async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while !done() {
        assert!(tokio::time::Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

/// Sends `count` datagrams on an attached link, in groups small enough for the socket's buffer, and
/// waits until the endpoint has passed on or dropped each one. The instance reads nothing meanwhile.
async fn flood(f: &Fixture, metrics: &PrometheusHandle, client: &UdpClient, count: u32) {
    let handled = || {
        let queued = f64::from(u32::try_from(f.instance.len()).unwrap());
        queued + dropped(metrics, "flood")
    };
    let mut expected = handled();
    let mut left = count;
    while left > 0 {
        let group = left.min(50);
        for n in 0..group {
            client.send(&any_datagram(u16::try_from(n).unwrap())).await;
        }
        left -= group;
        expected += f64::from(group);
        until("the endpoint handles every datagram", || {
            handled() >= expected
        })
        .await;
    }
}

/// The links of the UDP datagrams in the instance's queue, taken out.
fn take_links(f: &mut Fixture) -> Vec<UdpLinkId> {
    let mut links = Vec::new();
    while let Ok(input) = f.instance.try_recv() {
        if let InstanceInput::Udp { link, .. } = input {
            links.push(link);
        }
    }
    links
}

/// Review C3: one logged-in client sends far more than the instance's queue holds; what another player
/// sends afterwards still arrives, all of it.
#[tokio::test]
async fn a_flooding_link_does_not_fill_the_instance_queue() {
    // More than the burst of the flood and what the other one sends.
    const QUEUE: usize = 1_024;
    let mut f = fixture_with_queue(QUEUE).await;
    let (_ali, ali_tcp) = admitted(&f, "Ali").await;
    let (_kaan, kaan_tcp) = admitted(&f, "Kaan").await;
    let (server, metrics) = start_udp(&f);
    let mut ali = UdpClient::new(server).await;
    let (_, ali_attach) = attach(&mut f, &mut ali, &ali_tcp).await;
    let mut kaan = UdpClient::new(server).await;
    let (_, kaan_attach) = attach(&mut f, &mut kaan, &kaan_tcp).await;

    let sent = u32::try_from(QUEUE * 4).unwrap();
    flood(&f, &metrics, &ali, sent).await;
    flood(&f, &metrics, &kaan, 20).await;

    let links = take_links(&mut f);
    let of = |link| links.iter().filter(|l| **l == link).count();
    assert_eq!(of(kaan_attach.link), 20, "the honest player lost nothing");
    // The clock stands still: the flood got its burst, less what its login took of it.
    let burst = usize::try_from(UdpInboundLimit::default().burst.get()).unwrap();
    let passed = of(ali_attach.link);
    assert!((burst - 10..=burst).contains(&passed), "{passed}");
    let cut = sent - u32::try_from(passed).unwrap();
    assert!((dropped(&metrics, "flood") - f64::from(cut)).abs() < 0.5);
    let recorded = sample(&metrics, "ro_violations_total", &["kind=\"flood_rate\""]);
    assert!((recorded - f64::from(cut)).abs() < 0.5, "{recorded}");
}

/// However long a flood goes on, it costs its sender the datagrams over the limit and nothing else: how
/// often a client that draws several hundred frames a second sends is not proven (`UdpInboundLimit`), so
/// the link stays and no rule hears of it.
#[tokio::test]
async fn a_lasting_flood_keeps_its_link_and_is_no_finding() {
    let mut f = fixture_with_queue(8_192).await;
    let (_ali, ali_tcp) = admitted(&f, "Ali").await;
    let (server, metrics) = start_udp_with(&f, limits(100));
    let mut client = UdpClient::new(server).await;
    let (_, attached) = attach(&mut f, &mut client, &ali_tcp).await;
    wait_for_attached_links(&metrics, 1.0).await;

    for _second in 0..10 {
        flood(&f, &metrics, &client, 500).await;
        f.clock.advance(Duration::from_secs(1));
    }
    assert!(dropped(&metrics, "flood") > 0.0, "vacuum guard");
    wait_for_attached_links(&metrics, 1.0).await;
    let mut passed = 0;
    while let Ok(input) = f.instance.try_recv() {
        match input {
            InstanceInput::Udp { link, .. } => {
                assert_eq!(link, attached.link);
                passed += 1;
            }
            // The endpoint measures its latency with every attached link (`zone::latency`).
            InstanceInput::LatencyProbe(_) => {}
            other => panic!("a flood told the instance {other:?}"),
        }
    }
    // The burst of 600, then 300 a second for the nine seconds that followed one another, less what the
    // login took.
    assert!((3_290..=3_300).contains(&passed), "{passed}");
}

/// G-P8-11 (c): the instance closes a link (the client broke the protocol) and the TCP connection stays
/// open. The player leaves after `udp_lost_player_ms` (30 s, K275), by the ordinary leave with its final
/// save.
#[tokio::test]
async fn a_lost_udp_link_ends_the_player() {
    let mut f = fixture().await;
    let (ali, tcp) = admitted(&f, "Ali").await;
    let (server, metrics) = start_udp_with(&f, limits(100));
    let mut client = UdpClient::new(server).await;
    let (_, attached) = attach(&mut f, &mut client, &tcp).await;
    wait_for_attached_links(&metrics, 1.0).await;
    let close = OutboundDatagram::Close {
        link: attached.link,
    };
    attached.out.send(close).await.unwrap();
    wait_for_attached_links(&metrics, 0.0).await;

    assert_eq!(EndpointLimits::default().udp_lost_player_ms.get(), 30_000);
    let lost = ro_game::zone::LOST_PLAYER_MS;
    f.clock.advance(Duration::from_millis(lost - 1));
    tokio::time::sleep(Duration::from_millis(50)).await;
    f.assert_no_input();
    f.clock.advance(Duration::from_millis(1));
    expect_leave(f.next_input().await, ali, &tcp);
    tokio::time::sleep(Duration::from_millis(50)).await;
    f.assert_no_input();
}

/// Review I8: an address that opens links and never logs in holds its share, not the endpoint.
#[tokio::test]
async fn one_source_cannot_fill_the_pending_logins() {
    const SHARE: usize = 4;
    let f = fixture().await;
    let limits = EndpointLimits {
        udp_max_pending: NonZeroUsize::new(64).unwrap(),
        ..limits(4)
    };
    let (server, metrics) = start_udp_from(&f, limits, Sources::counting_loopback());
    let mut open = Vec::new();
    for _ in 0..SHARE {
        let mut client = UdpClient::at(FIRST, server).await;
        client.handshake().await;
        open.push(client);
    }
    // Within ten seconds the address opens no other link at all...
    UdpClient::at(FIRST, server).await.respond().await;
    until("a refused new link", || {
        refused(&metrics, "udp_new_logins") >= 1.0
    })
    .await;
    // ...and afterwards none while its share is taken.
    f.clock.advance(Duration::from_secs(10));
    UdpClient::at(FIRST, server).await.respond().await;
    until("a refused login", || refused(&metrics, "udp_logins") >= 1.0).await;
    wait_for_sample(&metrics, "ro_zone_udp_links", &["stage=\"login\""], 4.0).await;

    // Another address logs in.
    let mut other = UdpClient::at(SECOND, server).await;
    other.handshake().await;
    wait_for_sample(&metrics, "ro_zone_udp_links", &["stage=\"login\""], 5.0).await;

    // The place of a login that ends is free again.
    let ue = open[0].ue.as_mut().unwrap();
    let garbage = ue.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })]);
    let garbage = ue.packet(&[garbage]);
    open[0].send(&garbage).await;
    wait_for_sample(&metrics, "ro_zone_udp_links", &["stage=\"login\""], 4.0).await;
    UdpClient::at(FIRST, server).await.handshake().await;
}

/// P9-596: the handshake datagrams of an address without a link are answered within a share of their own (each
/// costs a keyed hash and an answer); another address is still answered.
#[tokio::test]
async fn one_source_cannot_flood_the_handshake_answers() {
    const SHARE: u16 = 8;
    let f = fixture().await;
    let (server, metrics) = start_udp_from(&f, limits(1), Sources::counting_loopback());
    let first = UdpClient::at(FIRST, server).await;
    let initial = handshake_datagram(&client_packet(EHandshakePacketType::InitialPacket));
    for _ in 0..SHARE {
        first.send(&initial).await;
        let answer = first.recv_handshake().await;
        assert_eq!(answer.packet_type, EHandshakePacketType::Challenge);
    }
    first.send(&initial).await;
    until("a refused handshake", || {
        refused(&metrics, "udp_handshakes") >= 1.0
    })
    .await;
    let mut second = UdpClient::at(SECOND, server).await;
    second.handshake().await;
}

/// G-P8-15 (a): an address that uses up its RestartHandshakes leaves those of the others.
#[tokio::test]
async fn spoofed_restarts_of_one_source_do_not_stop_another() {
    const SHARE: u16 = 8;
    let f = fixture().await;
    let (server, metrics) = start_udp_from(&f, limits(1), Sources::counting_loopback());
    let first = UdpClient::at(FIRST, server).await;
    for n in 0..SHARE {
        first.send(&any_datagram(n)).await;
        let answer = first.recv_handshake().await;
        assert_eq!(answer.packet_type, EHandshakePacketType::RestartHandshake);
    }
    first.send(&any_datagram(SHARE)).await;
    until("a refused restart", || {
        refused(&metrics, "udp_restarts") >= 1.0
    })
    .await;
    let second = UdpClient::at(SECOND, server).await;
    second.send(&any_datagram(1)).await;
    let answer = second.recv_handshake().await;
    assert_eq!(answer.packet_type, EHandshakePacketType::RestartHandshake);
    // Ten seconds later the first one is answered too.
    f.clock.advance(Duration::from_secs(10));
    first.send(&any_datagram(1)).await;
    first.recv_handshake().await;
}

async fn connect_from(ip: IpAddr, server: SocketAddr) -> TcpStream {
    let socket = TcpSocket::new_v4().unwrap();
    socket.bind(SocketAddr::new(ip, 0)).unwrap();
    socket.connect(server).await.unwrap()
}

/// Whether the server closes the connection without a byte; an accepted one stays silent until the
/// client starts the handshake.
async fn is_closed(stream: &mut TcpStream) -> bool {
    let mut byte = [0u8; 1];
    match tokio::time::timeout(Duration::from_millis(200), stream.read(&mut byte)).await {
        Ok(read) => matches!(read, Ok(0) | Err(_)),
        Err(_) => false,
    }
}

#[tokio::test]
async fn a_source_over_its_connection_limit_is_refused() {
    let f = fixture().await;
    let (server, metrics) = start_tcp_from(&f, limits(2), &Sources::counting_loopback());
    // Two new ones in ten seconds, four open in all.
    let mut open = Vec::new();
    for _ in 0..2 {
        for _ in 0..2 {
            let mut stream = connect_from(FIRST, server).await;
            assert!(!is_closed(&mut stream).await);
            open.push(stream);
        }
        assert!(is_closed(&mut connect_from(FIRST, server).await).await);
        f.clock.advance(Duration::from_secs(10));
    }
    assert_eq!(refused(&metrics, "zone_new_connections"), 2.0);
    assert_eq!(refused(&metrics, "zone_connections"), 0.0);
    assert!(is_closed(&mut connect_from(FIRST, server).await).await);
    assert_eq!(refused(&metrics, "zone_connections"), 1.0);
    let mut other = connect_from(SECOND, server).await;
    assert!(!is_closed(&mut other).await, "another address");
    // A closed connection gives its place back.
    drop(open.pop());
    until("the place is free", || {
        sample(&metrics, "ro_zone_tcp_connections", &[]) < 4.5
    })
    .await;
    assert!(!is_closed(&mut connect_from(FIRST, server).await).await);
}

/// G-Q-44: `tcp_max_connections` caps the open connections of the endpoint, whatever their addresses
/// (loopback counts as no address here): one over it is closed at accept and counted, and a closed
/// connection gives its place back.
#[tokio::test]
async fn connections_over_the_endpoint_cap_are_closed_at_accept() {
    let f = fixture().await;
    let cap = EndpointLimits {
        tcp_max_connections: NonZeroUsize::new(2).unwrap(),
        ..limits(100)
    };
    let (server, metrics) = start_tcp_with(&f, cap);
    let over_cap = || {
        sample_opt(
            &metrics,
            "ro_zone_tcp_refused_total",
            &["reason=\"connection_limit\""],
        )
        .unwrap_or(0.0)
    };
    let mut open = Vec::new();
    for ip in [FIRST, SECOND] {
        let mut stream = connect_from(ip, server).await;
        assert!(!is_closed(&mut stream).await);
        open.push(stream);
    }
    assert_eq!(over_cap(), 0.0, "vacuum guard: two connections fit");
    for ip in [FIRST, SECOND] {
        assert!(is_closed(&mut connect_from(ip, server).await).await);
    }
    assert_eq!(over_cap(), 2.0);
    drop(open.pop());
    until("the place is free", || {
        sample(&metrics, "ro_zone_tcp_connections", &[]) < 1.5
    })
    .await;
    let mut again = connect_from(FIRST, server).await;
    assert!(!is_closed(&mut again).await);
    assert_eq!(over_cap(), 2.0);
}

/// Forty players of an internet cafe start together, and again after the server came back: nobody is
/// refused anywhere, with the committed assumption about the players of one address.
#[tokio::test]
async fn the_assumed_players_of_one_address_log_in_and_return_after_a_restart() {
    const CAFE: usize = 40;
    let f = fixture().await;
    let mut served = 0;
    for _server_start in 0..2 {
        let (udp, udp_metrics) = start_udp_from(&f, limits(100), Sources::counting_loopback());
        let (tcp, tcp_metrics) = start_tcp_from(&f, limits(100), &Sources::counting_loopback());
        let mut players = Vec::new();
        for _ in 0..CAFE {
            let client = TcpClient::connect(tcp).await;
            // What it still sends on its old link is answered with a RestartHandshake.
            let mut link = UdpClient::at(FIRST, udp).await;
            for n in 0..8 {
                link.send(&any_datagram(n)).await;
                link.recv_handshake().await;
            }
            link.handshake().await;
            players.push((client, link));
            served += 1;
        }
        for limit in ["udp_logins", "udp_new_logins", "udp_restarts"] {
            assert_eq!(refused(&udp_metrics, limit), 0.0, "{limit}");
        }
        for limit in ["zone_connections", "zone_new_connections"] {
            assert_eq!(refused(&tcp_metrics, limit), 0.0, "{limit}");
        }
        assert_eq!(players.len(), CAFE);
    }
    assert_eq!(served, 2 * CAFE, "vacuum guard");
}

/// G-P8-11 (a): the GuidHash of one account with the user id of another. The link closes, and the
/// credential still serves its owner.
#[tokio::test]
async fn another_user_id_on_udp_is_refused() {
    let mut f = fixture().await;
    let (_character, tcp) = admitted(&f, "Ali").await;
    let (server, metrics) = start_udp_with(&f, limits(100));
    let mut client = UdpClient::new(server).await;
    client.handshake().await;
    let foreign = AccountId(tcp.account.0 + 1);
    nmt_login_with(&mut client, tcp.guid_hash.as_str(), foreign).await;
    until("the violation", || unexpected_messages(&metrics) >= 1.0).await;
    wait_for_sample(&metrics, "ro_zone_udp_links", &["stage=\"login\""], 0.0).await;
    f.assert_no_input();

    let mut owner = UdpClient::new(server).await;
    let (_, attached) = attach(&mut f, &mut owner, &tcp).await;
    assert_eq!(attached.admission, tcp.admission);
}

/// P9-509: a refused login is told as the engine tells a PreLogin failure (UE 5.8 `World.cpp`): `NMT_CloseReason`
/// with `PreLoginFailure`, then `NMT_Failure` with the text the player reads, before the link closes; the client
/// shows a network failure instead of waiting for a timeout.
// covers: nmt:Failure
#[tokio::test]
async fn a_refused_login_is_told_with_its_close_reason_and_a_failure() {
    use ro_game::zone::udp_join::{LOGIN_CLOSE_REASON, LOGIN_REFUSED_TEXT};
    let mut f = fixture().await;
    let (server, metrics) = start_udp_with(&f, limits(100));
    let mut client = UdpClient::new(server).await;
    client.handshake().await;
    // A GuidHash nobody has.
    nmt_login_with(&mut client, "nobody", AccountId(1)).await;
    let mut told = Vec::new();
    while told.len() < 2 {
        let first = client.recv_control().await;
        // Both may come in one datagram: take every message the client read since the Challenge.
        let read = client.ue.as_ref().unwrap().control_messages();
        told = read
            .iter()
            .filter(|m| matches!(m, NmtMessage::CloseReason(_) | NmtMessage::Failure(_)))
            .cloned()
            .collect();
        assert!(
            matches!(first, NmtMessage::CloseReason(_) | NmtMessage::Failure(_)),
            "{first:?}"
        );
    }
    assert_eq!(
        told,
        [
            NmtMessage::CloseReason(ro_protocol::nmt::CloseReason {
                reason: FString::new(LOGIN_CLOSE_REASON),
            }),
            NmtMessage::Failure(ro_protocol::nmt::Failure {
                error_msg: FString::new(LOGIN_REFUSED_TEXT),
            }),
        ]
    );
    wait_for_sample(&metrics, "ro_zone_udp_links", &["stage=\"login\""], 0.0).await;
    f.assert_no_input();
}

/// G-P8-15 (b): a login that names another account neither uses the ticket up nor touches the player of
/// the account who is in the game.
#[tokio::test]
async fn a_refused_identity_leaves_world_unchanged() {
    let mut f = fixture().await;
    let (account, character, key) = f.selected("Ali").await;
    let playing = f
        .world
        .resolve_tcp_login(ENDPOINT, key.as_str(), character)
        .await
        .unwrap();
    f.reselect(&account, character, &key).await;
    // The new selection already tells the account's player to go (`World::drop_old_player`).
    match f.next_input().await {
        InstanceInput::PlayerLeave { reason, .. } => assert_eq!(reason, LeaveReason::Replaced),
        other => panic!("expected the selection's PlayerLeave, got {other:?}"),
    }
    let claim = |id: i64, name: &str| ClaimedIdentity {
        account: AccountId(id),
        account_name: Some(name.to_owned()),
    };
    for claimed in [
        claim(account.id.0 + 1, &account.login_name),
        claim(account.id.0, "somebody"),
    ] {
        let refused = f
            .world
            .resolve_tcp_login_as(ENDPOINT, key.as_str(), character, claimed, None)
            .await;
        assert!(
            matches!(refused, Err(WorldError::IdentityMismatch)),
            "{refused:?}"
        );
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    f.assert_no_input();
    // Vacuum guard: the right identity uses the same ticket and does replace the player.
    let world = f.world.clone();
    let right = claim(account.id.0, &account.login_name);
    let login = tokio::spawn(async move {
        world
            .resolve_tcp_login_as(ENDPOINT, key.as_str(), character, right, None)
            .await
    });
    match f.next_input().await {
        InstanceInput::PlayerLeave { reason, .. } => assert_eq!(reason, LeaveReason::Replaced),
        other => panic!("expected PlayerLeave, got {other:?}"),
    }
    drop(playing);
    let admitted = tokio::time::timeout(WAIT, login).await.unwrap().unwrap();
    assert_eq!(admitted.unwrap().account, account.id);
}

/// G-P8-11 (b): the client comes back from another address with another client id; the instance is told
/// with the next datagram.
#[tokio::test]
async fn a_restarted_link_keeps_its_new_client_id() {
    const NEW_ID: u8 = CLIENT_ID + 1;
    let mut f = fixture().await;
    let (_character, tcp) = admitted(&f, "Ali").await;
    let (server, _metrics) = start_udp(&f);
    let mut old = UdpClient::new(server).await;
    let (ack, attached) = attach(&mut f, &mut old, &tcp).await;
    // The old address goes quiet (P9-598).
    f.clock.advance(QUIET);

    let new = UdpClient::new(server).await;
    let initial = HandshakePacket {
        restart_handshake: true,
        ..client_packet(EHandshakePacketType::InitialPacket)
    };
    new.send(&handshake_datagram_as(NEW_ID, &initial)).await;
    let challenge = new.recv_handshake().await;
    let response = HandshakePacket {
        restart_handshake: true,
        packet_type: EHandshakePacketType::RestartResponse,
        secret_id: challenge.secret_id,
        timestamp: challenge.timestamp,
        cookie: challenge.cookie,
        orig_cookie: ack.cookie,
        sent_count: 1,
        ..client_packet(EHandshakePacketType::Response)
    };
    new.send(&handshake_datagram_as(NEW_ID, &response)).await;
    assert_eq!(
        new.recv_handshake().await.packet_type,
        EHandshakePacketType::Ack
    );
    new.send(&any_datagram(1)).await;
    match f.next_input().await {
        InstanceInput::Udp {
            link, client_id, ..
        } => {
            assert_eq!(link, attached.link);
            assert_eq!(client_id, NEW_ID);
        }
        other => panic!("expected a UDP datagram, got {other:?}"),
    }
}

/// A restarted handshake of `client` naming the link of `orig_cookie`: the server's Ack, or `None` when it sends
/// nothing within a short wait.
async fn restart_of(client: &UdpClient, orig_cookie: Option<[u8; 20]>) -> Option<HandshakePacket> {
    let initial = HandshakePacket {
        restart_handshake: true,
        ..client_packet(EHandshakePacketType::InitialPacket)
    };
    client.send(&handshake_datagram(&initial)).await;
    let challenge = client.recv_handshake().await;
    let response = HandshakePacket {
        restart_handshake: true,
        packet_type: EHandshakePacketType::RestartResponse,
        secret_id: challenge.secret_id,
        timestamp: challenge.timestamp,
        cookie: challenge.cookie,
        orig_cookie,
        sent_count: 1,
        ..client_packet(EHandshakePacketType::Response)
    };
    client.send(&handshake_datagram(&response)).await;
    let mut buf = vec![0; 2048];
    let wait = Duration::from_millis(300);
    let (len, _) = tokio::time::timeout(wait, client.socket.recv_from(&mut buf))
        .await
        .ok()?
        .unwrap();
    match read_datagram(&buf[..len], Dir::S2C).unwrap() {
        Datagram::Handshake { packet, .. } => Some(packet),
        Datagram::Connection { .. } => None,
    }
}

/// P9-596: a restart finds its link by the original cookie in an index, not by a look at every link; the index
/// forgets a closed link and follows a link that moved.
#[tokio::test]
async fn a_restart_finds_its_link_by_the_cookie_index() {
    let f = fixture().await;
    let (server, _metrics) = start_udp(&f);
    let mut first = UdpClient::new(server).await;
    let closed = first.handshake().await;
    // A new handshake of the same address replaces (closes) the first link; a later cookie is another one.
    f.clock.advance(Duration::from_secs(1));
    let open = first.handshake().await;
    assert_ne!(closed.cookie, open.cookie, "vacuum guard: two links");
    let moved = UdpClient::new(server).await;
    assert_eq!(
        restart_of(&moved, closed.cookie).await,
        None,
        "a closed link"
    );
    // The link's address goes quiet before each move (P9-598).
    f.clock.advance(QUIET);
    let ack = restart_of(&moved, open.cookie)
        .await
        .expect("the open link moves");
    assert_eq!(ack.packet_type, EHandshakePacketType::Ack);
    // Moved once, it is still found by the same cookie.
    f.clock.advance(QUIET);
    let again = UdpClient::new(server).await;
    let ack = restart_of(&again, open.cookie)
        .await
        .expect("it moves again");
    assert_eq!(ack.packet_type, EHandshakePacketType::Ack);
}

/// How long a link's address must be quiet before a restart may move it (P9-598, guessed; the endpoint's
/// `RESTART_QUIET`).
const QUIET: Duration = Duration::from_secs(2);

/// P9-598: a restarted handshake from another address that shows a link's cookie while the link's own address is
/// still heard does not move the link (the cookie travels in clear); once that address has been quiet, it does.
#[tokio::test]
async fn a_restart_while_the_old_address_is_heard_does_not_move_the_link() {
    let f = fixture().await;
    let (server, _metrics) = start_udp(&f);
    let mut first = UdpClient::new(server).await;
    let open = first.handshake().await;
    let other = UdpClient::new(server).await;
    assert_eq!(
        restart_of(&other, open.cookie).await,
        None,
        "the link's address was just heard"
    );
    f.clock.advance(QUIET);
    let ack = restart_of(&other, open.cookie)
        .await
        .expect("a quiet address lets the link move");
    assert_eq!(ack.packet_type, EHandshakePacketType::Ack);
}

/// Opens its first connection with a panic, as a fault in the code that reads a stranger's bytes would.
struct FirstPanics {
    is_first: bool,
}

impl UdpConnector for FirstPanics {
    fn open(
        &mut self,
        client_id: u8,
        sequences: InitialSequences,
        now: std::time::Instant,
    ) -> UeConnection {
        if std::mem::take(&mut self.is_first) {
            panic!("a fault caused by a stranger's datagram (this test's)");
        }
        UeConnection::new(client_id, sequences, now)
    }
}

/// The endpoint's task is one the server cannot run without: a panic costs the datagram that caused it,
/// and the client's next try and everybody else are served.
#[tokio::test]
async fn a_panic_costs_one_datagram() {
    let f = fixture().await;
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let config = config_with(0, limits(100), Sources::default());
    let endpoint = metrics::with_local_recorder(&recorder, || UdpEndpoint::bind(&config)).unwrap();
    let server = endpoint.local_addr().unwrap();
    let running = tokio::spawn(endpoint.run(
        f.world.clone(),
        UdpEndpointDeps {
            connector: FirstPanics { is_first: true },
            handshake_rng: Box::new(StdRng::seed_from_u64(25)),
            rng: Box::new(StdRng::seed_from_u64(31)),
            clock: f.clock.clone() as Arc<dyn Clock>,
            wire: ro_protocol::wire_dump::WireDump::off(),
        },
    ));
    let mut stranger = UdpClient::new(server).await;
    stranger.respond().await;
    until("the panic is counted", || {
        sample_opt(&metrics, "ro_zone_udp_panics_total", &[]) == Some(1.0)
    })
    .await;
    assert!(!running.is_finished());
    UdpClient::new(server).await.handshake().await;
    stranger.handshake().await;
}

/// A link that says nothing gives its place back after 30 seconds, not after the engine's 360.
#[tokio::test]
async fn a_silent_link_loses_its_login_place() {
    let f = fixture().await;
    let (server, metrics) = start_udp_with(&f, limits(100));
    let mut client = UdpClient::new(server).await;
    client.handshake().await;
    let login = ["stage=\"login\""];
    wait_for_sample(&metrics, "ro_zone_udp_links", &login, 1.0).await;
    f.clock.advance(Duration::from_millis(29_999));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(sample(&metrics, "ro_zone_udp_links", &login), 1.0);
    f.clock.advance(Duration::from_millis(1));
    wait_for_sample(&metrics, "ro_zone_udp_links", &login, 0.0).await;
}

/// A link in its login may keep 16 KiB waiting, a two-hundred-and-fiftieth of an attached one.
#[tokio::test]
async fn a_link_in_its_login_holds_little_memory() {
    let mut f = fixture().await;
    let (server, metrics) = start_udp_with(&f, limits(100));
    let mut client = UdpClient::new(server).await;
    client.handshake().await;
    client.send_control(&hello()).await;
    client.recv_control().await;
    let ue = client.ue.as_mut().unwrap();
    let payload = Bits::from_bytes(&[0xAB; 900], 900 * 8);
    // The first of them never arrives, so the others wait.
    let _missing = ue.control_raw(payload.clone());
    let datagrams: Vec<Vec<u8>> = (0..20)
        .map(|_| {
            let bunch = ue.control_raw(payload.clone());
            ue.packet(&[bunch])
        })
        .collect();
    for datagram in &datagrams[..10] {
        client.send(datagram).await;
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    let login = ["stage=\"login\""];
    assert_eq!(sample(&metrics, "ro_zone_udp_links", &login), 1.0);
    for datagram in &datagrams[10..] {
        client.send(datagram).await;
    }
    wait_for_sample(&metrics, "ro_zone_udp_links", &login, 0.0).await;
    assert_eq!(
        sample(&metrics, "ro_violations_total", &["kind=\"flood_rate\""]),
        1.0
    );
    f.assert_no_input();
}

/// The bunches of a link's connection refused while it stays open, by reason (G-P8-36).
fn bunches_refused(metrics: &PrometheusHandle, reason: &str) -> Option<f64> {
    let endpoint = format!("endpoint_id=\"{}\"", ENDPOINT.0);
    let label = format!("reason=\"{reason}\"");
    sample_opt(
        metrics,
        "ro_zone_udp_bunches_refused_total",
        &[&endpoint, &label],
    )
}

/// G-P8-36: the endpoint hands its counter into every connection it opens, so a refused bunch is
/// counted by its reason and the link stays.
#[tokio::test]
async fn a_refused_bunch_is_counted_by_its_reason() {
    let f = fixture().await;
    let (server, metrics) = start_udp_with(&f, limits(100));
    // Vacuum guard: every reason's series is there at zero before the first bunch.
    for reason in RefusedBunch::ALL {
        assert_eq!(
            bunches_refused(&metrics, reason.as_str()),
            Some(0.0),
            "{reason:?}\n{}",
            metrics.render()
        );
    }
    let mut client = UdpClient::new(server).await;
    client.handshake().await;
    client.send_control(&hello()).await;
    client.recv_control().await;
    let ue = client.ue.as_mut().unwrap();
    // A bunch on the engine's static Voice channel, then an actor channel the client tries to open.
    let voice = WireBunch::new(ue_client::header(1), Bits::from_bytes(&[0x5A; 4], 32)).unwrap();
    let open = ue.actor_calls(5, true, &[]);
    let datagram = ue.packet(&[voice, open]);
    client.send(&datagram).await;
    until("both refusals are counted", || {
        bunches_refused(&metrics, "static_channel") == Some(1.0)
            && bunches_refused(&metrics, "client_open") == Some(1.0)
    })
    .await;
    assert_eq!(bunches_refused(&metrics, "before_open"), Some(0.0));
    assert_eq!(bunches_refused(&metrics, "partial_out_of_order"), Some(0.0));
    // The link stays in its login: a refused bunch closes nothing.
    let login = ["stage=\"login\""];
    wait_for_sample(&metrics, "ro_zone_udp_links", &login, 1.0).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(sample(&metrics, "ro_zone_udp_links", &login), 1.0);
}
