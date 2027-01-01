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
//!
//! **A password changed outside the game** (the account web panel, Phase 8 Task 12). The panel asks the
//! same desk about the old password, so there is one count of wrong ones, and tells it the new hash once
//! the database holds it ([`SealChanged`]). A player in the game still carries the hash it was loaded
//! with; the desk judges by the new one from then on, for every instance and every later entry alike, so
//! no message has to reach the player and none can come too late.
//!
//! **The 2FA code** (K412 (2), K411 (5)). A desk started with a [`TotpSource`]
//! ([`spawn_seal_desk_with_totp`]) reads the account's two-factor state itself at every check of the game
//! ([`SealPurpose::Lock`], [`SealPurpose::Unlock`]): with 2FA on, the typed digits must be the current
//! 6-digit code (no extra digit, K194 does not apply), and its wrong ones count in the same attempts as wrong
//! passwords (K198 (1)); a failed read or a secret the server cannot open is [`SealVerdict::Unavailable`];
//! without 2FA the seal password is judged as before. A code is taken once: the step of the last code taken
//! is kept for each account, and that step or an older one is wrong (RFC 6238 section 5.2). With 2FA on no
//! seal password is ever made. Whether an unlock has anything to be judged by (2FA or a seal password) is
//! decided here too ([`SealVerdict::NoPassword`]), since only the desk knows the 2FA state. The panel asks
//! the desk for the old seal password ([`SealPurpose::SealPassword`], never the code) and for the code that
//! switches 2FA off ([`SealPurpose::TwoFactorCode`], never the seal password).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use ro_db::totp::DRIFT_STEPS;
use ro_db::{PasswordError, PasswordHash, PasswordHasher};
use ro_util::{AccountId, Clock};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

use super::attempts::Attempts;
use super::password::SealPassword;
use super::two_factor::{CodeCheck, TotpSource};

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
    /// The stored password; `None` asks for the hash of a new one (for [`SealPurpose::Lock`]).
    pub stored: Option<PasswordHash>,
    /// What the digits are checked for: it decides whether the 2FA code or the seal password is asked.
    pub purpose: SealPurpose,
    /// Where the answer goes.
    pub reply: oneshot::Sender<SealVerdict>,
}

/// What a check is for (K412 (2)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealPurpose {
    /// The game locks an open item: the 2FA code while it is on, else the seal password; an account without
    /// either makes the typed digits its seal password (K193 (2)).
    Lock,
    /// The game unlocks a protected item: as [`SealPurpose::Lock`], but nothing is made: an account without
    /// either is [`SealVerdict::NoPassword`].
    Unlock,
    /// The panel judges the old seal password of a change: never the 2FA code.
    SealPassword,
    /// The panel judges the 2FA code that switches it off: never the seal password.
    TwoFactorCode,
}

/// The desk's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SealVerdict {
    /// The password is the stored one, or the stored one and one more digit.
    Correct,
    /// The account has 2FA on and the digits are its current code, not used before (K412 (2)).
    CodeCorrect,
    /// The hash of the new password.
    New(PasswordHash),
    /// The password is wrong; the account waits this long before its next attempt is judged.
    Wrong(Duration),
    /// The account has 2FA on and the digits are no code of it now, or one used already; the wait as
    /// [`SealVerdict::Wrong`]'s.
    WrongCode(Duration),
    /// Nothing to judge the digits by: an unlock of an account with neither 2FA nor a seal password, or the
    /// panel's 2FA check of an account without 2FA.
    NoPassword,
    /// Not judged: the account still waits this long.
    Wait(Duration),
    /// The check could not be made.
    Unavailable,
}

/// The address of the desk.
pub type SealDesk = mpsc::Sender<SealCheck>;

/// The database holds another protection password for an account than before.
#[derive(Debug)]
pub struct SealChanged {
    /// The account.
    pub account: AccountId,
    /// The hash the database holds now.
    pub stored: PasswordHash,
    /// Answered once every later check is judged by it.
    pub taken: oneshot::Sender<()>,
}

/// Where changed passwords are told ([`spawn_seal_desk_with_changes`]).
pub type SealChanges = mpsc::Sender<SealChanged>;

/// Starts the desk; it ends when every [`SealDesk`] is dropped.
pub fn spawn_seal_desk(hasher: PasswordHasher, clock: Arc<dyn Clock>) -> SealDesk {
    spawn_seal_desk_with_changes(hasher, clock).0
}

/// [`spawn_seal_desk`] with the address for passwords changed outside the game.
pub fn spawn_seal_desk_with_changes(
    hasher: PasswordHasher,
    clock: Arc<dyn Clock>,
) -> (SealDesk, SealChanges) {
    spawn(hasher, clock, None)
}

/// [`spawn_seal_desk_with_changes`] that asks the 2FA code of the accounts that have it on (K412 (2)).
pub fn spawn_seal_desk_with_totp(
    hasher: PasswordHasher,
    clock: Arc<dyn Clock>,
    totp: TotpSource,
) -> (SealDesk, SealChanges) {
    spawn(hasher, clock, Some(totp))
}

fn spawn(
    hasher: PasswordHasher,
    clock: Arc<dyn Clock>,
    totp: Option<TotpSource>,
) -> (SealDesk, SealChanges) {
    let (tx, rx) = mpsc::channel(QUEUE);
    let (changes, changed) = mpsc::channel(QUEUE);
    tokio::spawn(run(rx, changed, hasher, clock, totp));
    (tx, changes)
}

/// What the digits came to before the replay of a code is ruled out.
#[derive(Debug)]
enum Judgement {
    /// Settled as it is.
    Verdict(SealVerdict),
    /// The 2FA code of this step.
    Code(i64),
}

/// What a check came to, before the account's count is settled.
type Judged = (
    AccountId,
    Result<Judgement, PasswordError>,
    oneshot::Sender<SealVerdict>,
);

/// A check as it is judged, off the desk's loop.
struct Asked {
    account: AccountId,
    password: SealPassword,
    stored: Option<PasswordHash>,
    purpose: SealPurpose,
    /// The Unix time of the check, in seconds.
    unix_s: i64,
}

/// The 2FA code while the account has it on, else the hash of the new password or whether the typed
/// digits hold the stored one (module documentation).
async fn judge(
    hasher: &PasswordHasher,
    totp: Option<&TotpSource>,
    asked: &Asked,
) -> Result<Judgement, PasswordError> {
    if asked.purpose != SealPurpose::SealPassword {
        let checked = match totp {
            Some(totp) => {
                totp.check(asked.account, asked.password.typed(), asked.unix_s)
                    .await
            }
            None => CodeCheck::NotSet,
        };
        let verdict = match checked {
            CodeCheck::Matched(step) => return Ok(Judgement::Code(step)),
            CodeCheck::Wrong => SealVerdict::WrongCode(Duration::ZERO),
            CodeCheck::Unavailable => SealVerdict::Unavailable,
            CodeCheck::NotSet => return judge_password(hasher, totp.is_some(), asked).await,
        };
        return Ok(Judgement::Verdict(verdict));
    }
    judge_password(hasher, totp.is_some(), asked).await
}

/// The seal password of an account without 2FA on (`has_totp`: whether the desk can read the 2FA state).
async fn judge_password(
    hasher: &PasswordHasher,
    has_totp: bool,
    asked: &Asked,
) -> Result<Judgement, PasswordError> {
    let verdict = match (asked.purpose, asked.stored.as_ref()) {
        (SealPurpose::TwoFactorCode, _) if has_totp => SealVerdict::NoPassword,
        (SealPurpose::TwoFactorCode, _) => SealVerdict::Unavailable,
        (SealPurpose::Lock, None) => match asked.password.as_new() {
            Some(new) => SealVerdict::New(hasher.hash(new).await?),
            None => SealVerdict::Unavailable,
        },
        (SealPurpose::Unlock, None) => SealVerdict::NoPassword,
        (SealPurpose::SealPassword, None) => SealVerdict::Unavailable,
        (SealPurpose::Lock | SealPurpose::Unlock | SealPurpose::SealPassword, Some(stored)) => {
            let mut verdict = SealVerdict::Wrong(Duration::ZERO);
            for candidate in asked.password.candidates() {
                if hasher.verify(candidate, stored).await? {
                    verdict = SealVerdict::Correct;
                    break;
                }
            }
            verdict
        }
    };
    Ok(Judgement::Verdict(verdict))
}

/// The steps of the last code taken, by account; a step this far behind the newest one taken can no longer
/// be typed in time, so it is forgotten.
#[derive(Debug, Default)]
struct UsedCodes(HashMap<AccountId, i64>);

impl UsedCodes {
    /// Takes the code of `step` for `account`; `false` when that step or a later one was taken already.
    fn take(&mut self, account: AccountId, step: i64) -> bool {
        if self.0.get(&account).is_some_and(|last| *last >= step) {
            return false;
        }
        let oldest = step.saturating_sub(DRIFT_STEPS.saturating_mul(2));
        self.0.retain(|_, last| *last >= oldest);
        self.0.insert(account, step);
        true
    }
}

async fn run(
    mut checks: mpsc::Receiver<SealCheck>,
    mut changes: mpsc::Receiver<SealChanged>,
    hasher: PasswordHasher,
    clock: Arc<dyn Clock>,
    totp: Option<TotpSource>,
) {
    let mut attempts = Attempts::default();
    let mut used = UsedCodes::default();
    // The passwords changed since the start: one hash for each account that changed its own.
    let mut current: HashMap<AccountId, PasswordHash> = HashMap::new();
    let mut running: JoinSet<Judged> = JoinSet::new();
    loop {
        tokio::select! {
            // Without a panel the channel is closed: the branch is then off.
            Some(SealChanged { account, stored, taken }) = changes.recv() => {
                current.insert(account, stored);
                attempts.correct(account);
                let _ = taken.send(());
            }
            check = checks.recv(), if running.len() < RUNNING => {
                let Some(mut check) = check else { break };
                if check.stored.is_some() && let Some(newer) = current.get(&check.account) {
                    check.stored = Some(newer.clone());
                }
                if let Err(left) = attempts.take(check.account, clock.now()) {
                    let _ = check.reply.send(SealVerdict::Wait(left));
                    continue;
                }
                let hasher = hasher.clone();
                let totp = totp.clone();
                let unix_s = clock.unix_millis().div_euclid(1000);
                running.spawn(async move {
                    let SealCheck { account, password, stored, purpose, reply } = check;
                    let asked = Asked { account, password, stored, purpose, unix_s };
                    let judged = judge(&hasher, totp.as_ref(), &asked).await;
                    (account, judged, reply)
                });
            }
            Some(done) = running.join_next() => {
                match done {
                    Ok(judged) => settle(&mut attempts, &mut used, judged, clock.as_ref()),
                    // The attempt stays counted; the player hears that no answer came.
                    Err(error) => tracing::error!(%error, "protection password check failed"),
                }
            }
        }
    }
}

/// Settles the count of a finished check and answers it. An answer nobody waits for is dropped: the
/// player left, and its attempt counts all the same.
fn settle(
    attempts: &mut Attempts,
    used: &mut UsedCodes,
    (account, judged, reply): Judged,
    clock: &dyn Clock,
) {
    let wrong = |attempts: &Attempts, is_code: bool| {
        let wait = attempts.wait_left(account, clock.now());
        if is_code {
            tracing::info!(
                account_id = account.0,
                wait_s = wait.as_secs(),
                "wrong 2fa code"
            );
            SealVerdict::WrongCode(wait)
        } else {
            tracing::info!(
                account_id = account.0,
                wait_s = wait.as_secs(),
                "wrong protection password"
            );
            SealVerdict::Wrong(wait)
        }
    };
    let verdict = match judged {
        Ok(Judgement::Code(step)) if used.take(account, step) => {
            attempts.correct(account);
            SealVerdict::CodeCorrect
        }
        // A code taken once already: as a wrong one.
        Ok(Judgement::Code(_) | Judgement::Verdict(SealVerdict::WrongCode(_))) => {
            wrong(&*attempts, true)
        }
        Ok(Judgement::Verdict(SealVerdict::Wrong(_))) => wrong(&*attempts, false),
        Ok(Judgement::Verdict(SealVerdict::Correct)) => {
            attempts.correct(account);
            SealVerdict::Correct
        }
        Ok(Judgement::Verdict(verdict)) => {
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
mod two_factor_tests;

#[cfg(test)]
mod tests;
