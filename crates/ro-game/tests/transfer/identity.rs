//! The order of a GM's identity write and a zone admission's load of the same account (Phase 3
//! Task 32, review m-A).

use super::*;

/// A GM's nation change of `account` (K163): its characters of race 12 (`OrcPriestFemale`) become
/// race 6 (`HumanPriestFemale`), class 212 of nation 2 (K165: the same sex). The memory repository
/// maps by race and checks no `class_start` row.
fn nation_change(account: AccountId) -> IdentityChange {
    IdentityChange::Nation {
        account,
        nation: 2,
        races: vec![RaceMapping {
            from: 12,
            race: 6,
            class: 212,
        }],
        trees: Vec::new(),
    }
}

/// The nation World's view of the players holds for `account`.
async fn nation_in_world(f: &Fixture, account: AccountId) -> i32 {
    f.world
        .players()
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.account == account)
        .expect("the account is in the game")
        .nation
}

#[tokio::test]
async fn an_admission_waits_for_an_identity_write_of_its_account() {
    // Phase 3 Task 32 review m-A: a GM's identity change is written outside World's loop. A zone
    // admission of the same account that starts meanwhile reads the row only after the commit, so
    // its instance and World's view of the account's nation get the new identity.
    let f = fixture(10);
    let (_dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let id = account.id;
    let key = f.session(&account).await;
    f.world.select(id, &key, character).await.unwrap();
    f.loads.writes.send_replace(false);
    let world = f.world.clone();
    let change = tokio::spawn(async move { world.change_identity(nation_change(id)).await });
    at_least(&f.loads.write_calls, 1).await;
    let world = f.world.clone();
    let login_key = key.clone();
    let login = tokio::spawn(async move {
        world
            .resolve_tcp_login(DORION_ENDPOINT, login_key.as_str(), character)
            .await
    });
    tokio::task::yield_now().await;
    // A round trip after the login request: World has taken it.
    f.world.players().await.unwrap();
    assert_eq!(
        *f.loads.reads.borrow(),
        0,
        "the load waits for the identity write in flight"
    );
    f.loads.writes.send_replace(true);
    let written = change.await.unwrap().unwrap().unwrap();
    assert_eq!(written.len(), 1, "the account's one character is written");
    let admitted = login.await.unwrap().unwrap().hand_over();
    assert_eq!(
        (admitted.row.nation, admitted.row.race, admitted.row.class),
        (2, 6, 212),
        "the admission loads the committed identity"
    );
    assert_eq!(*f.loads.reads.borrow(), 1, "the row is read once");
    assert_eq!(nation_in_world(&f, id).await, 2);
}

#[tokio::test]
async fn a_load_that_overlaps_an_identity_write_is_read_again() {
    // Phase 3 Task 32 review m-A, the other order: a zone admission's load has read the row when a
    // GM's identity write of the account starts. Its answer holds the old identity, so World drops
    // it and reads the row again once the write is over: the admission and World's view of the
    // account's nation get the committed identity, not the one the first read saw.
    let f = fixture(10);
    let (_dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let id = account.id;
    let key = f.session(&account).await;
    f.world.select(id, &key, character).await.unwrap();
    f.loads.answer.send_replace(false);
    let world = f.world.clone();
    let login_key = key.clone();
    let login = tokio::spawn(async move {
        world
            .resolve_tcp_login(DORION_ENDPOINT, login_key.as_str(), character)
            .await
    });
    at_least(&f.loads.reads, 1).await;
    let first = f.characters.load(character).await.unwrap().unwrap();
    assert_eq!(first.nation, 1, "the first read saw the old identity");
    f.loads.writes.send_replace(false);
    let world = f.world.clone();
    let change = tokio::spawn(async move { world.change_identity(nation_change(id)).await });
    at_least(&f.loads.write_calls, 1).await;
    // The first load answers while the write is still in flight; then the write commits.
    f.loads.answer.send_replace(true);
    f.loads.writes.send_replace(true);
    change.await.unwrap().unwrap().unwrap();
    let admitted = login.await.unwrap().unwrap().hand_over();
    assert_eq!(
        (admitted.row.nation, admitted.row.race, admitted.row.class),
        (2, 6, 212),
        "the admission plays the committed identity"
    );
    assert_eq!(*f.loads.reads.borrow(), 2, "the row is read again once");
    assert_eq!(nation_in_world(&f, id).await, 2);
}

/// How long a test waits for a login World must release (a hang guard, not a tolerance: the
/// release needs no time to pass).
const RELEASE_WAIT: Duration = Duration::from_secs(5);

/// The zone TCP login of `character` at Dorion, in a task.
fn start_login(
    f: &Fixture,
    key: &SessionKey,
    character: CharacterId,
) -> tokio::task::JoinHandle<Result<TcpAdmission, WorldError>> {
    let world = f.world.clone();
    let key = key.clone();
    tokio::spawn(async move {
        world
            .resolve_tcp_login(DORION_ENDPOINT, key.as_str(), character)
            .await
    })
}

/// A GM's identity change, in a task.
fn start_change(
    f: &Fixture,
    change: IdentityChange,
) -> tokio::task::JoinHandle<
    Result<Result<Vec<ro_db::CharacterIdentity>, ro_db::IdentityError>, WorldError>,
> {
    let world = f.world.clone();
    tokio::spawn(async move { world.change_identity(change).await })
}

/// Lets the tasks started so far send their requests, then makes a round trip to World: every
/// request sent before it has been taken.
async fn round_trip(f: &Fixture) {
    tokio::task::yield_now().await;
    f.world.players().await.unwrap();
}

/// A GM's class change of `character` (K165): race 11 (`OrcMageFemale`), class 110 (`Archmage`).
fn class_change(character: CharacterId) -> IdentityChange {
    IdentityChange::Character {
        character,
        race: 11,
        class: 110,
        points: None,
    }
}

#[tokio::test]
async fn a_class_or_race_change_makes_the_characters_load_wait() {
    // Re-review 2 m-F: a class or race change is ordered against its character's load, as a nation
    // change is against its account's.
    let f = fixture(10);
    let (_dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    f.world.select(account.id, &key, character).await.unwrap();
    f.loads.writes.send_replace(false);
    let change = start_change(&f, class_change(character));
    at_least(&f.loads.write_calls, 1).await;
    let login = start_login(&f, &key, character);
    round_trip(&f).await;
    assert_eq!(
        *f.loads.reads.borrow(),
        0,
        "the load waits for the class change in flight"
    );
    f.loads.writes.send_replace(true);
    change.await.unwrap().unwrap().unwrap();
    let admitted = login.await.unwrap().unwrap().hand_over();
    assert_eq!(
        (admitted.row.nation, admitted.row.race, admitted.row.class),
        (1, 11, 110),
        "the admission loads the committed class and race"
    );
}

#[tokio::test]
async fn a_load_that_overlaps_a_class_or_race_change_is_read_again() {
    // Re-review 2 m-F: a load in flight when a class or race change of its character starts is
    // read again after the write.
    let f = fixture(10);
    let (_dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    f.world.select(account.id, &key, character).await.unwrap();
    f.loads.answer.send_replace(false);
    let login = start_login(&f, &key, character);
    at_least(&f.loads.reads, 1).await;
    let change = start_change(&f, class_change(character));
    change.await.unwrap().unwrap().unwrap();
    f.loads.answer.send_replace(true);
    let admitted = login.await.unwrap().unwrap().hand_over();
    assert_eq!(
        (admitted.row.nation, admitted.row.race, admitted.row.class),
        (1, 11, 110),
        "the admission plays the committed class and race"
    );
    assert_eq!(*f.loads.reads.borrow(), 2, "the row is read again once");
}

#[tokio::test]
async fn a_failed_identity_write_releases_the_logins_that_wait_for_it() {
    // Re-review 2 m-F: a write that fails (here a nation change without a counterpart for the
    // character's race, K163) ends the wait as a committed one does; the admission loads the row
    // as it stands.
    let f = fixture(10);
    let (_dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let id = account.id;
    let key = f.session(&account).await;
    f.world.select(id, &key, character).await.unwrap();
    f.loads.writes.send_replace(false);
    let change = start_change(
        &f,
        IdentityChange::Nation {
            account: id,
            nation: 2,
            races: vec![RaceMapping {
                from: 8,
                race: 10,
                class: 206,
            }],
            trees: Vec::new(),
        },
    );
    at_least(&f.loads.write_calls, 1).await;
    let login = start_login(&f, &key, character);
    round_trip(&f).await;
    assert_eq!(*f.loads.reads.borrow(), 0, "the load waits for the write");
    f.loads.writes.send_replace(true);
    match change.await.unwrap().unwrap() {
        Err(ro_db::IdentityError::NoCounterpart(c)) => assert_eq!(c, character),
        other => panic!("expected NoCounterpart, got {other:?}"),
    }
    let admitted = tokio::time::timeout(RELEASE_WAIT, login)
        .await
        .expect("the failed write releases the login")
        .unwrap()
        .unwrap()
        .hand_over();
    assert_eq!(
        (admitted.row.nation, admitted.row.race, admitted.row.class),
        (1, 12, 101),
        "the row is unchanged"
    );
    assert_eq!(*f.loads.reads.borrow(), 1);
    assert_eq!(nation_in_world(&f, id).await, 1);
}

#[tokio::test]
async fn a_login_given_up_while_it_waits_for_an_identity_write_loads_nothing() {
    // Re-review 2 m-F: the client gives up its zone login (the connection closes, so its answer
    // is no longer awaited) while the login waits for an identity write. World drops the
    // admission as any abandoned one; the write's end starts no load for it, and the account's
    // next login loads the committed row.
    let f = fixture(10);
    let (_dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let id = account.id;
    let key = f.session(&account).await;
    f.world.select(id, &key, character).await.unwrap();
    f.loads.writes.send_replace(false);
    let change = start_change(&f, nation_change(id));
    at_least(&f.loads.write_calls, 1).await;
    let login = start_login(&f, &key, character);
    round_trip(&f).await;
    login.abort();
    assert!(login.await.unwrap_err().is_cancelled());
    // The next message's sweep drops the abandoned admission.
    round_trip(&f).await;
    f.loads.writes.send_replace(true);
    change.await.unwrap().unwrap().unwrap();
    round_trip(&f).await;
    assert_eq!(*f.loads.reads.borrow(), 0, "no load for the login given up");
    f.world.select(id, &key, character).await.unwrap();
    let admitted = tokio::time::timeout(RELEASE_WAIT, start_login(&f, &key, character))
        .await
        .expect("the next login is admitted")
        .unwrap()
        .unwrap()
        .hand_over();
    assert_eq!(
        (admitted.row.nation, admitted.row.race, admitted.row.class),
        (2, 6, 212)
    );
    assert_eq!(*f.loads.reads.borrow(), 1);
    assert_eq!(nation_in_world(&f, id).await, 2);
}

/// Phase 4 Task 34: World's view (the chat's, a GM's lookup by name) follows a character service.
#[tokio::test]
async fn world_follows_a_new_name_and_nation() {
    let f = fixture(10);
    let (_dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    f.world.select(account.id, &key, character).await.unwrap();
    let _admitted = f
        .world
        .resolve_tcp_login(DORION_ENDPOINT, key.as_str(), character)
        .await
        .unwrap()
        .hand_over();
    assert_ne!(nation_in_world(&f, account.id).await, 2, "vacuum guard");
    let mut presence = f.world.subscribe_presence();
    f.world
        .player_changed(ro_game::world::PlayerChanged {
            character,
            name: "Newname".to_owned(),
            nation: 2,
        })
        .await;
    assert_eq!(nation_in_world(&f, account.id).await, 2);
    let players = f.world.players().await.unwrap();
    assert!(
        players
            .iter()
            .any(|p| p.character == character && p.name == "Newname")
    );
    // The chat hears that there is something new to ask for (Phase 6 Task 5).
    let again = presence.try_recv().expect("the player is announced again");
    assert_eq!(again.character, character);
    assert!(matches!(
        again.presence,
        ro_game::world::Presence::Online { peer: None, .. }
    ));
    assert!(presence.try_recv().is_err(), "once");
}
