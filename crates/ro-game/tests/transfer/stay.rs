//! The session and the stay of an account during a transfer: what keeps the session live, what ends
//! the stay, a second transfer, full channels, a GM zone transfer and a zone login in progress.

use super::*;

#[tokio::test]
async fn a_session_stays_live_while_its_account_is_in_game() {
    // Review C-1 (controller ruling 2026-12-11): a login session does not expire while its account
    // is in the game; its lifetime counts from the moment the account leaves.
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    // Hours later, past the session's lifetime from /login, the player takes a gate.
    f.advance_ms(SESSION_TTL_S * 1000 + 1);
    let issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    f.leave_for(player, LUNASKAR, 1).await;
    // While the transfer is pending (the old player left) the session lives on, and the arrival
    // passes LoginType 2 with it.
    let arrived = f
        .teleport_login(&key, issued.hash.as_str(), character)
        .await
        .unwrap()
        .hand_over();
    // The account leaves the game: the session's lifetime counts from now.
    arrived.leave.report(SaveCommitted::Saved);
    tokio::task::yield_now().await;
    f.advance_ms(SESSION_TTL_S * 1000 - 1);
    assert!(f.world.session_account(&key).await.is_ok(), "still live");
    f.advance_ms(1);
    assert!(
        matches!(
            f.world.session_account(&key).await,
            Err(WorldError::CredentialRejected {
                kind: CredentialKind::SessionKey
            })
        ),
        "expired after the leave"
    );
}

#[tokio::test]
async fn a_hash_with_another_accounts_live_key_is_refused() {
    // Review M-8: the hash is bound to its account's session, not to any live session.
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let (other, _) = f.account_with_character("Kaan").await;
    let key = f.session(&account).await;
    let other_key = f.session(&other).await;
    let player = f.enter(&account, &key, character).await;
    let issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    f.leave_for(player, LUNASKAR, 1).await;
    rejected(
        f.teleport_login(&other_key, issued.hash.as_str(), character)
            .await,
    );
    // Not used up: the right key still passes.
    f.teleport_login(&key, issued.hash.as_str(), character)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_second_transfer_withdraws_the_first_hash_and_a_channel_can_be_asked_for() {
    // Review M-8: one hash per account; a channel asked for is taken when it has a seat.
    let f = fixture(10);
    let mut dorion = f
        .channel(1, DORION, "Dorion", 1, DORION_ENDPOINT, None, None)
        .await;
    let _l1 = f
        .channel(
            2,
            LUNASKAR,
            "Lunaskar Kingdom",
            1,
            LUNASKAR_ENDPOINT,
            Some(LUNASKAR_ADDRESS),
            None,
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
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let first = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    assert_eq!(first.channel.get(), 1, "fill-first");
    f.world
        .request_transfer(TransferRequest {
            character,
            admission: player.admission,
            zone: LUNASKAR,
            channel: Some(ChannelNo::new(2).unwrap()),
            kind: ro_game::world::TransferKind::Zone,
        })
        .await
        .unwrap();
    let second = loop {
        if let InstanceInput::Transfer(answer) =
            tokio::time::timeout(Duration::from_secs(5), dorion.recv())
                .await
                .unwrap()
                .unwrap()
        {
            break answer.outcome.unwrap();
        }
    };
    assert_eq!(second.channel.get(), 2, "the channel asked for");
    assert_eq!(second.address, LUNASKAR_2_ADDRESS);
    f.leave_for(player, LUNASKAR, 2).await;
    // The first hash is gone; the second works at its channel's endpoint.
    rejected(f.teleport_login(&key, first.hash.as_str(), character).await);
    f.world
        .resolve_teleport_login_from(
            EndpointId(3),
            key.as_str(),
            second.hash.as_str(),
            character,
            None,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn full_channels_and_a_missing_session_refuse_the_transfer() {
    // Review M-8: World's ChannelsFull and NoSession refusals.
    let f = fixture(10);
    let mut dorion = f
        .channel(1, DORION, "Dorion", 1, DORION_ENDPOINT, None, None)
        .await;
    let _lunaskar = f
        .channel(
            2,
            LUNASKAR,
            "Lunaskar Kingdom",
            1,
            LUNASKAR_ENDPOINT,
            Some(LUNASKAR_ADDRESS),
            Some(0),
        )
        .await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    assert_eq!(
        f.transfer(&player, LUNASKAR, &mut dorion).await,
        Err(TransferRefusal::ChannelsFull)
    );
    // The account logs out of the login API while its player is in the game: no session.
    f.world.logout(&key).await.unwrap();
    assert_eq!(
        f.transfer(&player, LUNASKAR, &mut dorion).await,
        Err(TransferRefusal::NoSession)
    );
}

// Review R1-I-1 (controller ruling 2026-12-11): "in the game" is derived from World's own records
// (an admitted player, a zone login in progress, a pending TeleportHash); whatever path ends the
// stay, the session's lifetime counts from that moment. One test per path that removes the last
// record.

#[tokio::test]
async fn a_logout_during_a_transfer_ends_the_stay() {
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character, key, issued) = f.pending_transfer("Ali", &mut dorion).await;
    f.world.logout(&key).await.unwrap();
    // The logout withdrew the hash (review M-3); the account's next session lives its normal
    // lifetime.
    let next = f.session(&account).await;
    rejected(
        f.teleport_login(&next, issued.hash.as_str(), character)
            .await,
    );
    f.session_lives_one_ttl_from_now(&next).await;
}

#[tokio::test]
async fn a_new_login_after_a_client_crash_ends_the_stay() {
    // The client crashed after TeleportUserSucces; the user starts it again and logs in: the new
    // session withdraws the hash (`open_session`).
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character, _, issued) = f.pending_transfer("Ali", &mut dorion).await;
    let next = f.session(&account).await;
    rejected(
        f.teleport_login(&next, issued.hash.as_str(), character)
            .await,
    );
    f.session_lives_one_ttl_from_now(&next).await;
}

#[tokio::test]
async fn a_new_selection_during_a_transfer_ends_the_stay() {
    // The account selects its character again (`finish_select` withdraws the hash) and never logs
    // in to the zone: a selection ticket does not keep the account in the game.
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character, key, _) = f.pending_transfer("Ali", &mut dorion).await;
    f.world.select(account.id, &key, character).await.unwrap();
    f.session_lives_one_ttl_from_now(&key).await;
}

#[tokio::test]
async fn a_closed_destination_ends_the_stay() {
    // The destination channel's instance ends before the client arrives: its hashes go with it.
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (_, _, key, _) = f.pending_transfer("Ali", &mut dorion).await;
    f.closed
        .send(InstanceClosed {
            id: InstanceId(2),
            panicked: false,
            culprit: None,
        })
        .await
        .unwrap();
    f.session_lives_one_ttl_from_now(&key).await;
}

#[tokio::test]
async fn a_crashed_destination_ends_a_teleport_login_in_progress() {
    // The LoginType 2 admission is loading the character when the destination's instance panics:
    // the admission ends with `InstanceGone`.
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (_, character, key, issued) = f.pending_transfer("Ali", &mut dorion).await;
    f.loads.open.send_replace(false);
    let world = f.world.clone();
    let login_key = key.clone();
    let hash = issued.hash.as_str().to_owned();
    let login = tokio::spawn(async move {
        world
            .resolve_teleport_login_from(
                LUNASKAR_ENDPOINT,
                login_key.as_str(),
                &hash,
                character,
                None,
            )
            .await
    });
    tokio::task::yield_now().await;
    // The login request is ahead of this one: the admission is in progress, its load held.
    f.settle().await;
    assert!(!login.is_finished(), "the admission waits for its load");
    f.closed
        .send(InstanceClosed {
            id: InstanceId(2),
            panicked: true,
            culprit: None,
        })
        .await
        .unwrap();
    match tokio::time::timeout(Duration::from_secs(5), login)
        .await
        .unwrap()
        .unwrap()
    {
        Err(WorldError::InstanceGone) => {}
        other => panic!("expected InstanceGone, got {other:?}"),
    }
    f.loads.open.send_replace(true);
    f.session_lives_one_ttl_from_now(&key).await;
}

#[tokio::test]
async fn an_unused_teleport_hash_ends_the_stay_when_it_expires() {
    // The client never arrives: the stay ends when the hash's lifetime ends, not when World next
    // looks at it.
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (_, _, key, _) = f.pending_transfer("Ali", &mut dorion).await;
    // No message reaches World between the hash's end (TTL_MS after it was issued) and the checks.
    f.advance_ms(TTL_MS + SESSION_TTL_S * 1000 - 1);
    assert!(
        f.world.session_account(&key).await.is_ok(),
        "live one millisecond before the end of its lifetime"
    );
    f.advance_ms(1);
    assert!(
        matches!(
            f.world.session_account(&key).await,
            Err(WorldError::CredentialRejected {
                kind: CredentialKind::SessionKey
            })
        ),
        "refused at the end of its lifetime, counted from the hash's end"
    );
}

#[tokio::test]
async fn the_accounts_own_stale_hash_never_fills_the_channel() {
    // Review M-4 (R1-M-2): on a one-seat channel a second transfer of the same account withdraws
    // its older hash before the pick, so its own seat does not refuse it with ChannelsFull.
    let f = fixture(10);
    let mut dorion = f
        .channel(1, DORION, "Dorion", 1, DORION_ENDPOINT, None, None)
        .await;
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
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let first = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    let second = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    assert_eq!(second.channel.get(), 1);
    assert_ne!(second.hash, first.hash);
}

#[tokio::test]
async fn a_gm_zone_transfer_goes_to_the_players_instance() {
    // Task 29's ZoneTransfer seam (Task 27 fix round 2): `WorldTransfers` checks the served zones,
    // finds the character's instance through World and orders it to start the zone transfer; the
    // answer is `Ok` once the instance has queued it.
    use ro_game::gm::{GmAction, GmError, GmReply, ZoneTransfer};
    use ro_game::world::WorldTransfers;
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let _player = f.enter(&account, &key, character).await;
    let port = WorldTransfers::new(f.world.clone(), [DORION, LUNASKAR]);
    // A zone this server does not serve is refused before an instance is asked.
    match port.transfer(character, PROTEAN, None).await {
        Err(GmError::CrossZone { zone, .. }) => assert_eq!(zone, PROTEAN.0),
        other => panic!("expected CrossZone, got {other:?}"),
    }
    let stranger = CharacterId(character.0 + 1);
    assert_eq!(
        port.transfer(stranger, LUNASKAR, None).await,
        Err(GmError::NotInGame(stranger.0))
    );
    let refusal = "a zone transfer of the character is under way";
    for (reply, expected) in [
        (GmReply::Done, Ok(())),
        (
            GmReply::TransferRefused { reason: refusal },
            Err(GmError::CrossZone {
                zone: LUNASKAR.0,
                reason: refusal.to_owned(),
            }),
        ),
        (GmReply::NotHere, Err(GmError::Left(character.0))),
    ] {
        let asked = tokio::spawn(port.transfer(character, LUNASKAR, Some(ARRIVAL)));
        let order = loop {
            match tokio::time::timeout(Duration::from_secs(5), dorion.recv())
                .await
                .unwrap()
                .unwrap()
            {
                InstanceInput::Gm(order) => break order,
                InstanceInput::ChannelList(_) => {}
                other => panic!("unexpected input {other:?}"),
            }
        };
        assert_eq!(
            order.action,
            GmAction::Transfer {
                character,
                zone: LUNASKAR,
                position: Some(ARRIVAL),
            }
        );
        order.reply.send(reply).unwrap();
        assert_eq!(asked.await.unwrap(), expected);
    }
}

#[tokio::test]
async fn a_zone_login_in_progress_keeps_the_session() {
    // Task 27 re-review R2-M-1: a zone login in progress is "in the game" on its own. Its load is
    // held past the session's lifetime from /login; the session lives on, and the admitted player
    // keeps it.
    let f = fixture(10);
    let (_dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    f.world.select(account.id, &key, character).await.unwrap();
    f.loads.open.send_replace(false);
    let world = f.world.clone();
    let login_key = key.clone();
    let login = tokio::spawn(async move {
        world
            .resolve_tcp_login(DORION_ENDPOINT, login_key.as_str(), character)
            .await
    });
    tokio::task::yield_now().await;
    f.settle().await;
    assert!(!login.is_finished(), "the admission waits for its load");
    // Only the zone login in progress holds the account in the game (the ticket is used up).
    f.advance_ms(SESSION_TTL_S * 1000 + 1);
    assert!(
        f.world.session_account(&key).await.is_ok(),
        "live while the zone login is in progress"
    );
    f.loads.open.send_replace(true);
    let admitted = tokio::time::timeout(Duration::from_secs(5), login)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(admitted.character, character);
    assert!(f.world.session_account(&key).await.is_ok());
    drop(admitted);
}

/// Phase 7 Task 27 (K217 (1)): the daily sign-in window belongs to a fresh entry. Only a login from the
/// character list is one; a zone or channel change is not.
#[tokio::test]
async fn zone_change_sends_nothing() {
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    assert!(player.is_fresh_entry);
    let issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    f.leave_for(player, LUNASKAR, 1).await;
    let arrived = f
        .teleport_login(&key, issued.hash.as_str(), character)
        .await
        .unwrap()
        .hand_over();
    assert!(!arrived.is_fresh_entry);
}
