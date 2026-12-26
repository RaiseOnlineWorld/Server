//! A lost connection: who comes back into the room, for how long, and what a restart or a broken room
//! leaves.

use super::*;

/// Loses the connection of `player`: its instance saved it and reports the leave.
fn disconnect(player: Player) -> (AccountRow, SessionKey, CharacterId) {
    player.held.leave.report(SaveCommitted::Saved);
    (player.account, player.key, player.character)
}

#[tokio::test]
async fn relogin_returns_to_the_living_dungeon() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let ali = f.player("Ali").await;
    let ali = f.arrive(room, ali, &mut dorion).await;
    let (account, key, character) = disconnect(ali);
    f.clock.advance(Duration::from_secs(100));
    f.settle().await;
    assert!(
        f.ledger.record(character).unwrap().arrived,
        "the place stands"
    );
    let selection = f.select(&account, &key, character).await;
    assert_eq!(selection.zone, ROOM_ZONE);
    assert_eq!(selection.zone_endpoint, ROOM_ENDPOINT);
    let back = f
        .login(ROOM_ENDPOINT, &key, character)
        .await
        .unwrap()
        .hand_over();
    let seat = back.room.unwrap();
    assert_eq!((seat.run, seat.team), (room.run, NonZeroU8::new(2)));
    assert_eq!(seat.home.zone, DORION);
    assert_eq!(seat.home.place.position, OLD_PLACE);
    assert_eq!(
        f.ledger.purse(character),
        0,
        "no second price, nothing back"
    );
}

#[tokio::test]
async fn expired_reentry_returns_nothing() {
    // Enter, play, close the client, log in and close it again on the way: the entry stays spent.
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let ali = f.player("Ali").await;
    let ali = f.arrive(room, ali, &mut dorion).await;
    let (account, key, character) = disconnect(ali);
    assert_eq!(f.select(&account, &key, character).await.zone, ROOM_ZONE);
    f.clock.advance(TTL);
    f.settle().await;
    assert_eq!(f.ledger.purse(character), 0);
    assert!(f.ledger.record(character).is_some());
    assert_eq!(f.select(&account, &key, character).await.zone, ROOM_ZONE);
}

#[tokio::test]
async fn back_within_sixty_seconds_keeps_the_place() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(war()).await;
    let ali = f.player("Ali").await;
    let ali = f.arrive(room, ali, &mut dorion).await;
    let (account, key, character) = disconnect(ali);
    f.world.sweep_rooms().await.unwrap();
    f.clock.advance(Duration::from_millis(59_999));
    f.settle().await;
    assert_eq!(f.select(&account, &key, character).await.zone, ROOM_ZONE);
    let back = f.login(ROOM_ENDPOINT, &key, character).await.unwrap();
    assert_eq!(back.room.unwrap().run, room.run);
}

#[tokio::test]
async fn later_than_sixty_seconds_is_a_leave() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(war()).await;
    let ali = f.player("Ali").await;
    let ali = f.arrive(room, ali, &mut dorion).await;
    let (account, key, character) = disconnect(ali);
    f.world.sweep_rooms().await.unwrap();
    f.clock.advance(Duration::from_secs(60));
    // Also when nobody swept yet: the selection itself looks at the time.
    assert_eq!(f.select(&account, &key, character).await.zone, DORION);
    f.settle().await;
    assert_eq!(f.ledger.record(character), None);
    assert_eq!(f.ledger.purse(character), 0, "nothing comes back");
    let admitted = f.login(DORION_ENDPOINT, &key, character).await.unwrap();
    assert!(admitted.room.is_none());
    assert_eq!(admitted.row.position.as_vec3(), OLD_PLACE);
}

#[tokio::test]
async fn boot_returns_only_charges_of_players_who_never_arrived() {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let inside = f.player("Ali").await;
    let inside = f.arrive(room, inside, &mut dorion).await;
    let on_the_way = f.player("Kaan").await;
    f.enter(room, &[&on_the_way]).await.unwrap();
    // The server stops here.
    let (f, released) = f.restart().await;
    assert_eq!(
        released,
        ReleasedRooms {
            rooms: 1,
            arrived: 1,
            unused: 1,
            leftover: 0
        }
    );
    assert_eq!(f.ledger.end_of(room.run), Some(Some(EndReason::ServerStop)));
    assert_eq!(f.ledger.purse(inside.character), 0);
    assert_eq!(f.ledger.purse(on_the_way.character), 1);
    // Both are free to enter the game at their old places.
    let _dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    for player in [&inside, &on_the_way] {
        assert_eq!(f.ledger.record(player.character), None);
        let key = f
            .world
            .open_session(SessionAccount::from(&player.account))
            .await
            .unwrap();
        let selection = f.select(&player.account, &key, player.character).await;
        assert_eq!(selection.zone, DORION);
    }
    // A second boot finds nothing to do and gives nothing back again.
    let (f, again) = f.restart().await;
    assert_eq!(again, ReleasedRooms::default());
    assert_eq!(f.ledger.purse(on_the_way.character), 1);
}

#[tokio::test]
async fn a_stopping_server_takes_nobody_into_a_room() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let ali = f.player("Ali").await;
    let ali = f.arrive(room, ali, &mut dorion).await;
    let kaan = f.player("Kaan").await;
    let instances = f.world.stop_rooms().await.unwrap();
    assert_eq!(
        instances.iter().map(|i| i.id).collect::<Vec<_>>(),
        [ali.held.instance.id]
    );
    assert!(matches!(
        f.enter(room, &[&kaan]).await,
        Err(EnterRoomError::Refused(RoomRefusal::Stopping))
    ));
    assert_eq!(f.ledger.purse(kaan.character), 1);
    assert!(matches!(
        f.keeper.open(dungeon()).await,
        Err(OpenRoomError::Refused(RoomRefusal::Stopping))
    ));
    // The end of the room and the leave of its player are the next boot's: nothing is written now.
    let (_, _, character) = disconnect(ali);
    f.closed
        .send(InstanceClosed {
            id: instances[0].id,
            panicked: false,
            culprit: None,
        })
        .await
        .unwrap();
    f.settle().await;
    assert!(f.ledger.record(character).is_some());
    assert_eq!(f.ledger.end_of(room.run), Some(None));
}

#[tokio::test]
async fn panicked_room_releases_its_players() {
    let mut f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let inside = f.player("Ali").await;
    let inside = f.arrive(room, inside, &mut dorion).await;
    let on_the_way = f.player("Kaan").await;
    f.enter(room, &[&on_the_way]).await.unwrap();
    f.closed
        .send(InstanceClosed {
            id: inside.held.instance.id,
            panicked: true,
            culprit: None,
        })
        .await
        .unwrap();
    f.settle().await;
    assert_eq!(
        f.ledger.end_of(room.run),
        Some(Some(EndReason::InstanceFailed))
    );
    assert_eq!(f.open_rooms().await, 0);
    for player in [&inside, &on_the_way] {
        assert_eq!(f.ledger.record(player.character), None);
    }
    assert_eq!(f.ledger.purse(inside.character), 0, "it had arrived");
    assert_eq!(f.ledger.purse(on_the_way.character), 1, "it never did");
    // The same report once more changes nothing.
    f.keeper
        .write(RoomNotice::Failed {
            run: room.run,
            panicked: true,
        })
        .await;
    assert_eq!(f.ledger.purse(on_the_way.character), 1);
}

#[tokio::test]
async fn relogin_after_a_room_panic_lands_in_the_old_zone() {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let ali = f.player("Ali").await;
    let ali = f.arrive(room, ali, &mut dorion).await;
    f.closed
        .send(InstanceClosed {
            id: ali.held.instance.id,
            panicked: true,
            culprit: None,
        })
        .await
        .unwrap();
    // The panic drops the instance with the player inside: its reporter reports a failed save.
    let Player {
        account,
        character,
        key,
        held,
    } = ali;
    drop(held);
    // At once, before the keeper has written anything.
    let selection = f.select(&account, &key, character).await;
    assert_eq!(selection.zone, DORION);
    let admitted = f.login(DORION_ENDPOINT, &key, character).await.unwrap();
    assert!(admitted.room.is_none());
    assert_eq!(admitted.row.position.as_vec3(), OLD_PLACE);
}
