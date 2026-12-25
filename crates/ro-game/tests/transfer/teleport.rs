//! The transfer itself: the beacon, the single-use TeleportHash and its expiry, the "Teleport Wait"
//! for the old final save, the seat of a client that never arrives and the named refusals.

use super::*;

#[tokio::test]
async fn beacon_names_the_channel_port_and_number() {
    let f = fixture(10);
    let mut dorion = f
        .channel(1, DORION, "Dorion", 1, DORION_ENDPOINT, None, None)
        .await;
    // Lunaskar channel 1 has one seat, taken by a reservation below; channel 2 is fill-first's.
    let _l1 = f
        .channel(
            2,
            LUNASKAR,
            "Lunaskar Kingdom",
            1,
            LUNASKAR_ENDPOINT,
            Some(LUNASKAR_ADDRESS),
            Some(1),
        )
        .await;
    let _l2 = f
        .channel(
            3,
            LUNASKAR,
            "Lunaskar Kingdom",
            2,
            EndpointId(3),
            Some(LUNASKAR_2_ADDRESS),
            None,
        )
        .await;
    let (first, first_character) = f.account_with_character("Ali").await;
    let (second, second_character) = f.account_with_character("Kaan").await;
    let first_key = f.session(&first).await;
    let second_key = f.session(&second).await;
    let a = f.enter(&first, &first_key, first_character).await;
    let b = f.enter(&second, &second_key, second_character).await;

    let issued = f.transfer(&a, LUNASKAR, &mut dorion).await.unwrap();
    assert_eq!(issued.zone, LUNASKAR);
    assert_eq!(issued.channel.get(), 1);
    assert_eq!(issued.wire_zone, LUNASKAR);
    assert_eq!(issued.address, LUNASKAR_ADDRESS);
    // The FGuid form of `tcp.teleport_token.format`: four 8-digit uppercase hex words.
    let words: Vec<&str> = issued.hash.as_str().split('-').collect();
    assert_eq!(words.len(), 4);
    assert!(words.iter().all(|w| {
        w.len() == 8
            && w.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase())
    }));

    // Channel 1's seat is held by the first transfer: the second goes to channel 2 (wire zone
    // number 2001), with that channel's endpoint.
    let other = f.transfer(&b, LUNASKAR, &mut dorion).await.unwrap();
    assert_eq!(other.channel.get(), 2);
    assert_eq!(other.wire_zone, ZoneId(2001));
    assert_eq!(other.address, LUNASKAR_2_ADDRESS);
    assert_ne!(other.hash, issued.hash);
}

#[tokio::test]
async fn teleport_hash_is_single_use_and_expires() {
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    f.leave_for(player, LUNASKAR, 1).await;

    // Another character, another session's key, another endpoint: refused, the hash stays.
    rejected(
        f.teleport_login(&key, issued.hash.as_str(), CharacterId(character.0 + 1))
            .await,
    );
    rejected(
        f.teleport_login(
            &SessionKey::new("00".repeat(10)),
            issued.hash.as_str(),
            character,
        )
        .await,
    );
    rejected(
        f.world
            .resolve_teleport_login_from(
                DORION_ENDPOINT,
                key.as_str(),
                issued.hash.as_str(),
                character,
                None,
            )
            .await,
    );

    // Used once...
    let arrived = f
        .teleport_login(&key, issued.hash.as_str(), character)
        .await
        .unwrap();
    assert_eq!(arrived.character, character);
    assert_eq!(arrived.instance.id, InstanceId(2));
    // ...never twice.
    rejected(
        f.teleport_login(&key, issued.hash.as_str(), character)
            .await,
    );

    drop(arrived);
}

#[tokio::test]
async fn an_unused_teleport_hash_expires() {
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (first, first_character) = f.account_with_character("Ali").await;
    let (second, second_character) = f.account_with_character("Kaan").await;
    let first_key = f.session(&first).await;
    let second_key = f.session(&second).await;
    let a = f.enter(&first, &first_key, first_character).await;
    let b = f.enter(&second, &second_key, second_character).await;
    let a_hash = f.transfer(&a, LUNASKAR, &mut dorion).await.unwrap().hash;
    let b_hash = f.transfer(&b, LUNASKAR, &mut dorion).await.unwrap().hash;
    f.leave_for(a, LUNASKAR, 1).await;
    f.leave_for(b, LUNASKAR, 1).await;
    // One millisecond before the end of its lifetime a hash is still accepted...
    f.advance_ms(TTL_MS - 1);
    f.teleport_login(&first_key, a_hash.as_str(), first_character)
        .await
        .unwrap();
    // ...and at the end of its lifetime it is not.
    f.advance_ms(1);
    rejected(
        f.teleport_login(&second_key, b_hash.as_str(), second_character)
            .await,
    );
}

#[tokio::test]
async fn teleport_wait_does_not_consume_the_hash() {
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();

    // The old zone still holds the player: Teleport Wait, twice, and the hash stays usable.
    for _ in 0..2 {
        match f
            .teleport_login(&key, issued.hash.as_str(), character)
            .await
        {
            Err(WorldError::TeleportWait) => {}
            other => panic!("expected Teleport Wait, got {other:?}"),
        }
    }
    f.leave_for(player, LUNASKAR, 1).await;
    let arrived = f
        .teleport_login(&key, issued.hash.as_str(), character)
        .await
        .unwrap();
    assert_eq!(arrived.character, character);
}

#[tokio::test]
async fn arrival_waits_for_the_old_final_save() {
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    assert!(matches!(
        f.teleport_login(&key, issued.hash.as_str(), character)
            .await,
        Err(WorldError::TeleportWait)
    ));
    // The final save writes the destination; only after its report is the arrival admitted, and
    // it loads the saved row: the destination zone, channel and position.
    f.leave_for(player, LUNASKAR, 1).await;
    let arrived = f
        .teleport_login(&key, issued.hash.as_str(), character)
        .await
        .unwrap();
    assert_eq!(arrived.row.zone_id, LUNASKAR.0);
    assert_eq!(arrived.row.channel, Some(1));
    assert_eq!(arrived.row.position.as_vec3(), ARRIVAL);
    assert_eq!(arrived.instance.id, InstanceId(2));
}

/// Haddar, Hagard and Narun Tower (Phase 5 Tasks 5 and 5c): a character saved there is selected into that
/// zone's channel at its saved spot, with the zone's own wire number.
#[tokio::test]
async fn a_character_saved_there_loads_there() {
    for (zone, name) in [
        (3000, "Haddar Lighlands"),
        (4000, "Hagard Castle"),
        (19_000, "Narun Tower"),
    ] {
        let zone = ZoneId(zone);
        let f = fixture(10);
        let _dorion = f
            .channel(1, DORION, "Dorion", 1, DORION_ENDPOINT, None, None)
            .await;
        let endpoint = EndpointId(6);
        let _castle = f.channel(2, zone, name, 1, endpoint, None, None).await;
        let (account, character) = f.account_with_character("Ali").await;
        let key = f.session(&account).await;
        f.leave_for_zone_of(character, zone).await;
        let selection = f.world.select(account.id, &key, character).await.unwrap();
        assert_eq!((selection.zone, selection.instance), (zone, InstanceId(2)));
        let arrived = f
            .world
            .resolve_tcp_login(endpoint, key.as_str(), character)
            .await
            .unwrap();
        assert_eq!(arrived.row.zone_id, zone.0);
        assert_eq!(arrived.row.position.as_vec3(), ARRIVAL);
    }
}

#[tokio::test]
async fn arrival_is_not_saved_before_the_load_completes() {
    // Controller addition (2): a character is never saved before it is fully loaded. The arrival
    // loads only after the old zone's leave report, so it never races the old final save; and an
    // old final save that failed (the destination was not written) makes the row still name the
    // old zone: the arrival is refused instead of loading a stale row into the destination.
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    player.leave.report(SaveCommitted::Failed);
    tokio::task::yield_now().await;
    match f
        .teleport_login(&key, issued.hash.as_str(), character)
        .await
    {
        Err(WorldError::ZoneChanged(c)) => assert_eq!(c, character),
        other => panic!("expected ZoneChanged, got {other:?}"),
    }
    let row = f.characters.load(character).await.unwrap().unwrap();
    assert_eq!(row.zone_id, DORION.0, "the stored row is untouched");
}

#[tokio::test]
async fn client_never_arriving_frees_the_seat() {
    // Review I-3: the seat a TeleportHash holds is freed by its expiry alone, shown with another
    // account (a selection of the own account would withdraw the hash itself). That the character
    // then logs in at the destination, from the server's own final save, is `transfer_db`'s
    // `destination_survives_restart`.
    let f = fixture(10);
    let mut dorion = f
        .channel(1, DORION, "Dorion", 1, DORION_ENDPOINT, None, None)
        .await;
    // Lunaskar has a single seat.
    let _lunaskar = f
        .channel(
            2,
            LUNASKAR,
            "Lunaskar Kingdom",
            1,
            LUNASKAR_ENDPOINT,
            Some(LUNASKAR_ADDRESS),
            Some(1),
        )
        .await;
    let (account, character) = f.account_with_character("Ali").await;
    let (other, other_character) = f.account_with_character("Kaan").await;
    let key = f.session(&account).await;
    let other_key = f.session(&other).await;
    let player = f.enter(&account, &key, character).await;
    let _issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    f.leave_for(player, LUNASKAR, 1).await;

    // The hash holds Lunaskar's only seat: another Lunaskar character's selection is refused...
    f.leave_for_zone_of(other_character, LUNASKAR).await;
    match f.world.select(other.id, &other_key, other_character).await {
        Err(WorldError::ChannelsFull { zone }) => assert_eq!(zone, LUNASKAR),
        result => panic!("expected ChannelsFull, got {result:?}"),
    }
    // ...one millisecond before the hash's end too...
    f.advance_ms(TTL_MS - 1);
    match f.world.select(other.id, &other_key, other_character).await {
        Err(WorldError::ChannelsFull { zone }) => assert_eq!(zone, LUNASKAR),
        result => panic!("expected ChannelsFull, got {result:?}"),
    }
    // ...and once it expired unused, the other account gets the seat.
    f.advance_ms(1);
    let selection = f
        .world
        .select(other.id, &other_key, other_character)
        .await
        .unwrap();
    assert_eq!(selection.zone, LUNASKAR);
    assert_eq!(selection.instance, InstanceId(2));
}

#[tokio::test]
async fn disconnect_between_success_and_login_never_duplicates_the_character() {
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    // The client drops after TeleportUserSucces; the old zone saves the destination and leaves.
    f.leave_for(player, LUNASKAR, 1).await;
    // It comes back through the character selection: admitted once, at the destination...
    f.world.select(account.id, &key, character).await.unwrap();
    let again = f
        .world
        .resolve_tcp_login(LUNASKAR_ENDPOINT, key.as_str(), character)
        .await
        .unwrap();
    assert_eq!(again.instance.id, InstanceId(2));
    // ...and the selection discarded the transfer's hash: no second admission.
    rejected(
        f.teleport_login(&key, issued.hash.as_str(), character)
            .await,
    );
    let overview = f.world.overview().await.unwrap();
    let in_game: Vec<_> = overview
        .sessions
        .iter()
        .filter(|s| s.character_id == Some(character.0))
        .collect();
    assert_eq!(in_game.len(), 1);
    drop(again);
}

#[tokio::test]
async fn transfer_refusals_name_their_reason() {
    let f = fixture(10);
    let mut dorion = f
        .channel(1, DORION, "Dorion", 1, DORION_ENDPOINT, None, None)
        .await;
    // Lunaskar without an advertised address: no transfer can lead there.
    let _lunaskar = f
        .channel(
            2,
            LUNASKAR,
            "Lunaskar Kingdom",
            1,
            LUNASKAR_ENDPOINT,
            None,
            None,
        )
        .await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    assert_eq!(
        f.transfer(&player, PROTEAN, &mut dorion).await,
        Err(TransferRefusal::ZoneNotServed)
    );
    assert_eq!(
        f.transfer(&player, LUNASKAR, &mut dorion).await,
        Err(TransferRefusal::NoAddress)
    );
    // A request of an admission that has ended gets no answer at all.
    let admission = player.admission;
    player.leave.report(SaveCommitted::Saved);
    tokio::task::yield_now().await;
    f.world
        .request_transfer(TransferRequest {
            character,
            admission,
            zone: LUNASKAR,
            channel: None,
            kind: ro_game::world::TransferKind::Zone,
        })
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(200), dorion.recv())
            .await
            .is_err()
    );
}
