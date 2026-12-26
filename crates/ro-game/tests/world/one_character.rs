//! One account, one character in the game (K365, docs/phase-8/one-character.md). World never admits a second
//! character of an account while one is in the game: the newer login waits at the handover barrier. The
//! login screen's "disconnect it?" answered yes ends the old stay through the kick path
//! ([`WorldHandle::kick_account_character`]). The yes is the duplicate-kick zone login (`LoginType=3`, K368 (1),
//! [`WorldHandle::resolve_kick_login_as`]); the server answer that opens the question is open (P8-ONECHAR-1).

use super::*;
use ro_game::world::{ClaimedIdentity, SessionEnded};
use tokio::sync::broadcast;

/// The cause World gives the session end of a stay its account's newer login kicked.
const KICKED_BY_LOGIN: &str = "kicked by a newer login of its account";

/// The next session end World announces.
async fn next_end(ends: &mut broadcast::Receiver<SessionEnded>) -> SessionEnded {
    tokio::time::timeout(PARKED, ends.recv())
        .await
        .expect("no session end")
        .unwrap()
}

/// The input is the leave of `character`'s admission `admission` for `reason`.
fn expect_leave(
    input: InstanceInput,
    character: CharacterId,
    admission: ro_game::world::AdmissionId,
    reason: LeaveReason,
) {
    match input {
        InstanceInput::PlayerLeave {
            character: c,
            admission: a,
            reason: r,
        } => {
            assert_eq!((c, a, r), (character, admission, reason));
        }
        other => panic!("expected PlayerLeave, got {other:?}"),
    }
}

/// Starts a kick by account in its own task.
fn kick_task(
    f: &Fixture,
    account: AccountId,
) -> JoinHandle<Result<Option<CharacterId>, WorldError>> {
    let world = f.world.clone();
    tokio::spawn(async move { world.kick_account_character(account).await })
}

/// Starts a duplicate-kick zone login (`LoginType=3`) of `account`'s `character` with `key` in its own task; the
/// login names the account as the client does (`MyUserId`, no account name).
fn kick_login_task(
    f: &Fixture,
    account: AccountId,
    key: &SessionKey,
    character: CharacterId,
) -> JoinHandle<Result<TcpAdmission, WorldError>> {
    let world = f.world.clone();
    let key = key.as_str().to_owned();
    tokio::spawn(async move {
        let claimed = ClaimedIdentity {
            account,
            account_name: None,
        };
        world
            .resolve_kick_login_as(ENDPOINT, &key, character, claimed, None)
            .await
    })
}

/// Another character of the account is selected while the first plays: the first is told to leave, and the
/// second's zone login waits until the first has left with its final save. The two are never in the game at
/// once.
#[tokio::test(start_paused = true)]
async fn a_second_character_of_an_account_is_never_admitted_beside_the_first() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let (ali, first_char) = f.account_with_character("Ali", DORION).await;
    let second_char = f.character(ali.id, "Ali_second", DORION).await;
    let key = f.session(&ali).await;
    let stay = f.enter(&ali, &key, first_char).await;

    let again = f.session(&ali).await;
    f.world.select(ali.id, &again, second_char).await.unwrap();
    expect_leave(
        dorion.recv().await.unwrap(),
        first_char,
        stay.admission,
        LeaveReason::Replaced,
    );
    let mut login = f.login_task(&again, second_char);
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the second character was admitted while the first is in the game"
    );
    assert_eq!(
        f.world.instance_of(first_char).await.unwrap().map(|i| i.id),
        Some(InstanceId(1)),
        "the first character is still the account's one in the game"
    );
    assert!(
        f.world.instance_of(second_char).await.unwrap().is_none(),
        "the second character is not in the game yet"
    );

    f.world
        .player_left(first_char, stay.admission, SaveCommitted::Saved)
        .unwrap();
    let admitted = login.await.unwrap().unwrap();
    assert_eq!(admitted.character, second_char);
    assert!(f.world.instance_of(first_char).await.unwrap().is_none());
}

/// The yes of the question: the account logged in again (its newer session replaced the stay's), and the
/// kick by account ends the old stay as a kick. The instance gets a kicked leave, the stay's side-service
/// sockets are told to close, its UDP credential is dead, the newer session stays, and the answer comes once
/// the leave with its final save is through World; the next zone login is admitted at once then.
#[tokio::test(start_paused = true)]
async fn a_kick_by_account_ends_the_old_stay_and_lets_the_new_login_in() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let mut ends = f.world.subscribe_session_ends();
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let first = f.session(&ali).await;
    let stay = f.enter(&ali, &first, ali_char).await;
    let second = f.session(&ali).await;

    let mut kick = kick_task(&f, ali.id);
    expect_leave(
        dorion.recv().await.unwrap(),
        ali_char,
        stay.admission,
        LeaveReason::Kicked,
    );
    assert!(
        tokio::time::timeout(PARKED, &mut kick).await.is_err(),
        "the kick was answered before the stay left"
    );

    // The instance plays the kick: the note first, the leave report after the final save.
    stay.leave.kicked();
    assert_eq!(
        next_end(&mut ends).await,
        SessionEnded {
            account: ali.id,
            character: ali_char,
            cause: KICKED_BY_LOGIN,
        }
    );
    assert!(
        f.world.session_account(&second).await.is_ok(),
        "the newer login's session stays"
    );
    rejected(
        f.world.session_account(&first).await,
        CredentialKind::SessionKey,
    );
    final_save(&f, ali_char, 4321).await;
    stay.leave.report(SaveCommitted::Saved);
    assert_eq!(kick.await.unwrap().unwrap(), Some(ali_char));
    rejected(
        f.world
            .resolve_udp_login(ENDPOINT, stay.guid_hash.as_str())
            .await,
        CredentialKind::GuidHash,
    );

    // The login goes on: nothing waits at the barrier any more.
    f.world.select(ali.id, &second, ali_char).await.unwrap();
    assert!(
        dorion.try_recv().is_err(),
        "no player of the account is left to drop"
    );
    let entered = tokio::time::timeout(PARKED, f.login_task(&second, ali_char))
        .await
        .expect("the new login waited")
        .unwrap()
        .unwrap();
    assert_eq!(entered.row.experience, 4321, "loaded after the final save");
    assert!(ends.try_recv().is_err(), "one end per kick");
}

/// A kick by account while the stay's own session is still the account's (no newer login): the stay's session
/// ends with it, as any kick's (Phase 8 Task 19).
#[tokio::test(start_paused = true)]
async fn a_kick_by_account_without_a_newer_login_ends_the_stays_session() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let mut ends = f.world.subscribe_session_ends();
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&ali).await;
    let stay = f.enter(&ali, &key, ali_char).await;

    let kick = kick_task(&f, ali.id);
    expect_leave(
        dorion.recv().await.unwrap(),
        ali_char,
        stay.admission,
        LeaveReason::Kicked,
    );
    stay.leave.kicked();
    assert_eq!(next_end(&mut ends).await.cause, "kicked");
    rejected(
        f.world.session_account(&key).await,
        CredentialKind::SessionKey,
    );
    stay.leave.report(SaveCommitted::Saved);
    assert_eq!(kick.await.unwrap().unwrap(), Some(ali_char));
}

/// Vacuum guard: an account without a character in the game is answered `None` at once, and nothing is
/// touched: no instance hears of it, no session ends, another account's player stays.
#[tokio::test(start_paused = true)]
async fn a_kick_by_account_touches_nothing_when_the_account_is_not_in_the_game() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let mut ends = f.world.subscribe_session_ends();
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;
    let ali_key = f.session(&ali).await;
    let kaan_key = f.session(&kaan).await;
    let _kaan = f.enter(&kaan, &kaan_key, kaan_char).await;
    // Ali has a session and a selection, but no character in the game.
    f.world.select(ali.id, &ali_key, ali_char).await.unwrap();

    let answer = tokio::time::timeout(PARKED, f.world.kick_account_character(ali.id))
        .await
        .expect("the kick of an account that is not in the game waited");
    assert_eq!(answer.unwrap(), None);
    assert!(dorion.try_recv().is_err(), "no instance was told anything");
    assert!(ends.try_recv().is_err(), "no session ended");
    assert!(f.world.session_account(&ali_key).await.is_ok());
    assert!(f.world.session_account(&kaan_key).await.is_ok());
    assert!(f.world.instance_of(kaan_char).await.unwrap().is_some());
    // The selection still admits Ali.
    let entered = f
        .world
        .resolve_tcp_login(ENDPOINT, ali_key.as_str(), ali_char)
        .await;
    assert!(entered.is_ok(), "{entered:?}");
}

/// K368 (1): the yes of "Disconnect Other Player?" is a `LoginType=3` zone login. The account logged in again and
/// selected (the selection drops the old player as today, K367); the duplicate-kick login then kicks the stay:
/// the instance gets a kicked leave, the stay's side-service sockets are told to close, the login's session
/// stays, and the login is admitted once the stay's leave with its final save is through World.
#[tokio::test(start_paused = true)]
async fn a_duplicate_kick_login_kicks_the_accounts_stay_and_is_admitted_after_its_final_save() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let mut ends = f.world.subscribe_session_ends();
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let first = f.session(&ali).await;
    let stay = f.enter(&ali, &first, ali_char).await;
    let second = f.session(&ali).await;
    f.world.select(ali.id, &second, ali_char).await.unwrap();
    expect_leave(
        dorion.recv().await.unwrap(),
        ali_char,
        stay.admission,
        LeaveReason::Replaced,
    );

    let mut login = kick_login_task(&f, ali.id, &second, ali_char);
    expect_leave(
        dorion.recv().await.unwrap(),
        ali_char,
        stay.admission,
        LeaveReason::Kicked,
    );
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the duplicate-kick login was admitted before the stay left"
    );

    // The instance plays the kick: the note first, the leave report after the final save.
    stay.leave.kicked();
    assert_eq!(
        next_end(&mut ends).await,
        SessionEnded {
            account: ali.id,
            character: ali_char,
            cause: KICKED_BY_LOGIN,
        }
    );
    assert!(
        f.world.session_account(&second).await.is_ok(),
        "the duplicate-kick login's session stays"
    );
    final_save(&f, ali_char, 4321).await;
    stay.leave.report(SaveCommitted::Saved);
    let entered = tokio::time::timeout(PARKED, login)
        .await
        .expect("the duplicate-kick login waited after the stay left")
        .unwrap()
        .unwrap();
    assert_eq!(entered.account, ali.id);
    assert_eq!(entered.character, ali_char);
    assert_eq!(entered.row.experience, 4321, "loaded after the final save");
    assert_ne!(entered.admission, stay.admission);
    rejected(
        f.world
            .resolve_udp_login(ENDPOINT, stay.guid_hash.as_str())
            .await,
        CredentialKind::GuidHash,
    );
    assert!(ends.try_recv().is_err(), "one end per kick");
}

/// K368 (1): a duplicate-kick login of an account without a character in the game is admitted as a `LoginType=1`
/// login: at once, and nothing else is touched.
#[tokio::test(start_paused = true)]
async fn a_duplicate_kick_login_without_a_character_in_the_game_is_admitted_as_a_first_login() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let mut ends = f.world.subscribe_session_ends();
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&ali).await;
    f.world.select(ali.id, &key, ali_char).await.unwrap();

    let entered = tokio::time::timeout(PARKED, kick_login_task(&f, ali.id, &key, ali_char))
        .await
        .expect("the duplicate-kick login of an account that is not in the game waited")
        .unwrap()
        .unwrap();
    assert_eq!(entered.account, ali.id);
    assert_eq!(entered.character, ali_char);
    assert!(dorion.try_recv().is_err(), "no instance was told anything");
    assert!(ends.try_recv().is_err(), "no session ended");
    assert!(f.world.session_account(&key).await.is_ok());
}

/// Vacuum guard (K368 (1)): a duplicate-kick login with a key no login issued, or with another account's selection,
/// is refused before anything is kicked: the account's stay plays on with its session. The same stay is then
/// kicked by a login with the right credential, so the silence above is not a kick that never comes.
#[tokio::test(start_paused = true)]
async fn a_duplicate_kick_login_with_a_wrong_credential_is_refused_and_kicks_nobody() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let mut ends = f.world.subscribe_session_ends();
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;
    let first = f.session(&ali).await;
    let stay = f.enter(&ali, &first, ali_char).await;

    let wrong = SessionKey::new("00112233445566778899aabbccddeeff".to_owned());
    let refused = tokio::time::timeout(PARKED, kick_login_task(&f, ali.id, &wrong, ali_char))
        .await
        .expect("the refusal waited")
        .unwrap();
    rejected(refused, CredentialKind::SessionKey);
    // Kaan's live selection presented as Ali's.
    let kaan_key = f.session(&kaan).await;
    f.world.select(kaan.id, &kaan_key, kaan_char).await.unwrap();
    let foreign = tokio::time::timeout(PARKED, kick_login_task(&f, ali.id, &kaan_key, kaan_char))
        .await
        .expect("the refusal waited")
        .unwrap();
    assert!(
        matches!(foreign, Err(WorldError::IdentityMismatch)),
        "{foreign:?}"
    );

    assert!(dorion.try_recv().is_err(), "nobody was told to leave");
    assert!(ends.try_recv().is_err(), "no session ended");
    assert!(f.world.session_account(&first).await.is_ok());
    assert_eq!(
        f.world.instance_of(ali_char).await.unwrap().map(|i| i.id),
        Some(InstanceId(1)),
        "the stay is still in the game"
    );

    let again = f.session(&ali).await;
    f.world.select(ali.id, &again, ali_char).await.unwrap();
    expect_leave(
        dorion.recv().await.unwrap(),
        ali_char,
        stay.admission,
        LeaveReason::Replaced,
    );
    let _login = kick_login_task(&f, ali.id, &again, ali_char);
    expect_leave(
        dorion.recv().await.unwrap(),
        ali_char,
        stay.admission,
        LeaveReason::Kicked,
    );
}

/// K368 (1): a duplicate-kick login with the stay's own session (the account selected again without a new
/// `/login`) keeps that session: the kick closes the stay's side-service sockets, and the login is admitted
/// after the stay's final save.
#[tokio::test(start_paused = true)]
async fn a_duplicate_kick_login_of_the_stays_own_session_keeps_the_session() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let mut ends = f.world.subscribe_session_ends();
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&ali).await;
    let stay = f.enter(&ali, &key, ali_char).await;
    f.world.select(ali.id, &key, ali_char).await.unwrap();
    expect_leave(
        dorion.recv().await.unwrap(),
        ali_char,
        stay.admission,
        LeaveReason::Replaced,
    );

    let login = kick_login_task(&f, ali.id, &key, ali_char);
    expect_leave(
        dorion.recv().await.unwrap(),
        ali_char,
        stay.admission,
        LeaveReason::Kicked,
    );
    stay.leave.kicked();
    assert_eq!(
        next_end(&mut ends).await,
        SessionEnded {
            account: ali.id,
            character: ali_char,
            cause: KICKED_BY_LOGIN,
        }
    );
    assert!(
        f.world.session_account(&key).await.is_ok(),
        "the session goes on with the duplicate-kick login"
    );
    stay.leave.report(SaveCommitted::Saved);
    let entered = tokio::time::timeout(PARKED, login)
        .await
        .expect("the duplicate-kick login waited after the stay left")
        .unwrap()
        .unwrap();
    assert_eq!(entered.character, ali_char);
    assert!(ends.try_recv().is_err(), "one end per kick");
}
