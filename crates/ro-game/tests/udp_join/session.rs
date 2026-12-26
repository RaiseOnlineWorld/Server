//! The joined session: the zone entry system message, the short timeout, the hardware ids kept out of
//! the log, the game state update and the ways a link closes.

use super::*;

/// Every RPC of the bunches delivered from `from` on, sub-object calls included, in wire order:
/// (channel, sub-object NetGUID if any, name, parameter bits).
fn all_rpcs_since(
    h: &Harness,
    from: usize,
) -> Vec<(u32, Option<u64>, &'static str, ro_net_ue::Bits)> {
    let mut out = Vec::new();
    for d in h.client.delivered[from..].iter().filter(|d| d.channel != 0) {
        for item in items(d, h.class_of(d.channel)) {
            match item {
                Item::Rpc(name, params) => out.push((d.channel, None, name, params)),
                Item::SubRpc(guid, name, params) => {
                    out.push((d.channel, Some(guid), name, params));
                }
                _ => {}
            }
        }
    }
    out
}

// covers: rpc:SocialSystemComponent_C.Client_ReceiveSystemMessage
#[tokio::test]
async fn zone_entry_sends_the_system_message_with_zone_and_channel() {
    // The official server answers AuthorizeEnterGame (capture zone-20261204-141121-multi, frame
    // 1547) with the SocialSystemComponent sub-object's `Client_ReceiveSystemMessage` between
    // `ClientSetViewTarget` and `Client_LoadPlayer`: Alert, "You have entered Dorion 1" (K136).
    for (setup, channel) in [(setup(), 1u32), (setup_on(2), 2)] {
        let mut h = Harness::with(setup, WireDump::off()).await;
        h.join();
        assert!(
            all_rpcs_since(&h, 0)
                .iter()
                .all(|r| r.2 != "Client_ReceiveSystemMessage"),
            "not sent by the join itself"
        );
        let mark = h.mark();
        h.pc_call(&[
            call(
                &pc::ServerCheckClientPossessionReliableParams {},
                pc_class(),
            ),
            call(&pc::ServerVerifyViewTargetParams {}, pc_class()),
            call(&pc::AuthorizeEnterGameParams {}, pc_class()),
        ]);
        let replies = all_rpcs_since(&h, mark);
        let names: Vec<&str> = replies.iter().map(|r| r.2).collect();
        assert_eq!(
            names,
            [
                "ClientRetryClientRestart",
                "ClientSetViewTarget",
                "Client_ReceiveSystemMessage",
                "Client_LoadPlayer",
                "SetZoneName",
                "Client_UpdateServerTime",
            ]
        );
        let message = &replies[2];
        assert_eq!(message.0, h.pc(), "on the PlayerController's channel");
        assert!(message.1.is_some(), "a call on the component sub-object");
        let params = decode::<social::ClientReceiveSystemMessageParams>(&message.3);
        assert_eq!(
            params.system_message_type,
            Some(MmoESystemMessageType::Alert)
        );
        // The text names the entered zone and its channel, the same name SetZoneName carries.
        let zone = decode::<ps::SetZoneNameParams>(&replies[4].3)
            .zone_name
            .unwrap()
            .to_text()
            .unwrap();
        assert_eq!(zone, format!("Dorion {channel}"));
        assert_eq!(
            params.message.unwrap().to_text().unwrap(),
            format!("You have entered {zone}")
        );
        // Once per zone entry: a repeated AuthorizeEnterGame and the ticks that follow add none.
        h.pc_call(&[call(&pc::AuthorizeEnterGameParams {}, pc_class())]);
        for _ in 0..30 {
            h.clock
                .advance(Duration::from_millis(1000 / u64::from(TICK_HZ)));
            h.tick();
        }
        let sent = all_rpcs_since(&h, 0)
            .iter()
            .filter(|r| r.2 == "Client_ReceiveSystemMessage")
            .count();
        assert_eq!(sent, 1, "channel {channel}");
    }
}

// covers: rpc:MMOPlayerController_C.Server_SetMyMacAddressAndHardwareID
// covers: rpc:MMOPlayerController_C.ServerShortTimeout
#[tokio::test]
async fn short_timeout_is_requested_from_the_endpoint_once() {
    // APlayerController::ServerShortTimeout: the connection switches to the short (in-game)
    // timeout; the endpoint owns the idle sweep, so the session asks it once.
    let mut h = Harness::new().await;
    h.join();
    let id = h.instance.player_id(h.character).unwrap();
    assert!(!h.instance.udp_session(id).unwrap().short_timeout());
    assert!(
        h.short_timeouts.is_empty(),
        "vacuum guard: not before the call"
    );
    h.pc_call(&[call(&pc::ServerShortTimeoutParams {}, pc_class())]);
    assert!(h.instance.udp_session(id).unwrap().short_timeout());
    assert_eq!(h.short_timeouts, [LINK]);
    h.pc_call(&[call(&pc::ServerShortTimeoutParams {}, pc_class())]);
    assert_eq!(
        h.short_timeouts,
        [LINK],
        "a repeated call asks nothing more"
    );
    assert!(h.closed.is_empty());
}

// covers: rpc:MMOPlayerController_C.ServerShortTimeout
#[tokio::test]
async fn a_short_timeout_request_dropped_on_a_full_queue_is_asked_again() {
    // G-Q-55: the session marks the short timeout as asked only once the endpoint's queue took
    // the request; a request dropped on a full queue leaves the flag clear, so the client's next
    // ServerShortTimeout asks again.
    const CAPACITY: usize = 64;
    /// A link no session owns: the filler messages are told apart from the session's own.
    const FILLER: UdpLinkId = UdpLinkId(9_999);
    let (mut h, filler) = Harness::with_queue(CAPACITY).await;
    h.join();
    let id = h.instance.player_id(h.character).unwrap();
    assert!(!h.instance.udp_session(id).unwrap().short_timeout());
    // Fill the queue to the brim before the tick that reads the call.
    let mut filled = 0;
    while filler
        .try_send(OutboundDatagram::Close { link: FILLER })
        .is_ok()
    {
        filled += 1;
    }
    assert_eq!(filled, CAPACITY, "vacuum guard: the queue is full");
    h.pc_call(&[call(&pc::ServerShortTimeoutParams {}, pc_class())]);
    assert!(
        !h.instance.udp_session(id).unwrap().short_timeout(),
        "a dropped request is not marked as asked"
    );
    assert!(h.short_timeouts.is_empty(), "nothing reached the endpoint");
    assert_eq!(
        h.closed, [FILLER; CAPACITY],
        "the fillers drained, nothing else"
    );
    // The queue has room again: the next call asks once.
    h.pc_call(&[call(&pc::ServerShortTimeoutParams {}, pc_class())]);
    assert!(h.instance.udp_session(id).unwrap().short_timeout());
    assert_eq!(h.short_timeouts, [LINK]);
    h.pc_call(&[call(&pc::ServerShortTimeoutParams {}, pc_class())]);
    assert_eq!(h.short_timeouts, [LINK], "asked once it was delivered");
    assert_eq!(h.closed.len(), CAPACITY, "the session's link stays open");
}

#[tokio::test]
async fn hardware_id_values_are_not_logged() {
    const MAC: &str = "0123456789ABCDEF0123456789ABCDEF";
    const HWID: &str = "DEADBEEF-1234-5678-9ABC-DEF012345678";
    let logs = Captured::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let mut h = Harness::new().await;
    h.join();
    h.pc_call(&[call(
        &pc::ServerSetMyMacAddressAndHardwareIdParams {
            mac_addr_str: Some(FString::new(MAC)),
            hardware_id_str: Some(FString::new(HWID)),
        },
        pc_class(),
    )]);
    let text = logs.text();
    assert!(
        text.contains("client hardware report"),
        "the report is a logged signal"
    );
    assert!(!text.contains(MAC), "MAC digest logged");
    assert!(!text.contains(HWID), "hardware id logged");
}

#[tokio::test]
async fn game_state_is_updated_on_every_third_tick() {
    let mut h = Harness::new().await;
    h.join();
    let game_state = h.game_state();
    let mark = h.mark();
    for _ in 0..30 {
        h.clock
            .advance(Duration::from_millis(1000 / u64::from(TICK_HZ)));
        h.tick();
    }
    let updates: Vec<&Delivered> = h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == game_state)
        .collect();
    assert_eq!(
        updates.len(),
        usize::try_from(facts::UDP_NET_UPDATE_HZ).unwrap(),
        "one update per {} ticks over one second",
        TICK_HZ / u32::try_from(facts::UDP_NET_UPDATE_HZ).unwrap()
    );
    assert!(updates.iter().all(|d| !d.reliable));
    assert!(
        updates
            .iter()
            .all(|d| items(d, &udp::SOCIAL_GAME_STATE_C) == vec![Item::Props])
    );
}

#[tokio::test]
async fn a_detach_of_the_current_link_ends_the_session_and_keeps_the_player() {
    let mut h = Harness::new().await;
    h.join();
    h.input(InstanceInput::UdpDetached {
        character: h.character,
        link: UdpLinkId(999),
    });
    let id = h.instance.player_id(h.character).unwrap();
    assert!(
        h.instance.udp_session(id).is_some(),
        "another link is ignored"
    );
    h.input(InstanceInput::UdpDetached {
        character: h.character,
        link: LINK,
    });
    assert!(h.instance.udp_session(id).is_none());
    assert_eq!(h.instance.player(id).unwrap().admission, h.admission);
}

/// G-P8-11 (b): after a restarted handshake the client's packets carry another client id. The session
/// takes it over with the first of them and writes it into its own (the client model checks each).
#[tokio::test]
async fn a_session_follows_the_client_id_of_its_link() {
    const NEW_ID: u8 = CLIENT_ID + 1;
    let mut h = Harness::new().await;
    h.join();
    h.client.client_id = NEW_ID;
    let before = h.client.datagrams;
    let datagram = h.client.packet(&[]);
    h.input(InstanceInput::Udp {
        character: h.character,
        link: LINK,
        client_id: NEW_ID,
        datagram: Bytes::from(datagram),
    });
    for _ in 0..10 {
        h.clock
            .advance(Duration::from_millis(1000 / u64::from(TICK_HZ)));
        h.tick();
    }
    assert!(h.client.datagrams > before, "vacuum guard");
    assert!(h.closed.is_empty());
}

#[tokio::test]
async fn a_refused_datagram_closes_the_link() {
    let mut h = Harness::new().await;
    h.join();
    assert!(h.closed.is_empty());
    // A client bunch with package map exports: only servers export (BunchServerPackageMapExports).
    let mut header = ue_client::header(h.pc());
    header.has_package_map_exports = true;
    let bunch = ro_net_ue::WireBunch::new(header, ro_net_ue::Bits::new()).unwrap();
    h.send(&[bunch]);
    assert_eq!(h.closed, [LINK]);
    let id = h.instance.player_id(h.character).unwrap();
    assert!(h.instance.udp_session(id).is_none());
}

#[tokio::test]
async fn an_undecodable_control_message_closes_the_link() {
    // The engine's ControlChannelMessageUnknown: a control bunch that does not decode.
    let mut h = Harness::new().await;
    h.join();
    let mut w = ro_bitstream::BitWriter::new();
    w.write_bits(u64::from(u8::MAX), u8::BITS);
    let bunch = h.client.control_raw(Bits::from_writer(w));
    h.send(&[bunch]);
    assert_eq!(h.closed, [LINK]);
    let id = h.instance.player_id(h.character).unwrap();
    assert!(h.instance.udp_session(id).is_none());
}

/// Phase 8 Task 14: a client that gives the connection up loses its link; its player stays until the
/// endpoint's timeout ends it with the ordinary leave and its final save
/// (`ro-game::endpoint` `a_lost_udp_link_ends_the_player`).
// covers: nmt:Abort nmt:Failure nmt:SecurityViolation
#[tokio::test]
async fn a_client_failure_message_ends_the_link_and_keeps_the_player() {
    use ro_protocol::nmt::{Abort, Failure, SecurityViolation};
    for msg in [
        NmtMessage::Abort(Abort {
            package_guid: ro_protocol::ue::Guid([1, 2, 3, 4]),
        }),
        NmtMessage::Failure(Failure {
            error_msg: FString::new("x"),
        }),
        NmtMessage::SecurityViolation(SecurityViolation {
            reason: FString::new("x"),
        }),
    ] {
        let mut h = Harness::new().await;
        h.join();
        assert!(h.closed.is_empty(), "vacuum guard");
        let bunch = h.client.control(std::slice::from_ref(&msg));
        h.send(&[bunch]);
        assert_eq!(h.closed, [LINK], "{msg:?}");
        let id = h.instance.player_id(h.character).unwrap();
        assert!(h.instance.udp_session(id).is_none());
        assert!(h.instance.player(id).is_some());
    }
}

/// Phase 8 Task 14: the class of an actor a client could not build is written once, as an error of ours;
/// without its controller the connection is broken, as in the engine.
// covers: nmt:ActorChannelFailure
#[tokio::test]
async fn an_actor_channel_failure_names_its_class() {
    use ro_protocol::nmt::ActorChannelFailure;
    let logs = Captured::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let mut h = Harness::new().await;
    h.join();
    let fail = |h: &mut Harness, channel: i32| {
        let msg = NmtMessage::ActorChannelFailure(ActorChannelFailure {
            channel_index: channel,
        });
        let bunch = h.client.control(&[msg]);
        h.send(&[bunch]);
    };
    let pawn = i32::try_from(h.pawn()).unwrap();
    for channel in [pawn, pawn, -1, 32_000] {
        fail(&mut h, channel);
    }
    assert!(h.closed.is_empty(), "a missing pawn does not end the link");
    let text = logs.text();
    assert_eq!(
        text.matches("could not build an actor").count(),
        1,
        "{text}"
    );
    assert!(text.contains("ModularPlayerCharacter_C"), "{text}");
    let controller = i32::try_from(h.pc()).unwrap();
    fail(&mut h, controller);
    assert_eq!(h.closed, [LINK]);
}

#[tokio::test]
async fn a_tcp_leave_closes_the_udp_link_and_frees_the_netguids() {
    let mut h = Harness::new().await;
    h.join();
    let guids = h.session_actor_guids();
    fn netguids(h: &Harness) -> &ro_net_ue::NetGuidCache {
        h.instance.zone().unwrap().netguids()
    }
    assert!(guids.iter().all(|g| netguids(&h).lookup(*g).is_some()));
    h.input(InstanceInput::PlayerLeave {
        character: h.character,
        admission: h.admission,
        reason: LeaveReason::Disconnected,
    });
    assert!(h.instance.player_id(h.character).is_none());
    assert_eq!(h.closed, [LINK], "the endpoint is told to forget the link");
    assert!(
        guids.iter().all(|g| netguids(&h).lookup(*g).is_none()),
        "the player's actors left the instance's NetGUID cache"
    );
}

/// The instance half of `ro_server_latency_seconds` (Phase 8 Task 6): a mark comes back in the tick that
/// took it, once, with the arrival it was given, and nothing else happens.
#[tokio::test]
async fn a_latency_mark_goes_back_in_the_tick_that_took_it() {
    use ro_game::instance::InstanceId;
    use ro_game::zone::LatencyProbe;
    let mut h = Harness::new().await;
    h.join();
    let (back, mut marks) = mpsc::channel(4);
    let arrived = h.clock.now();
    h.clock.advance(Duration::from_millis(20));
    h.input(InstanceInput::LatencyProbe(LatencyProbe::new(
        InstanceId(1),
        arrived,
        back,
    )));
    assert_eq!(
        marks.try_recv().unwrap(),
        OutboundDatagram::LatencyMark {
            instance: InstanceId(1),
            arrived,
        }
    );
    h.tick();
    assert!(marks.try_recv().is_err(), "one mark, one answer");
    assert!(h.closed.is_empty());
}
