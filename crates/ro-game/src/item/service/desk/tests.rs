//! The desk's own tests: the password, its waits, its queue (Phase 4 Task 11c, K198 (1)).

use super::*;
use ro_protocol::FString;
use ro_util::ManualClock;

const ACCOUNT: AccountId = AccountId(3);

fn typed(text: &str) -> SealPassword {
    SealPassword::from_wire(Some(FString::new(text))).unwrap()
}

async fn ask(
    desk: &SealDesk,
    account: AccountId,
    password: &str,
    stored: Option<&PasswordHash>,
) -> SealVerdict {
    let (reply, answer) = oneshot::channel();
    let check = SealCheck {
        account,
        password: typed(password),
        stored: stored.cloned(),
        purpose: SealPurpose::Lock,
        reply,
    };
    desk.send(check).await.unwrap();
    answer.await.unwrap()
}

fn desk() -> (SealDesk, Arc<ManualClock>) {
    let clock = Arc::new(ManualClock::new(0));
    let desk = spawn_seal_desk(PasswordHasher::for_tests(2), Arc::clone(&clock) as _);
    (desk, clock)
}

#[tokio::test]
async fn the_password_passes_alone_and_with_one_more_digit() {
    let (desk, _clock) = desk();
    let SealVerdict::New(stored) = ask(&desk, ACCOUNT, "1234", None).await else {
        panic!("the hash of a new password");
    };
    let hasher = PasswordHasher::for_tests(1);
    assert!(hasher.verify("1234", &stored).await.unwrap());
    for right in ["1234", "12340", "12349", "1234"] {
        let verdict = ask(&desk, ACCOUNT, right, Some(&stored)).await;
        assert_eq!(verdict, SealVerdict::Correct, "{right}");
    }
    for wrong in ["1235", "123400", "01234"] {
        let verdict = ask(&desk, ACCOUNT, wrong, Some(&stored)).await;
        assert_eq!(verdict, SealVerdict::Wrong(Duration::ZERO), "{wrong}");
    }
    assert_eq!(
        ask(&desk, ACCOUNT, "1234567890", None).await,
        SealVerdict::Unavailable,
        "ten digits are no new password"
    );
}

/// The count is the account's: whoever asks, and however often it comes back.
#[tokio::test]
async fn wrong_passwords_make_the_account_wait_and_a_right_one_is_not_heard_meanwhile() {
    let (desk, clock) = desk();
    let stored = PasswordHasher::for_tests(1).hash("1234").await.unwrap();
    for _ in 0..5 {
        let verdict = ask(&desk, ACCOUNT, "9999", Some(&stored)).await;
        assert_eq!(verdict, SealVerdict::Wrong(Duration::ZERO));
    }
    let minute = Duration::from_secs(60);
    let sixth = ask(&desk, ACCOUNT, "9999", Some(&stored)).await;
    assert_eq!(sixth, SealVerdict::Wrong(minute));
    clock.advance(Duration::from_secs(59));
    assert_eq!(
        ask(&desk, ACCOUNT, "1234", Some(&stored)).await,
        SealVerdict::Wait(Duration::from_secs(1))
    );
    let other = ask(&desk, AccountId(4), "1234", Some(&stored)).await;
    assert_eq!(other, SealVerdict::Correct, "another account");
    clock.advance(Duration::from_secs(1));
    let right = ask(&desk, ACCOUNT, "1234", Some(&stored)).await;
    assert_eq!(right, SealVerdict::Correct);
    let again = ask(&desk, ACCOUNT, "9999", Some(&stored)).await;
    assert_eq!(again, SealVerdict::Wrong(Duration::ZERO), "counted from 0");
}

/// Phase 8 Task 12: the player in the game carries the hash it was loaded with; after a change in
/// the web panel only the new password passes, and the wait of the wrong ones is over.
#[tokio::test]
async fn a_password_changed_outside_the_game_counts_at_once() {
    let clock = Arc::new(ManualClock::new(0));
    let (desk, changes) =
        spawn_seal_desk_with_changes(PasswordHasher::for_tests(2), Arc::clone(&clock) as _);
    let hasher = PasswordHasher::for_tests(1);
    let loaded = hasher.hash("1234").await.unwrap();
    for _ in 0..6 {
        let verdict = ask(&desk, ACCOUNT, "9999", Some(&loaded)).await;
        assert!(matches!(verdict, SealVerdict::Wrong(_)), "{verdict:?}");
    }
    let waits = ask(&desk, ACCOUNT, "1234", Some(&loaded)).await;
    assert!(
        matches!(waits, SealVerdict::Wait(_)),
        "vacuum guard: {waits:?}"
    );
    let (taken, done) = oneshot::channel();
    let changed = SealChanged {
        account: ACCOUNT,
        stored: hasher.hash("5678").await.unwrap(),
        taken,
    };
    changes.send(changed).await.unwrap();
    done.await.unwrap();
    let old = ask(&desk, ACCOUNT, "1234", Some(&loaded)).await;
    assert_eq!(old, SealVerdict::Wrong(Duration::ZERO), "the old password");
    let new = ask(&desk, ACCOUNT, "5678", Some(&loaded)).await;
    assert_eq!(new, SealVerdict::Correct, "the new password");
    // Another account is judged by what it brings.
    let other = ask(&desk, AccountId(4), "1234", Some(&loaded)).await;
    assert_eq!(other, SealVerdict::Correct);
    // The desk goes on without a panel.
    drop(changes);
    let later = ask(&desk, ACCOUNT, "5678", Some(&loaded)).await;
    assert_eq!(later, SealVerdict::Correct);
}

/// A desk whose checks never end: no hash may run.
fn stuck_desk() -> SealDesk {
    let permits = Arc::new(tokio::sync::Semaphore::new(0));
    spawn_seal_desk(
        PasswordHasher::with_limiter(permits),
        Arc::new(ManualClock::new(0)),
    )
}

/// Asks without waiting for the answer.
fn queue(desk: &SealDesk, account: AccountId) -> Option<oneshot::Receiver<SealVerdict>> {
    let (reply, answer) = oneshot::channel();
    let check = SealCheck {
        account,
        password: typed("9999"),
        stored: Some(PasswordHash::new("$argon2id$garbage").unwrap()),
        purpose: SealPurpose::Lock,
        reply,
    };
    desk.try_send(check).ok().map(|()| answer)
}

/// Checks that wait are bounded: a flood fills the queue, and the next one is turned away.
#[tokio::test]
async fn a_flood_fills_the_queue() {
    let desk = stuck_desk();
    let mut waiting = Vec::new();
    for account in 0..1_000 {
        let Some(answer) = queue(&desk, AccountId(account)) else {
            break;
        };
        waiting.push(answer);
        tokio::task::yield_now().await;
    }
    assert!(waiting.len() < 100, "{} checks were taken", waiting.len());
    assert!(waiting.len() > 20, "vacuum guard: {}", waiting.len());
}

/// Attempts under way at the same time count each other: five are free and the sixth starts the
/// wait, so the next ones are not judged, whatever the ones before them come to.
#[tokio::test]
async fn attempts_under_way_count_each_other() {
    let desk = stuck_desk();
    let mut waiting: Vec<_> = (0..8).map(|_| queue(&desk, ACCOUNT).unwrap()).collect();
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
    let answers: Vec<Option<SealVerdict>> = waiting
        .iter_mut()
        .map(|answer| answer.try_recv().ok())
        .collect();
    let minute = Some(SealVerdict::Wait(Duration::from_secs(60)));
    assert_eq!(answers[..6], [const { None }; 6], "under way");
    assert_eq!(answers[6..], [minute.clone(), minute]);
}

/// A stored hash nobody can read is a fault, not a wrong password.
#[tokio::test]
async fn an_unreadable_hash_costs_no_attempt() {
    let (desk, _clock) = desk();
    let bad = PasswordHash::new("$argon2id$garbage").unwrap();
    for _ in 0..8 {
        assert_eq!(
            ask(&desk, ACCOUNT, "1234", Some(&bad)).await,
            SealVerdict::Unavailable
        );
    }
}
