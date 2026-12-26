//! The way home and the end of a room: once, whatever happens.

use super::*;

/// The way home the room's instance is told.
async fn way_home(
    queue: &mut mpsc::Receiver<InstanceInput>,
    character: CharacterId,
) -> (TransferIssued, RoomPlace) {
    match order(queue, character).await {
        RoomStep::Return { issued, place } => (issued, place),
        other => panic!("expected the way home, got {other:?}"),
    }
}

/// An arrived player and the queue of its room.
async fn inside(
    f: &Fixture,
    dorion: &mut mpsc::Receiver<InstanceInput>,
) -> (OpenedRoom, Player, mpsc::Receiver<InstanceInput>) {
    let room = f.open(dungeon()).await;
    let ali = f.player("Ali").await;
    let ali = f.arrive(room, ali, dorion).await;
    let queue = f.queue(room);
    (room, ali, queue)
}

#[tokio::test]
async fn return_lands_at_the_old_position() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let (room, ali, mut queue) = inside(&f, &mut dorion).await;
    assert!(f.keeper.close(room.run, EndReason::Completed).await);
    // The end is written before anybody goes.
    assert_eq!(f.ledger.end_of(room.run), Some(Some(EndReason::Completed)));
    assert_eq!(f.ledger.record(ali.character), None);
    let (issued, place) = way_home(&mut queue, ali.character).await;
    assert_eq!((issued.zone, issued.channel.get()), (DORION, 1));
    assert_eq!(issued.address, address(DORION_ENDPOINT));
    assert_eq!(place.position, OLD_PLACE);
    assert!(
        waiting(&mut queue).await.is_empty(),
        "it waits for its player"
    );
    ali.held.leave.report(SaveCommitted::Saved);
    let admitted = f
        .teleport(DORION_ENDPOINT, &ali.key, ali.character, &issued)
        .await
        .unwrap();
    assert!(admitted.room.is_none());
    // The last player is out: the instance stops, once.
    f.settle().await;
    let stops = waiting(&mut queue).await;
    assert_eq!(stops.len(), 1);
    assert!(matches!(stops[0], InstanceInput::Shutdown));
    f.closed
        .send(InstanceClosed {
            id: InstanceId(100 + room.key.room.unsigned_abs()),
            panicked: false,
            culprit: None,
        })
        .await
        .unwrap();
    assert_eq!(f.open_rooms().await, 0);
    f.settle().await;
    assert_eq!(f.ledger.end_of(room.run), Some(Some(EndReason::Completed)));
}

#[tokio::test]
async fn return_when_the_old_zone_is_full() {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 1).await;
    let (room, ali, mut queue) = inside(&f, &mut dorion).await;
    // Its old channel is taken meanwhile; the second one has a seat.
    let _taken = f.player("Kaan").await;
    let _second = f.channel(DORION, 2, DORION_2_ENDPOINT, 1).await;
    assert!(f.keeper.close(room.run, EndReason::Completed).await);
    let (issued, place) = way_home(&mut queue, ali.character).await;
    assert_eq!((issued.zone, issued.channel.get()), (DORION, 2));
    assert_eq!(place.position, OLD_PLACE);
}

#[tokio::test]
async fn return_when_every_channel_of_the_old_zone_is_full() {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 1).await;
    let _lunaskar = f.channel(LUNASKAR, 1, LUNASKAR_ENDPOINT, 1).await;
    let (room, ali, mut queue) = inside(&f, &mut dorion).await;
    let _taken = f.player("Kaan").await;
    assert!(f.keeper.close(room.run, EndReason::Completed).await);
    let (issued, place) = way_home(&mut queue, ali.character).await;
    assert_eq!(issued.zone, LUNASKAR);
    assert_eq!(place.position, FALLBACK);
}

/// P9-282 (T4b): a player whose stored row still names its old zone (a death match plays a prepared character,
/// whose save does not touch the row) arrives in the fallback zone at the fallback place, not refused as
/// "zone changed".
#[tokio::test]
async fn the_way_home_to_another_zone_sets_the_row_itself() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 1).await;
    let _lunaskar = f.channel(LUNASKAR, 1, LUNASKAR_ENDPOINT, 1).await;
    let (room, ali, mut queue) = inside(&f, &mut dorion).await;
    let _taken = f.player("Kaan").await;
    assert!(f.keeper.close(room.run, EndReason::Completed).await);
    let (issued, _) = way_home(&mut queue, ali.character).await;
    assert_eq!(issued.zone, LUNASKAR, "vacuum guard");
    ali.held.leave.report(SaveCommitted::Saved);
    f.settle().await;
    let admitted = f
        .teleport(LUNASKAR_ENDPOINT, &ali.key, ali.character, &issued)
        .await
        .unwrap();
    assert_eq!(admitted.row.zone_id, LUNASKAR.0);
    assert_eq!(admitted.row.position.as_vec3(), FALLBACK);
    assert!(admitted.room.is_none());
}

#[tokio::test]
async fn return_when_no_zone_takes_the_player() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 1).await;
    let (room, ali, mut queue) = inside(&f, &mut dorion).await;
    let _taken = f.player("Kaan").await;
    assert!(f.keeper.close(room.run, EndReason::Completed).await);
    let step = order(&mut queue, ali.character).await;
    // Dorion is full, the fallback zone is not served: the last answer counts.
    assert_eq!(step, RoomStep::Disconnect(TransferRefusal::ZoneNotServed));
    // Disconnected, saved at its old place, and in no room any more.
    ali.held.leave.report(SaveCommitted::Saved);
    f.settle().await;
    assert_eq!(f.ledger.record(ali.character), None);
    assert!(matches!(
        f.world
            .select(ali.account.id, &ali.key, ali.character)
            .await,
        Err(WorldError::ChannelsFull { zone: DORION })
    ));
}

#[tokio::test]
async fn a_player_who_leaves_goes_home_alone() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let (room, ali, mut queue) = inside(&f, &mut dorion).await;
    f.world.leave_room(ali.character).await.unwrap();
    let (issued, _) = way_home(&mut queue, ali.character).await;
    ali.held.leave.report(SaveCommitted::Saved);
    f.settle().await;
    assert_eq!(f.ledger.record(ali.character), None);
    assert_eq!(f.ledger.purse(ali.character), 0);
    assert_eq!(f.ledger.end_of(room.run), Some(None), "the room goes on");
    f.teleport(DORION_ENDPOINT, &ali.key, ali.character, &issued)
        .await
        .unwrap();
    assert_eq!(
        f.world.leave_room(ali.character).await,
        Err(RoomRefusal::NotInRoom)
    );
}

#[tokio::test]
async fn a_room_closed_twice_ends_once() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let (room, ali, mut queue) = inside(&f, &mut dorion).await;
    let kaan = f.player("Kaan").await;
    f.enter(room, &[&kaan]).await.unwrap();
    // An operator and the end of the time at once.
    let (first, second) = tokio::join!(
        f.keeper.close(room.run, EndReason::Completed),
        f.keeper.close(room.run, EndReason::Stopped)
    );
    assert!(first ^ second, "one of them ended it");
    assert!(!f.keeper.close(room.run, EndReason::Stopped).await);
    f.settle().await;
    // One way home, one entry back, one reason.
    let orders = waiting(&mut queue).await;
    assert_eq!(orders.len(), 1, "{orders:?}");
    assert_eq!(f.ledger.purse(ali.character), 0);
    assert_eq!(f.ledger.purse(kaan.character), 1);
    let reason = f.ledger.end_of(room.run).unwrap().unwrap();
    assert_eq!(
        reason,
        if first {
            EndReason::Completed
        } else {
            EndReason::Stopped
        }
    );
    // Its instance breaks down while it closes: still the same end.
    f.closed
        .send(InstanceClosed {
            id: ali.held.instance.id,
            panicked: true,
            culprit: None,
        })
        .await
        .unwrap();
    f.settle().await;
    assert_eq!(f.ledger.end_of(room.run), Some(Some(reason)));
    assert_eq!(f.ledger.purse(kaan.character), 1);
    // Nobody enters a room that ended.
    assert!(matches!(
        f.enter(room, &[&kaan]).await,
        Err(EnterRoomError::Record(EnterError::RoomEnded))
    ));
}

#[tokio::test]
async fn room_closes_when_a_player_never_leaves() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let (room, ali, mut queue) = inside(&f, &mut dorion).await;
    f.keeper.close(room.run, EndReason::Completed).await;
    let _ = way_home(&mut queue, ali.character).await;
    f.clock.advance(Duration::from_millis(29_999));
    f.settle().await;
    assert!(waiting(&mut queue).await.is_empty());
    f.clock.advance(Duration::from_millis(1));
    f.settle().await;
    f.settle().await;
    let stops = waiting(&mut queue).await;
    assert_eq!(stops.len(), 1);
    assert!(matches!(stops[0], InstanceInput::Shutdown));
}

#[tokio::test]
async fn empty_room_closes_after_grace() {
    let mut f = fixture();
    let _dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let mut queue = f.queue(room);
    f.clock.advance(Duration::from_millis(119_999));
    f.settle().await;
    assert_eq!(f.ledger.end_of(room.run), Some(None));
    f.clock.advance(Duration::from_millis(1));
    f.settle().await;
    assert_eq!(f.ledger.end_of(room.run), Some(Some(EndReason::Empty)));
    assert!(matches!(next(&mut queue).await, InstanceInput::Shutdown));
    let ali = f.player("Ali").await;
    assert!(f.enter(room, &[&ali]).await.is_err());
    assert_eq!(f.ledger.purse(ali.character), 1);
}

#[tokio::test]
async fn a_dungeon_whose_players_all_lost_their_connection_closes_after_grace() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let (room, ali, _queue) = inside(&f, &mut dorion).await;
    ali.held.leave.report(SaveCommitted::Saved);
    f.settle().await;
    f.clock.advance(Duration::from_secs(120));
    f.settle().await;
    f.settle().await;
    assert_eq!(f.ledger.end_of(room.run), Some(Some(EndReason::Empty)));
    assert_eq!(f.ledger.record(ali.character), None);
    let selection = f.select(&ali.account, &ali.key, ali.character).await;
    assert_eq!(selection.zone, DORION);
}

/// Phase 7 Task 33 (acceptance): 100 rooms opened and closed one after another leak nothing. The server takes one
/// room at a time, so a room whose slot is not given back would refuse the next one. Every second room is closed by
/// its keeper, the others end empty after the grace; each instance stops once and leaves World's list, and every
/// record has its end.
#[tokio::test]
async fn a_hundred_rooms_open_and_close_without_a_leak() {
    const ROOMS: usize = 100;
    let limits = RoomLimits {
        maximum_open_rooms: 1,
        ..RoomLimits::default()
    };
    let grace = limits.empty_room_grace;
    let mut f = fixture_with(limits);
    let _dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let mut stopped = 0;
    for n in 0..ROOMS {
        let room = f.open(dungeon()).await;
        assert_eq!(f.open_rooms().await, 1, "room {n}");
        let mut queue = f.queue(room);
        let reason = if n % 2 == 0 {
            assert!(f.keeper.close(room.run, EndReason::Completed).await);
            EndReason::Completed
        } else {
            f.clock.advance(grace);
            EndReason::Empty
        };
        f.settle().await;
        assert!(
            matches!(next(&mut queue).await, InstanceInput::Shutdown),
            "room {n} stops"
        );
        stopped += 1;
        // The fake spawner's instance number (`FakeRooms`).
        let id = ro_game::instance::InstanceId(100 + room.key.room.unsigned_abs());
        f.closed
            .send(InstanceClosed {
                id,
                panicked: false,
                culprit: None,
            })
            .await
            .unwrap();
        f.settle().await;
        assert_eq!(f.open_rooms().await, 0, "room {n} is gone");
        assert_eq!(f.ledger.end_of(room.run), Some(Some(reason)), "room {n}");
        assert!(
            waiting(&mut queue).await.is_empty(),
            "room {n}: stopped once"
        );
    }
    assert_eq!(stopped, ROOMS);
    assert_eq!(f.ledger.ends().len(), ROOMS);
    assert!(
        f.ledger.ends().iter().all(Option::is_some),
        "every record ended"
    );
}
