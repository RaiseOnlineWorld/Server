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
