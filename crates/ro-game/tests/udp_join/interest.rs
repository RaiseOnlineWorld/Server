//! Interest management readiness on a real UDP session (Task 14, plan review T14-2; review I-1, I-2).

use super::*;

// ------------------------------------------------------------------------------------------------
// Interest management readiness on a real UDP session (Task 14, plan review T14-2; review I-1, I-2)
// ------------------------------------------------------------------------------------------------

/// Interest management with test values: 80 m pawn radius (R-01), an update every tick.
fn interest_setup() -> ro_game::instance::InterestSetup {
    use ro_game::instance::{InterestRadii, InterestSetup, OpenBudget};
    use ro_game::interest::{InterestConfig, InterestRadius};
    InterestSetup {
        config: InterestConfig {
            cell_size_cm: 8000,
            hysteresis_pct: 10,
            max_visible: 100,
            update_every_ticks: 1,
        },
        budget: OpenBudget {
            per_connection_per_tick: 8,
        },
        relevant_timeout_ms: 0,
        radii: InterestRadii {
            player_pawn: InterestRadius { enter_cm: 8000 },
            level_classes: std::collections::BTreeMap::new(),
            dynamic_classes: std::collections::BTreeMap::new(),
        },
    }
}

/// A second UDP connection of the harness player on `link` (a reconnect); the receiver of its
/// datagrams is returned and must be kept.
fn reattach(h: &mut Harness, link: UdpLinkId) -> mpsc::Receiver<OutboundDatagram> {
    let (tx, rx) = mpsc::channel(4096);
    let mut client = Client::new(CLIENT_ID, SEQUENCES.server, SEQUENCES.client);
    let mut conn = UeConnection::new(CLIENT_ID, SEQUENCES, h.clock.now());
    let hello = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })]);
    conn.on_datagram(&client.packet(&[hello]), h.clock.now())
        .unwrap();
    h.input(InstanceInput::UdpAttach(Box::new(UdpAttach {
        character: h.character,
        admission: h.admission,
        link,
        addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 50_001)),
        conn: Box::new(conn),
        out: tx,
    })));
    rx
}

/// A connectionless test player next to the harness player, ready to view.
fn neighbour(h: &mut Harness) -> ro_game::unit::PlayerId {
    use ro_game::effect::Effect;
    let a = h.instance.player_id(h.character).unwrap();
    let at = ro_game::unit::AsUnit::unit(h.instance.player(a).unwrap()).position;
    let mut player = common::player(&common::warrior_row(), 1);
    player.character = CharacterId(h.character.0 + 1000);
    player.unit.position = at + glam::Vec3::new(100.0, 0.0, 0.0);
    let b = h
        .instance
        .add_player(player, AdmissionId::new(9_999))
        .unwrap();
    h.instance.apply(&mut vec![Effect::ViewReady { viewer: b }]);
    b
}

fn ready(h: &Harness) -> bool {
    let id = h.instance.player_id(h.character).unwrap();
    h.instance.player(id).unwrap().is_view_ready()
}

#[tokio::test]
async fn a_joined_session_makes_the_player_a_ready_viewer() {
    let mut h = Harness::new().await;
    h.instance.set_interest(interest_setup()).unwrap();
    let b = neighbour(&mut h);
    let a = h.instance.player_id(h.character).unwrap();
    h.tick();
    assert!(!ready(&h), "welcomed, not joined");
    // B sees A all the same: a viewer that is not ready is still a subject.
    let observers = h.instance.observers().unwrap();
    assert_eq!(
        observers.observers_of(ro_game::unit::UnitRef::Player(a)),
        &[b]
    );
    assert!(
        observers
            .observers_of(ro_game::unit::UnitRef::Player(b))
            .is_empty()
    );

    h.join(); // the join is written in this tick's replicate phase
    assert!(
        !ready(&h),
        "compute saw the session before its join was written"
    );
    h.tick(); // compute proposes ViewReady from the joined session
    assert!(ready(&h));
    h.tick(); // the first update of the ready viewer
    assert!(
        h.instance
            .player(a)
            .unwrap()
            .visible()
            .contains(ro_game::unit::UnitRef::Player(b))
    );
}

#[tokio::test]
async fn a_reattach_or_detach_resets_the_viewer_and_the_observer_index() {
    use ro_game::unit::UnitRef;
    let mut h = Harness::new().await;
    h.instance.set_interest(interest_setup()).unwrap();
    let b = neighbour(&mut h);
    let a = h.instance.player_id(h.character).unwrap();
    h.join();
    h.tick();
    h.tick();
    assert!(
        h.instance
            .player(a)
            .unwrap()
            .visible()
            .contains(UnitRef::Player(b))
    );
    assert_eq!(
        h.instance
            .observers()
            .unwrap()
            .observers_of(UnitRef::Player(b)),
        &[a]
    );

    // A reconnect: A sees nothing and observes nobody; B still sees A.
    let _second = reattach(&mut h, UdpLinkId(78));
    assert!(!ready(&h));
    assert!(h.instance.player(a).unwrap().visible().is_empty());
    assert!(h.instance.player(a).unwrap().pending_appears().is_empty());
    let observers = h.instance.observers().unwrap();
    assert!(observers.observers_of(UnitRef::Player(b)).is_empty());
    assert_eq!(observers.observers_of(UnitRef::Player(a)), &[b]);
    let pairs: Vec<_> = observers.pairs().collect();
    assert_eq!(pairs, vec![(UnitRef::Player(a), b)]);
    // The new session has not joined: A stays not ready over the next ticks.
    h.tick();
    h.tick();
    assert!(!ready(&h));
    assert!(h.instance.player(a).unwrap().visible().is_empty());

    // A detach of the new link keeps it reset.
    h.input(InstanceInput::UdpDetached {
        character: h.character,
        link: UdpLinkId(78),
    });
    h.tick();
    assert!(!ready(&h));
    assert!(h.instance.player(a).unwrap().visible().is_empty());
    assert!(
        h.instance
            .observers()
            .unwrap()
            .observers_of(UnitRef::Player(b))
            .is_empty()
    );
}

#[tokio::test]
async fn a_reconnect_in_the_tick_the_join_completes_stays_not_ready() {
    // Review I-1: compute proposes ViewReady from the joined session, but an attach earlier in the
    // same apply replaced that session; the viewer must not become ready on the new, unjoined one.
    let mut h = Harness::new().await;
    h.instance.set_interest(interest_setup()).unwrap();
    let _b = neighbour(&mut h);
    h.join();
    assert!(!ready(&h));
    let _second = reattach(&mut h, UdpLinkId(78));
    assert!(!ready(&h), "ViewReady checked again at apply time");
    let a = h.instance.player_id(h.character).unwrap();
    for _ in 0..3 {
        h.tick();
        assert!(!ready(&h));
        assert!(h.instance.player(a).unwrap().visible().is_empty());
    }
}

#[tokio::test]
async fn a_detach_in_the_tick_the_join_completes_stays_not_ready() {
    let mut h = Harness::new().await;
    h.instance.set_interest(interest_setup()).unwrap();
    let _b = neighbour(&mut h);
    h.join();
    h.input(InstanceInput::UdpDetached {
        character: h.character,
        link: LINK,
    });
    assert!(!ready(&h));
    h.tick();
    assert!(!ready(&h));
    let a = h.instance.player_id(h.character).unwrap();
    assert!(h.instance.player(a).unwrap().visible().is_empty());
}

/// Follow-up 41b: a client field whose index names no RPC of the class (a violation, as before)
/// is written with its hex: it comes from the player's own client and has no record whose marks
/// could forbid it.
#[tokio::test]
async fn an_unknown_rpc_index_is_written_with_its_hex() {
    let (mut h, rx) = wired().await;
    h.join();
    drain(&rx);
    let class = pc_class();
    let bound = u32::from(class.net_field_count.unwrap());
    let index = (0..bound)
        .find(|i| ro_net_ue::rpc::rpc_info(class.name, *i).is_none())
        .expect("a field index that is no RPC");
    let mut field = ro_bitstream::BitWriter::new();
    field.write_int_wrapped(index, bound + 1);
    field.write_int_packed(16);
    field.write_bits(0xbeef, 16);
    h.pc_call(&[field]);
    let events = drain(&rx);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(
        events[0].throttle_key(),
        format!("?:rpc:MMOPlayerController_C:Some({index})")
    );
    let line = format_event(&events[0]);
    assert_eq!(
        line,
        format!(
            "[RPC-IN rec=? impl=unknown phase=? peer=char:{} outcome=refused \
             class=MMOPlayerController_C object=actor idx={index} bits=16 len=2 hex=efbe]",
            h.character.0
        )
    );
}
