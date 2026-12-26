//! The way in: rooms side by side, limits, a group, and the entries that are given back.

use super::*;

#[tokio::test]
async fn two_rooms_share_one_endpoint() {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let (a, b) = (f.open(dungeon()).await, f.open(war()).await);
    assert_ne!(a.key, b.key);
    let ali = f.player("Ali").await;
    let ali = f.arrive(a, ali, &mut dorion).await;
    let kaan = f.player("Kaan").await;
    let kaan = f.arrive(b, kaan, &mut dorion).await;
    for (player, room, kind) in [(&ali, a, RoomType::Dungeon), (&kaan, b, RoomType::Event)] {
        assert_eq!(
            player.held.instance.id,
            InstanceId(100 + room.key.room.unsigned_abs())
        );
        let seat = player.held.room.unwrap();
        assert_eq!(
            (seat.run, seat.key, seat.event),
            (room.run, room.key, EVENT)
        );
        assert_eq!(seat.team, NonZeroU8::new(2));
        assert_eq!(seat.wire_room_type(), kind);
        assert_eq!(
            seat.wire_event_id(),
            12,
            "a provisional number is never sent"
        );
        // It enters at the room's start and is saved where it came from.
        assert_eq!(player.held.row.zone_id, ROOM_ZONE.0);
        assert_eq!(player.held.row.position.as_vec3(), START);
        assert_eq!(seat.home.zone, DORION);
        assert_eq!(seat.home.place.position, OLD_PLACE);
        assert_eq!(seat.home.place.rotation_yaw, OLD_YAW);
        assert!(f.ledger.record(player.character).unwrap().arrived);
        assert_eq!(f.ledger.purse(player.character), 0);
    }
}

#[tokio::test]
async fn hash_of_room_a_never_enters_room_b() {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let (a, b) = (f.open(dungeon()).await, f.open(dungeon()).await);
    let (ali, kaan) = (f.player("Ali").await, f.player("Kaan").await);
    f.enter(a, &[&ali]).await.unwrap();
    let RoomStep::Enter(for_ali) = order(&mut dorion, ali.character).await else {
        panic!("expected the order to enter");
    };
    f.enter(b, &[&kaan]).await.unwrap();
    // Kaan presents Ali's hash; Ali's hash at another endpoint: both refused, neither used up.
    assert!(matches!(
        f.teleport(ROOM_ENDPOINT, &kaan.key, kaan.character, &for_ali)
            .await,
        Err(WorldError::CredentialRejected { .. })
    ));
    assert!(matches!(
        f.teleport(DORION_ENDPOINT, &ali.key, ali.character, &for_ali)
            .await,
        Err(WorldError::CredentialRejected { .. })
    ));
    ali.held.leave.report(SaveCommitted::Saved);
    let admitted = f
        .teleport(ROOM_ENDPOINT, &ali.key, ali.character, &for_ali)
        .await
        .unwrap();
    assert_eq!(admitted.room.unwrap().run, a.run);
}

#[tokio::test]
async fn a_room_is_no_channel() {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    // It gets the messages every instance gets, and stands in no list of channels.
    assert_eq!(f.world.instances().await.unwrap().len(), 2);
    let overview = f.world.overview().await.unwrap();
    assert_eq!(overview.instances.len(), 1);
    assert_eq!(overview.instances[0].zone_id, DORION.0);
    let views = f.world.rooms().await.unwrap();
    assert_eq!(views.len(), 1);
    assert_eq!((views[0].run, views[0].key), (room.run, room.key));
    // No gate leads into it.
    let ali = f.player("Ali").await;
    f.world
        .request_transfer(zone_transfer(&ali, ROOM_ZONE))
        .await
        .unwrap();
    let outcome = loop {
        if let InstanceInput::Transfer(answer) = next(&mut dorion).await {
            break answer.outcome;
        }
    };
    assert_eq!(outcome, Err(TransferRefusal::ZoneNotServed));
}

#[tokio::test]
async fn room_limit_refuses_entry() {
    let f = fixture_with(RoomLimits {
        maximum_open_rooms: 2,
        ..RoomLimits::default()
    });
    let (_a, _b) = (f.open(dungeon()).await, f.open(dungeon()).await);
    let refused = f.keeper.open(dungeon()).await;
    assert!(matches!(
        refused,
        Err(OpenRoomError::Refused(RoomRefusal::TooManyRooms))
    ));
    // Nothing of the third is left: its record is ended and its instance told to stop.
    assert_eq!(f.ledger.ends(), [None, None, Some(EndReason::Cancelled)]);
    let mut third = f.rooms.0.lock().unwrap().remove(&3).unwrap();
    assert!(matches!(next(&mut third).await, InstanceInput::Shutdown));
}

#[tokio::test]
async fn a_zone_without_a_wire_number_does_not_open() {
    let f = fixture();
    let refused = f
        .keeper
        .open(RoomPlan {
            zone: ZoneId(-1),
            ..war()
        })
        .await;
    assert!(matches!(
        refused,
        Err(OpenRoomError::Refused(RoomRefusal::NoWireNumber(ZoneId(
            -1
        ))))
    ));
    assert!(f.ledger.ends().is_empty());
}

#[tokio::test]
async fn a_room_without_an_endpoint_leaves_no_open_record() {
    let f = fixture();
    let refused = f
        .keeper
        .open(RoomPlan {
            zone: LUNASKAR,
            ..war()
        })
        .await;
    assert!(matches!(
        refused,
        Err(OpenRoomError::Spawn(RoomSpawnError::NoEndpoint(LUNASKAR)))
    ));
    assert_eq!(f.ledger.ends(), [Some(EndReason::Cancelled)]);
}

#[tokio::test]
async fn a_full_room_takes_nobody_of_the_group() {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f
        .open(RoomPlan {
            capacity: 1,
            ..dungeon()
        })
        .await;
    let (ali, kaan) = (f.player("Ali").await, f.player("Kaan").await);
    let refused = f.enter(room, &[&ali, &kaan]).await;
    assert!(matches!(
        refused,
        Err(EnterRoomError::Refused(RoomRefusal::Full))
    ));
    for player in [&ali, &kaan] {
        assert_eq!(f.ledger.purse(player.character), 1, "paid back");
        assert_eq!(f.ledger.record(player.character), None);
    }
    assert!(waiting(&mut dorion).await.is_empty());
}

#[tokio::test]
async fn who_cannot_pay_keeps_the_whole_group_outside() {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let (ali, kaan) = (f.player("Ali").await, f.player("Kaan").await);
    f.ledger.fill_purse(kaan.character, 0);
    let refused = f.enter(room, &[&ali, &kaan]).await;
    assert!(matches!(
        refused,
        Err(EnterRoomError::Record(EnterError::NotPaid(c))) if c == kaan.character
    ));
    assert_eq!(f.ledger.purse(ali.character), 1);
    assert_eq!(f.ledger.record(ali.character), None);
    assert!(waiting(&mut dorion).await.is_empty());
}

#[tokio::test]
async fn unused_entry_is_released_with_its_charge() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let ali = f.player("Ali").await;
    f.enter(room, &[&ali]).await.unwrap();
    assert_eq!(f.ledger.purse(ali.character), 0);
    let RoomStep::Enter(issued) = order(&mut dorion, ali.character).await else {
        panic!("expected the order to enter");
    };
    ali.held.leave.report(SaveCommitted::Saved);
    // One millisecond before the credential ends nothing comes back.
    f.clock.advance(TTL - Duration::from_millis(1));
    f.settle().await;
    assert_eq!(f.ledger.purse(ali.character), 0);
    f.clock.advance(Duration::from_millis(1));
    f.settle().await;
    f.settle().await;
    assert_eq!(f.ledger.purse(ali.character), 1, "back, and once");
    assert_eq!(f.ledger.record(ali.character), None);
    // The late client is refused, and the next login leads to the old zone.
    assert!(
        f.teleport(ROOM_ENDPOINT, &ali.key, ali.character, &issued)
            .await
            .is_err()
    );
    let selection = f.select(&ali.account, &ali.key, ali.character).await;
    assert_eq!(selection.zone, DORION);
}

#[tokio::test]
async fn an_arrival_after_the_release_is_refused() {
    // The release and the arrival meet in the database: whoever comes second finds nothing.
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let ali = f.player("Ali").await;
    f.enter(room, &[&ali]).await.unwrap();
    let RoomStep::Enter(issued) = order(&mut dorion, ali.character).await else {
        panic!("expected the order to enter");
    };
    f.keeper
        .write(RoomNotice::EntryUnused {
            run: room.run,
            character: ali.character,
        })
        .await;
    assert_eq!(f.ledger.purse(ali.character), 1);
    ali.held.leave.report(SaveCommitted::Saved);
    assert!(matches!(
        f.teleport(ROOM_ENDPOINT, &ali.key, ali.character, &issued)
            .await,
        Err(WorldError::InstanceGone)
    ));
    assert_eq!(f.ledger.purse(ali.character), 1, "neither used nor doubled");
    let selection = f.select(&ali.account, &ali.key, ali.character).await;
    assert_eq!(selection.zone, DORION);
}

#[tokio::test]
async fn nobody_enters_when_one_of_the_party_is_on_its_way_elsewhere() {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let _lunaskar = f.channel(LUNASKAR, 1, LUNASKAR_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let party = [
        f.player("Ali").await,
        f.player("Kaan").await,
        f.player("Can").await,
    ];
    f.world
        .request_transfer(zone_transfer(&party[2], LUNASKAR))
        .await
        .unwrap();
    let refused = f.enter(room, &[&party[0], &party[1], &party[2]]).await;
    assert!(matches!(
        refused,
        Err(EnterRoomError::Refused(RoomRefusal::NotReady(c))) if c == party[2].character
    ));
    for player in &party {
        assert_eq!(f.ledger.purse(player.character), 1);
        assert_eq!(f.ledger.record(player.character), None);
    }
    assert!(waiting(&mut dorion).await.is_empty(), "nobody was moved");
}

#[tokio::test]
async fn one_who_goes_elsewhere_gets_its_entry_back_and_the_others_enter() {
    // The third took a gate in the same moment: its instance keeps the gate and drops the room's order,
    // and World hears of the gate after the entry was issued.
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let _lunaskar = f.channel(LUNASKAR, 1, LUNASKAR_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let (ali, kaan, can) = (
        f.player("Ali").await,
        f.player("Kaan").await,
        f.player("Can").await,
    );
    f.enter(room, &[&ali, &kaan, &can]).await.unwrap();
    f.world
        .request_transfer(zone_transfer(&can, LUNASKAR))
        .await
        .unwrap();
    f.settle().await;
    assert_eq!(f.ledger.purse(can.character), 1, "paid back at once");
    assert_eq!(f.ledger.record(can.character), None);
    // The other two are inside, their entries spent.
    let mut issued = BTreeMap::new();
    while issued.len() < 3 {
        if let InstanceInput::Room(order) = next(&mut dorion).await
            && let RoomStep::Enter(step) = order.step
        {
            issued.insert(order.character, step);
        }
    }
    for player in [ali, kaan] {
        player.held.leave.report(SaveCommitted::Saved);
        let admitted = f
            .teleport(
                ROOM_ENDPOINT,
                &player.key,
                player.character,
                &issued[&player.character],
            )
            .await
            .unwrap()
            .hand_over();
        assert_eq!(admitted.room.unwrap().run, room.run);
        assert_eq!(f.ledger.purse(player.character), 0);
        // Kept in the room until the end of the test.
        std::mem::forget(admitted.leave);
    }
    // The third one's room credential is dead.
    can.held.leave.report(SaveCommitted::Saved);
    assert!(
        f.teleport(
            ROOM_ENDPOINT,
            &can.key,
            can.character,
            &issued[&can.character]
        )
        .await
        .is_err()
    );
}

fn zone_transfer(player: &Player, zone: ZoneId) -> TransferRequest {
    TransferRequest {
        character: player.character,
        admission: player.held.admission,
        zone,
        channel: None,
        kind: TransferKind::Zone,
    }
}

/// K349 (RE 76f35af1e: the official snowball room is `TeleportUserSucces` zone 18501, `ZoneKanalID` 6, and the
/// client names it "SnowWar-18501"): the entry of a room tells the client the zone's own number and the channel of
/// the endpoint row that serves the zone, never the number of that channel (zone + channel - 1).
#[tokio::test]
async fn a_room_is_told_by_its_zone_number_and_its_endpoint_channel() {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let ali = f.player("Ali").await;
    f.enter(room, &[&ali]).await.unwrap();
    let RoomStep::Enter(issued) = order(&mut dorion, ali.character).await else {
        panic!("expected the order to enter");
    };
    assert_eq!(
        (issued.zone, issued.wire_zone, issued.channel),
        (ROOM_ZONE, ROOM_ZONE, ROOM_CHANNEL)
    );
}
