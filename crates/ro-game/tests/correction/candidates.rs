//! Correction candidates (Phase 2 Task 37, R-04): the entity writes each candidate, the development
//! input reaches the client and places the unit, a player without a connection gets nothing.

use super::*;

#[test]
fn each_candidate_is_written_by_the_entity() {
    let player = player_at(5, Vec3::new(100.0, 200.0, 300.0), 90.0);
    let actor_id = player.actor_id.get();
    let target = Vec3::new(400.0, 200.0, 310.0);

    // s2c 0x05: the target location, the player's facing as FRotator(0, yaw, 0)::Quaternion() with
    // the live server's signs, the identity scale, the given selector.
    let TcpMessage::ActorInitTransform(t) =
        player.correction_candidate(CorrectionCandidate::Transform0x05, 3, target)
    else {
        panic!("transform_0x05 writes s2c 0x05");
    };
    assert_eq!(t.actor_kind, 3);
    assert_eq!(t.actor_id, actor_id);
    assert_eq!(
        (t.location_x, t.location_y, t.location_z),
        (400.0, 200.0, 310.0)
    );
    let half = 45.0_f64.to_radians();
    assert_eq!(t.rotation_x.to_bits(), 0.0_f64.to_bits());
    assert_eq!(t.rotation_y.to_bits(), (-0.0_f64).to_bits());
    assert_eq!(t.rotation_z, half.sin());
    assert_eq!(t.rotation_w, half.cos());
    assert_eq!((t.scale_x, t.scale_y, t.scale_z), (1.0, 1.0, 1.0));
    let msg = TcpMessage::ActorInitTransform(t);
    assert_eq!(round_trip(&msg), msg);
    assert!(framing(&msg).is_some(), "0x05 has its catalog frame kind");

    // What the command offers: only 0x05; the others wait for the catalog (Tasks 15/16).
    assert_eq!(
        lookup("transform_0x05"),
        CandidateLookup::Offered(CorrectionCandidate::Transform0x05)
    );
    for name in [
        FACING_0X02_01,
        CLIENT_ADJUST_POSITION,
        MULTICAST_RESET_LOCATION,
        CLIENT_SET_LOCATION,
    ] {
        assert!(
            matches!(lookup(name), CandidateLookup::NotOffered(why) if why.contains("catalog")),
            "{name}"
        );
    }
    assert_eq!(lookup("teleport"), CandidateLookup::Unknown);
    for candidate in CorrectionCandidate::ALL {
        assert_eq!(
            CorrectionCandidate::from_name(candidate.name()),
            Some(candidate)
        );
    }
}

#[tokio::test]
async fn the_candidate_reaches_the_client_and_places_the_unit() {
    let mut zone = zone_join::zone_with_player(setup(), FIRST_ACTOR_ID, START_MS).await;
    let id = zone.instance.player_id(zone.character).unwrap();
    zone.clock.advance(Duration::from_secs(3));
    let target = Vec3::new(600.0, 200.0, 300.0);
    let expected = zone
        .instance
        .player(id)
        .unwrap()
        .player
        .correction_candidate(CorrectionCandidate::Transform0x05, 1, target);

    let (input, mut answer) = dev_input(zone.character, 1, target);
    zone.inbound.try_send(input).unwrap();
    zone.instance.tick(zone.clock.now());

    // The client reads exactly the entity's message on its connection.
    assert_eq!(zone.tcp.recv().await, expected);
    let actor_id = zone.instance.player(id).unwrap().player.actor_id.get();
    assert_eq!(
        answer.try_recv().unwrap(),
        DevSendOutcome::Sent { actor_id }
    );
    let placed = zone.instance.player(id).unwrap();
    assert_eq!(placed.unit().position, target);
    assert_eq!(placed.speed_anchor().position, target);
    assert_eq!(placed.speed_anchor().at, zone.clock.now());

    // A character that is not here: nothing changes, the answer says so.
    let (input, mut answer) = dev_input(CharacterId(77), 3, Vec3::ZERO);
    zone.inbound.try_send(input).unwrap();
    zone.instance.tick(zone.clock.now());
    assert_eq!(answer.try_recv().unwrap(), DevSendOutcome::NotHere);
    assert_eq!(
        zone.instance.unit(UnitRef::Player(id)).unwrap().position,
        target
    );
}

/// Records the effects compute proposed before the systems ran (systems run last and see them).
struct Recorder(Arc<Mutex<Vec<Effect>>>);

impl System for Recorder {
    fn name(&self) -> &'static str {
        "recorder"
    }

    fn run(&self, _instance: &Instance, _now: std::time::Instant, out: &mut Vec<Effect>) {
        self.0.lock().unwrap().extend(out.iter().cloned());
    }
}

#[test]
fn a_player_without_a_connection_gets_nothing_and_keeps_its_position() {
    // Review I-2: nothing could reach its client, so neither the message nor the position set is
    // proposed, and the answer says NoConnection (the command then refuses).
    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
    let (tx, rx) = mpsc::channel(16);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut deps = zone_join::instance_deps(clock.clone() as Arc<dyn Clock>, FIRST_ACTOR_ID);
    deps.systems = vec![Box::new(Recorder(seen.clone()))];
    let def = InstanceDef {
        name: "correction".to_owned(),
        zone: ZoneId(common::DORION),
        channel: 1,
    };
    let mut instance = Instance::new(InstanceId(2), def, deps, rx);
    let start = Vec3::new(100.0, 200.0, 300.0);
    let id = instance
        .add_player(player_at(5, start, 0.0), AdmissionId::new(5))
        .unwrap();
    let anchor = *instance.player(id).unwrap().speed_anchor();
    clock.advance(Duration::from_secs(3));

    let (input, mut answer) = dev_input(CharacterId(5), 3, Vec3::new(10.0, 20.0, 30.0));
    tx.try_send(input).unwrap();
    instance.tick(clock.now());

    let effects = seen.lock().unwrap().clone();
    assert_eq!(effects.len(), 1, "{effects:?}");
    assert!(matches!(effects[0], Effect::DevReply { .. }));
    assert_eq!(answer.try_recv().unwrap(), DevSendOutcome::NoConnection);
    let placed = instance.player(id).unwrap();
    assert_eq!(placed.unit().position, start);
    assert_eq!(*placed.speed_anchor(), anchor);
}
