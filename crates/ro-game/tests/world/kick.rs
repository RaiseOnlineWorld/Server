//! A kick ends the login session of its stay (Phase 8 Task 19, "a kick closes every link"): the instance tells
//! World with the stay's [`LeaveReporter::kicked`](ro_game::world::LeaveReporter::kicked) before its leave
//! report, World ends the session the stay was admitted with and announces it, so the side services close its
//! sockets. An honest leave ends no session, and a newer login of the account keeps its own.

use super::*;
use ro_game::world::SessionEnded;
use tokio::sync::broadcast;

/// The next session end World announces.
async fn next_end(ends: &mut broadcast::Receiver<SessionEnded>) -> SessionEnded {
    tokio::time::timeout(PARKED, ends.recv())
        .await
        .expect("no session end")
        .unwrap()
}

#[tokio::test(start_paused = true)]
async fn a_kick_ends_the_session_of_its_stay_and_announces_it() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let mut ends = f.world.subscribe_session_ends();
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;
    let (ali_key, kaan_key) = (f.session(&ali).await, f.session(&kaan).await);
    let stay = f.enter(&ali, &ali_key, ali_char).await;
    let _kaan = f.enter(&kaan, &kaan_key, kaan_char).await;

    stay.leave.kicked();
    assert_eq!(
        next_end(&mut ends).await,
        SessionEnded {
            account: ali.id,
            character: ali_char,
            cause: "kicked",
        }
    );
    rejected(
        f.world.session_account(&ali_key).await,
        CredentialKind::SessionKey,
    );
    // Vacuum guard: the other player's session stays, and one end was announced.
    assert!(f.world.session_account(&kaan_key).await.is_ok());
    assert!(ends.try_recv().is_err(), "one end per kick");

    // The leave report after the final save still ends the stay: the next login is not held at the barrier.
    stay.leave.report(SaveCommitted::Saved);
    let new = f.session(&ali).await;
    f.world.select(ali.id, &new, ali_char).await.unwrap();
    let entered = tokio::time::timeout(PARKED, f.login_task(&new, ali_char))
        .await
        .expect("the next login waited")
        .unwrap();
    assert!(entered.is_ok(), "{entered:?}");
    assert!(ends.try_recv().is_err(), "the leave report ends no session");
}

/// A logout, a lost connection, a zone or channel change: the leave reports its final save only, and the
/// session goes on (the sockets of the same login stay open).
#[tokio::test(start_paused = true)]
async fn an_honest_leave_ends_no_session() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let mut ends = f.world.subscribe_session_ends();
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&ali).await;
    let stay = f.enter(&ali, &key, ali_char).await;
    let mut presence = f.world.subscribe_presence();

    stay.leave.report(SaveCommitted::Saved);
    let offline = PresenceUpdate {
        character: ali_char,
        presence: Presence::Offline,
    };
    // The leave is through World once its presence update is out; a kick note would have come before it.
    assert_eq!(next_presence(&mut presence).await, offline);
    assert!(ends.try_recv().is_err(), "an honest leave ends no session");
    assert!(f.world.session_account(&key).await.is_ok());
    // Vacuum guard: the same session can still select and enter again.
    let again = f.enter(&ali, &key, ali_char).await;
    again.leave.kicked();
    assert_eq!(next_end(&mut ends).await.character, ali_char);
}

/// The account logged in again before the kick reached World (the newest `/login` replaces the session at
/// once): the kick ends only the stay's own session, never the newer one.
#[tokio::test(start_paused = true)]
async fn a_kick_leaves_a_newer_login_of_the_account_in_place() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let mut ends = f.world.subscribe_session_ends();
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let first = f.session(&ali).await;
    let stay = f.enter(&ali, &first, ali_char).await;
    let second = f.session(&ali).await;

    stay.leave.kicked();
    // World takes the note before this request (leave notes first).
    assert!(f.world.session_account(&second).await.is_ok());
    assert!(ends.try_recv().is_err(), "nothing ended");
    rejected(
        f.world.session_account(&first).await,
        CredentialKind::SessionKey,
    );
}
