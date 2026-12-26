//! P9-288 and K309 (6): a session key taken from a GM who is logged in. The session of a GM, full or limited,
//! is bound to the address its login came from; from any other address its key (or the GuidHash its zone
//! login handed out) is refused like a dead one at every door: the zone logins (TCP first and after a
//! transfer, UDP), the login API, the web shop and the clan socket. The refused attempt ends the GM's session:
//! its key and credentials die, its player leaves with its final save as when a newer login replaces it, and
//! the GM's next login works. A player's key works from wherever the player is.

use super::channels::DORION_2;
use super::*;
use ro_game::instance::LeaveReason;
use ro_game::world::SessionDoor;
use std::net::IpAddr;

/// The address of the GM's login (RFC 5737 documentation range).
const HOME_V4: Ipv4Addr = Ipv4Addr::new(198, 51, 100, 7);
const HOME: IpAddr = IpAddr::V4(HOME_V4);
/// Where the stolen key is used.
const ELSEWHERE: IpAddr = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9));

const FULL_GM: i32 = 0;
const LIMITED_GM: i32 = 250;
const PLAYER: i32 = 1;

async fn session_from(
    f: &Fixture,
    account: &AccountRow,
    authority: i32,
    from: IpAddr,
) -> SessionKey {
    let account = SessionAccount {
        authority,
        ..SessionAccount::from(account)
    };
    f.world.open_session_from(account, from).await.unwrap()
}

fn dead_key<T>(result: &Result<T, WorldError>) -> bool {
    dead(result, CredentialKind::SessionKey)
}

fn dead<T>(result: &Result<T, WorldError>, credential: CredentialKind) -> bool {
    matches!(result, Err(WorldError::CredentialRejected { kind }) if *kind == credential)
}

/// The GM's session from `HOME`, its character selected and admitted at Dorion 1 from `HOME`.
async fn gm_in_game(
    f: &Fixture,
    account: &AccountRow,
    character: CharacterId,
    authority: i32,
) -> (SessionKey, HandedOver) {
    let key = session_from(f, account, authority, HOME).await;
    f.world.select(account.id, &key, character).await.unwrap();
    let player = f
        .world
        .resolve_tcp_login_from(DORION_ENDPOINT, key.as_str(), character, Some(HOME))
        .await
        .unwrap()
        .hand_over();
    (key, player)
}

/// The next input of an instance that is not its channel list.
async fn next_input(rx: &mut mpsc::Receiver<InstanceInput>) -> InstanceInput {
    loop {
        let input = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if !matches!(input, InstanceInput::ChannelList(_)) {
            return input;
        }
    }
}

/// The instance was told to drop `character` of `admission`, as when a newer login replaces it.
async fn expect_dropped(
    rx: &mut mpsc::Receiver<InstanceInput>,
    character: CharacterId,
    admission: ro_game::world::AdmissionId,
) {
    match next_input(rx).await {
        InstanceInput::PlayerLeave {
            character: c,
            admission: a,
            reason,
        } => {
            assert_eq!(
                (c, a, reason),
                (character, admission, LeaveReason::Replaced)
            );
        }
        other => panic!("expected PlayerLeave, got {other:?}"),
    }
}

/// Nothing but channel lists waits in the instance's queue: nobody was dropped.
fn nobody_dropped(rx: &mut mpsc::Receiver<InstanceInput>) {
    while let Ok(input) = rx.try_recv() {
        assert!(
            matches!(input, InstanceInput::ChannelList(_)),
            "unexpected input {input:?}"
        );
    }
}

/// The GM's player leaves with its final save, the GM logs in again from home and enters.
async fn gm_logs_in_again(f: &Fixture, account: &AccountRow, player: &HandedOver, authority: i32) {
    f.world
        .player_left(player.character, player.admission, SaveCommitted::Saved)
        .unwrap();
    let fresh = session_from(f, account, authority, HOME).await;
    assert_eq!(
        f.world.session_account_from(&fresh, HOME).await.unwrap().id,
        account.id
    );
    f.world
        .select(account.id, &fresh, player.character)
        .await
        .unwrap();
    let entered = f
        .world
        .resolve_tcp_login_from(
            DORION_ENDPOINT,
            fresh.as_str(),
            player.character,
            Some(HOME),
        )
        .await;
    assert!(entered.is_ok(), "the GM's next login enters");
}

/// One attempt from elsewhere at each door: refused, and the GM's session and player end.
#[tokio::test]
async fn a_gms_key_from_elsewhere_at_any_door_ends_the_gm_session() {
    let doors = [
        "zone",
        "zone_udp",
        "login_api",
        "web_shop_character",
        "web_shop_account",
        "clan",
    ];
    for authority in [FULL_GM, LIMITED_GM] {
        for door in doors {
            let f = fixture(10);
            let [mut d1, _d2, _d3] = channels::dorion_channels(&f, [None, None, None]).await;
            let (account, character) = f.account_with_character("Boss").await;
            let (key, player) = gm_in_game(&f, &account, character, authority).await;
            let case = format!("{authority} {door}");

            let refused = match door {
                "zone" => dead_key(
                    &f.world
                        .resolve_tcp_login_from(
                            DORION_ENDPOINT,
                            key.as_str(),
                            character,
                            Some(ELSEWHERE),
                        )
                        .await,
                ),
                "zone_udp" => dead(
                    &f.world
                        .resolve_udp_login_from(
                            DORION_ENDPOINT,
                            player.guid_hash.as_str(),
                            Some(ELSEWHERE),
                        )
                        .await,
                    CredentialKind::GuidHash,
                ),
                "login_api" => dead_key(&f.world.session_account_from(&key, ELSEWHERE).await),
                "web_shop_character" => f
                    .world
                    .session_character_at(&key, ELSEWHERE, SessionDoor::WebShop)
                    .await
                    .unwrap()
                    .is_none(),
                "web_shop_account" => dead_key(
                    &f.world
                        .session_account_at(&key, ELSEWHERE, SessionDoor::WebShop)
                        .await,
                ),
                "clan" => f
                    .world
                    .session_character_at(&key, ELSEWHERE, SessionDoor::Clan)
                    .await
                    .unwrap()
                    .is_none(),
                other => panic!("no door {other}"),
            };
            assert!(refused, "{case}: refused");

            // The session ended: its key is dead from home too, at every door.
            assert!(
                dead_key(&f.world.session_account_from(&key, HOME).await),
                "{case}"
            );
            assert_eq!(
                f.world
                    .session_character_at(&key, HOME, SessionDoor::Clan)
                    .await
                    .unwrap(),
                None,
                "{case}"
            );
            // The player is dropped, and its UDP credential is dead.
            expect_dropped(&mut d1, character, player.admission).await;
            assert!(
                dead(
                    &f.world
                        .resolve_udp_login_from(
                            DORION_ENDPOINT,
                            player.guid_hash.as_str(),
                            Some(HOME),
                        )
                        .await,
                    CredentialKind::GuidHash,
                ),
                "{case}"
            );
            gm_logs_in_again(&f, &account, &player, authority).await;
        }
    }
}

/// Vacuum guard of the test above: from home every door answers and nothing ends.
#[tokio::test]
async fn a_gms_key_from_home_works_at_every_door() {
    let f = fixture(10);
    let [mut d1, _d2, _d3] = channels::dorion_channels(&f, [None, None, None]).await;
    let (account, character) = f.account_with_character("Boss").await;
    let (key, player) = gm_in_game(&f, &account, character, FULL_GM).await;
    let mapped = IpAddr::V6(HOME_V4.to_ipv6_mapped());
    for from in [HOME, mapped] {
        assert_eq!(
            f.world.session_account_from(&key, from).await.unwrap().id,
            account.id
        );
        for door in [SessionDoor::WebShop, SessionDoor::Clan] {
            let found = f
                .world
                .session_character_at(&key, from, door)
                .await
                .unwrap();
            assert_eq!(found.map(|c| c.character), Some(character), "{door:?}");
        }
        assert!(
            f.world
                .session_account_at(&key, from, SessionDoor::WebShop)
                .await
                .is_ok()
        );
    }
    // The UDP login of the GM's own datagram, the address written as IPv6.
    let attached = f
        .world
        .resolve_udp_login_from(DORION_ENDPOINT, player.guid_hash.as_str(), Some(mapped))
        .await
        .unwrap();
    assert_eq!(attached.character, character);
    nobody_dropped(&mut d1);
}

#[tokio::test]
async fn a_players_key_works_from_anywhere() {
    let f = fixture(10);
    let [mut d1, _d2, _d3] = channels::dorion_channels(&f, [None, None, None]).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = session_from(&f, &account, PLAYER, HOME).await;
    assert!(f.world.session_account_from(&key, ELSEWHERE).await.is_ok());
    f.world.select(account.id, &key, character).await.unwrap();
    let player = f
        .world
        .resolve_tcp_login_from(DORION_ENDPOINT, key.as_str(), character, Some(ELSEWHERE))
        .await
        .unwrap()
        .hand_over();
    for door in [SessionDoor::WebShop, SessionDoor::Clan] {
        let found = f
            .world
            .session_character_at(&key, ELSEWHERE, door)
            .await
            .unwrap();
        assert_eq!(found.map(|c| c.character), Some(character), "{door:?}");
    }
    let attached = f
        .world
        .resolve_udp_login_from(DORION_ENDPOINT, player.guid_hash.as_str(), Some(ELSEWHERE))
        .await;
    assert!(attached.is_ok());
    nobody_dropped(&mut d1);
}

/// A zone transfer's login needs the GM's key too: from elsewhere it is refused, the GM's session ends with
/// the hash, and the GM logs in again.
#[tokio::test]
async fn a_gms_key_from_elsewhere_completes_no_transfer_and_ends_the_session() {
    let f = fixture(10);
    let [mut d1, _d2, _d3] = channels::dorion_channels(&f, [None, None, None]).await;
    let (account, character) = f.account_with_character("Boss").await;
    let (key, player) = gm_in_game(&f, &account, character, FULL_GM).await;
    let issued = f.change_channel(&player, 2, &mut d1).await.unwrap();
    f.leave_for(player, DORION, 2).await;

    let stolen = f
        .world
        .resolve_teleport_login_from(
            DORION_2,
            key.as_str(),
            issued.hash.as_str(),
            character,
            Some(ELSEWHERE),
        )
        .await;
    assert!(dead_key(&stolen));
    let arrived = f
        .world
        .resolve_teleport_login_from(
            DORION_2,
            key.as_str(),
            issued.hash.as_str(),
            character,
            Some(HOME),
        )
        .await;
    assert!(
        dead(&arrived, CredentialKind::TeleportHash),
        "the hash ended with the session: {arrived:?}"
    );
    assert!(dead_key(&f.world.session_account_from(&key, HOME).await));
    let fresh = session_from(&f, &account, FULL_GM, HOME).await;
    assert!(f.world.session_account_from(&fresh, HOME).await.is_ok());
}

/// The server's own machine is never elsewhere: in development the client reaches the login API over
/// loopback and the zone over the LAN address, or the other way round.
#[tokio::test]
async fn the_servers_own_machine_is_never_elsewhere() {
    let f = fixture(10);
    let _instances = channels::dorion_channels(&f, [None, None, None]).await;
    let (account, _character) = f.account_with_character("Boss").await;
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let from_loopback = session_from(&f, &account, FULL_GM, loopback).await;
    assert!(
        f.world
            .session_account_from(&from_loopback, HOME)
            .await
            .is_ok()
    );
    let from_home = session_from(&f, &account, FULL_GM, HOME).await;
    assert!(
        f.world
            .session_account_from(&from_home, loopback)
            .await
            .is_ok()
    );
    for door in [SessionDoor::WebShop, SessionDoor::Clan] {
        assert!(
            f.world
                .session_account_at(&from_home, IpAddr::V6(std::net::Ipv6Addr::LOCALHOST), door)
                .await
                .is_ok(),
            "{door:?}"
        );
    }
    assert!(
        dead_key(&f.world.session_account_from(&from_home, ELSEWHERE).await),
        "vacuum guard: the binding holds"
    );
}
