//! Punishments in World (Phase 6 Task 19): the login, the selection and the zone entry refuse a banned
//! account, and a change reaches the player that is in the game.

use jiff::Timestamp;
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_game::moderation::punishment::Forbidden;
use ro_protocol::enums::EPunishmentTypes as Kind;

use super::*;

/// `seconds` after the start of the clock.
fn at(seconds: i64) -> Timestamp {
    Timestamp::from_millisecond(START_MILLIS + seconds * 1_000).unwrap()
}

fn row(owner: PunishmentOwner, kind: Kind, from: i64, until: Option<i64>) -> PunishmentRow {
    PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner,
        kind: i16::from(u8::from(kind)),
        starts_at: at(from),
        ends_at: until.map(at),
    }
}

fn punished<T: std::fmt::Debug>(result: Result<T, WorldError>) {
    assert!(matches!(result, Err(WorldError::Punished)), "{result:?}");
}

#[tokio::test]
async fn a_banned_account_gets_no_session_until_the_ban_ends() {
    let f = fixture(10);
    let (account, _) = f.account_with_character("ali", DORION).await;
    let owner = PunishmentOwner::Account(account.id);
    let open = || f.world.open_session(SessionAccount::from(&account));
    // Another punishment of the account is no ban.
    f.characters
        .punish(row(owner, Kind::PunishmentAll, 0, None));
    open().await.unwrap();
    f.characters
        .punish(row(owner, Kind::LoginPunishment, 0, Some(60)));
    punished(open().await);
    f.advance_ms(59_999);
    punished(open().await);
    f.advance_ms(1);
    open().await.unwrap();
}

#[tokio::test]
async fn a_banned_character_is_neither_selected_nor_admitted() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (account, banned) = f.account_with_character("ali", DORION).await;
    let other = f.character(account.id, "ali_two", DORION).await;
    let key = f.session(&account).await;
    // Given between the selection and the entry: the entry refuses.
    f.world.select(account.id, &key, banned).await.unwrap();
    let owner = PunishmentOwner::Character(banned);
    f.characters
        .punish(row(owner, Kind::LoginPunishment, 0, None));
    punished(
        f.world
            .resolve_tcp_login(ENDPOINT, key.as_str(), banned)
            .await,
    );
    punished(f.world.select(account.id, &key, banned).await);
    // The session and the other character are untouched.
    f.enter(&account, &key, other).await;
}

/// A change goes to the instance and over the presence, which the chat follows; the session of a banned
/// account ends.
#[tokio::test(start_paused = true)]
async fn a_change_reaches_the_player_in_the_game() {
    let f = fixture(10);
    let mut instance = f.instance(1).await;
    let (account, character) = f.account_with_character("ali", DORION).await;
    let key = f.session(&account).await;
    let admitted = f.enter(&account, &key, character).await;
    let mut presence = f.world.subscribe_presence();
    assert!(admitted.punishments.rows().is_empty());

    let mute = row(
        PunishmentOwner::Character(character),
        Kind::ChatPunishment,
        0,
        None,
    );
    f.characters.punish(mute);
    f.world.punishments_changed(account.id).await.unwrap();
    let Some(InstanceInput::Punished {
        character: who,
        admission,
        version,
        punishments,
    }) = instance.recv().await
    else {
        panic!("the instance is told");
    };
    assert_eq!(
        (who, admission, version),
        (character, admitted.admission, 1)
    );
    assert!(punishments.forbids(Forbidden::Speech, at(0)));
    let known = f.world.punishments_of(character).await.unwrap().unwrap();
    assert_eq!(known, punishments);
    let update = next_presence(&mut presence).await;
    assert!(matches!(update.presence, Presence::Online { .. }));
    f.world.session_account(&key).await.unwrap();

    // Lifted, and the account banned instead.
    f.characters.pardon();
    let owner = PunishmentOwner::Account(account.id);
    f.characters
        .punish(row(owner, Kind::LoginPunishment, 0, None));
    f.world.punishments_changed(account.id).await.unwrap();
    let Some(InstanceInput::Punished {
        version,
        punishments,
        ..
    }) = instance.recv().await
    else {
        panic!("the instance is told again");
    };
    assert_eq!(version, 2);
    assert!(!punishments.forbids(Forbidden::Speech, at(0)));
    assert!(punishments.forbids(Forbidden::Login, at(0)));
    rejected(
        f.world.session_account(&key).await,
        CredentialKind::SessionKey,
    );
}

/// Nobody in the game is punished, and one who is not in the game is no error.
#[tokio::test]
async fn a_player_that_is_away_is_known_at_its_next_entry() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("ali", DORION).await;
    let owner = PunishmentOwner::Character(character);
    f.characters
        .punish(row(owner, Kind::TradePunishment, 0, None));
    f.world.punishments_changed(account.id).await.unwrap();
    assert_eq!(f.world.punishments_of(character).await.unwrap(), None);
    let key = f.session(&account).await;
    let admitted = f.enter(&account, &key, character).await;
    assert!(admitted.punishments.forbids(Forbidden::Trade, at(0)));
}
