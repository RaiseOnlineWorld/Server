//! The check of the protection password off the tick (Phase 4 Task 11c; R-ARCH-1, R-RUST-6): one task of
//! the process ([`spawn_seal_desk`]) that every instance asks through its bounded queue.
//!
//! An Argon2id check costs tens of milliseconds of CPU, so the tick only queues a [`SealCheck`] with
//! `try_send` and polls the answer later. The desk owns the attempt counts ([`super::attempts`]): they are
//! its own state, reached by messages only (R-ARCH-3). The checks run beside each other on the blocking
//! pool, at most as many as the desk's [`PasswordHasher`] permits. The desk takes no more than [`RUNNING`]
//! from its queue, so a flood fills the queue and is turned away there: checks for an account without a
//! password, and correct ones, meet no wait and can be repeated.
//!
//! The desk knows no item and writes nothing: the hash of a new password goes back to the instance, which
//! stores it in the transaction of the first protected item.

use std::sync::Arc;
use std::time::Duration;

use ro_db::{PasswordError, PasswordHash, PasswordHasher};
use ro_util::{AccountId, Clock};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

use super::attempts::Attempts;
use super::password::SealPassword;

/// Checks that wait for the desk: a player has one at a time, so a full queue means a flood. One that
/// finds it full is answered "not available" at once instead of waiting for seconds.
const QUEUE: usize = 64;
/// Checks the desk works on at once, those that wait for a permit of the hasher included; it takes the
/// next one from the queue only when there are fewer.
const RUNNING: usize = 8;

/// One check asked of the desk.
#[derive(Debug)]
pub struct SealCheck {
    /// The account whose password it is.
    pub account: AccountId,
    /// The password as typed.
    pub password: SealPassword,
    /// The stored password; `None` asks for the hash of a new one.
    pub stored: Option<PasswordHash>,
    /// Where the answer goes.
    pub reply: oneshot::Sender<SealVerdict>,
}

/// The desk's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SealVerdict {
    /// The password is the stored one, or the stored one and one more digit.
    Correct,
    /// The hash of the new password.
    New(PasswordHash),
    /// The password is wrong; the account waits this long before its next attempt is judged.
    Wrong(Duration),
    /// Not judged: the account still waits this long.
    Wait(Duration),
    /// The check could not be made.
    Unavailable,
}

/// The address of the desk.
pub type SealDesk = mpsc::Sender<SealCheck>;

/// Starts the desk; it ends when every [`SealDesk`] is dropped.
pub fn spawn_seal_desk(hasher: PasswordHasher, clock: Arc<dyn Clock>) -> SealDesk {
    let (tx, rx) = mpsc::channel(QUEUE);
    tokio::spawn(run(rx, hasher, clock));
    tx
}

/// What a check came to, before the account's count is settled.
type Judged = (
    AccountId,
    Result<SealVerdict, PasswordError>,
    oneshot::Sender<SealVerdict>,
);

/// The hash of the new password, or whether the typed digits hold the stored one.
async fn judge(
    hasher: &PasswordHasher,
    password: &SealPassword,
    stored: Option<&PasswordHash>,
) -> Result<SealVerdict, PasswordError> {
    let Some(stored) = stored else {
        return Ok(match password.as_new() {
            Some(new) => SealVerdict::New(hasher.hash(new).await?),
            None => SealVerdict::Unavailable,
        });
    };
    for candidate in password.candidates() {
        if hasher.verify(candidate, stored).await? {
            return Ok(SealVerdict::Correct);
        }
    }
    Ok(SealVerdict::Wrong(Duration::ZERO))
}

async fn run(mut checks: mpsc::Receiver<SealCheck>, hasher: PasswordHasher, clock: Arc<dyn Clock>) {
    let mut attempts = Attempts::default();
    let mut running: JoinSet<Judged> = JoinSet::new();
    loop {
        tokio::select! {
            check = checks.recv(), if running.len() < RUNNING => {
                let Some(check) = check else { break };
                if let Err(left) = attempts.take(check.account, clock.now()) {
                    let _ = check.reply.send(SealVerdict::Wait(left));
                    continue;
                }
                let hasher = hasher.clone();
                running.spawn(async move {
                    let SealCheck { account, password, stored, reply } = check;
                    let judged = judge(&hasher, &password, stored.as_ref()).await;
                    (account, judged, reply)
                });
            }
            Some(done) = running.join_next() => {
                match done {
                    Ok(judged) => settle(&mut attempts, judged, clock.as_ref()),
                    // The attempt stays counted; the player hears that no answer came.
                    Err(error) => tracing::error!(%error, "protection password check failed"),
                }
            }
        }
    }
}

/// Settles the count of a finished check and answers it. An answer nobody waits for is dropped: the
/// player left, and its attempt counts all the same.
fn settle(attempts: &mut Attempts, (account, judged, reply): Judged, clock: &dyn Clock) {
    let verdict = match judged {
        Ok(SealVerdict::Wrong(_)) => {
            let wait = attempts.wait_left(account, clock.now());
            tracing::info!(
                account_id = account.0,
                wait_s = wait.as_secs(),
                "wrong protection password"
            );
            SealVerdict::Wrong(wait)
        }
        Ok(SealVerdict::Correct) => {
            attempts.correct(account);
            SealVerdict::Correct
        }
        Ok(verdict) => {
            attempts.undone(account);
            verdict
        }
        Err(error) => {
            attempts.undone(account);
            tracing::error!(account_id = account.0, %error, "protection password check failed");
            SealVerdict::Unavailable
        }
    };
    let _ = reply.send(verdict);
}

#[cfg(test)]
mod tests {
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
}
