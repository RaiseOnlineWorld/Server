//! The desk with the 2FA code (K412 (2)): an account with 2FA on locks and unlocks with its current code
//! only, a code is taken once, wrong codes count with wrong passwords (K198 (1)), and the panel's two checks
//! never mix the code and the seal password.

#![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

use std::sync::Arc;
use std::time::Duration;

use ro_db::totp::{NONCE_BYTES, STEP_SECONDS, TotpKey, TotpSecret, seal};
use ro_db::{PasswordHash, PasswordHasher};
use ro_protocol::FString;
use ro_util::{AccountId, ManualClock};
use tokio::sync::oneshot;

use super::super::two_factor::{MemTotpLookup, TotpLookup, TotpSource};
use super::*;

const ACCOUNT: AccountId = AccountId(3);
/// RFC 6238 appendix B: at T = 1111111111 the secret "12345678901234567890" gives ...050471, and the step
/// before (T = 1111111109) ...081804.
const NOW_MS: i64 = 1_111_111_111_000;
const CODE: &str = "050471";
const CODE_BEFORE: &str = "081804";

fn key() -> TotpKey {
    TotpKey::new(&"k".repeat(32)).unwrap()
}

fn sealed() -> Vec<u8> {
    let secret = TotpSecret::from_bytes(*b"12345678901234567890");
    seal(&key(), &secret, [5; NONCE_BYTES])
}

struct Desk {
    desk: SealDesk,
    lookup: Arc<MemTotpLookup>,
    clock: Arc<ManualClock>,
}

/// A desk with 2FA, `ACCOUNT` has it on.
fn desk() -> Desk {
    let clock = Arc::new(ManualClock::new(NOW_MS));
    let lookup = Arc::new(MemTotpLookup::default());
    lookup.enable(ACCOUNT, sealed());
    let totp = TotpSource {
        lookup: Arc::clone(&lookup) as Arc<dyn TotpLookup>,
        key: Some(key()),
    };
    let (desk, _changes) =
        spawn_seal_desk_with_totp(PasswordHasher::for_tests(2), Arc::clone(&clock) as _, totp);
    Desk {
        desk,
        lookup,
        clock,
    }
}

async fn ask(
    desk: &SealDesk,
    typed: &str,
    stored: Option<&PasswordHash>,
    purpose: SealPurpose,
) -> SealVerdict {
    let (reply, answer) = oneshot::channel();
    let check = SealCheck {
        account: ACCOUNT,
        password: SealPassword::from_wire(Some(FString::new(typed))).unwrap(),
        stored: stored.cloned(),
        purpose,
        reply,
    };
    desk.send(check).await.unwrap();
    answer.await.unwrap()
}

#[tokio::test]
async fn a_lock_with_2fa_takes_the_current_code_once() {
    let d = desk();
    assert_eq!(
        ask(&d.desk, CODE, None, SealPurpose::Lock).await,
        SealVerdict::CodeCorrect,
        "no seal password is made"
    );
    // RFC 6238 section 5.2: the same code, or the one before it, is not taken again.
    for used in [CODE, CODE_BEFORE] {
        assert_eq!(
            ask(&d.desk, used, None, SealPurpose::Unlock).await,
            SealVerdict::WrongCode(Duration::ZERO),
            "{used}"
        );
    }
    // The next step's code passes.
    d.clock.advance(Duration::from_secs(30));
    let next = ro_db::totp::code_at(
        &TotpSecret::from_bytes(*b"12345678901234567890"),
        NOW_MS / 1000 + STEP_SECONDS,
    );
    let next = format!("{next:06}");
    assert_eq!(
        ask(&d.desk, &next, None, SealPurpose::Unlock).await,
        SealVerdict::CodeCorrect
    );
}

#[tokio::test]
async fn a_lock_with_2fa_refuses_the_seal_password_and_a_wrong_code() {
    let d = desk();
    let stored = PasswordHasher::for_tests(1).hash("1234").await.unwrap();
    for typed in ["1234", "12340", "050470", "0504710"] {
        assert_eq!(
            ask(&d.desk, typed, Some(&stored), SealPurpose::Lock).await,
            SealVerdict::WrongCode(Duration::ZERO),
            "{typed}"
        );
    }
    // The fifth wrong attempt is the last free one; the sixth makes the account wait (K198 (1)).
    assert_eq!(
        ask(&d.desk, "999999", Some(&stored), SealPurpose::Unlock).await,
        SealVerdict::WrongCode(Duration::ZERO)
    );
    assert_eq!(
        ask(&d.desk, "999999", Some(&stored), SealPurpose::Unlock).await,
        SealVerdict::WrongCode(Duration::from_secs(60))
    );
    assert_eq!(
        ask(&d.desk, CODE, Some(&stored), SealPurpose::Unlock).await,
        SealVerdict::Wait(Duration::from_secs(60)),
        "not judged meanwhile"
    );
}

#[tokio::test]
async fn without_2fa_the_seal_password_is_judged_as_before() {
    let d = desk();
    d.lookup.disable(ACCOUNT);
    let SealVerdict::New(stored) = ask(&d.desk, "4711", None, SealPurpose::Lock).await else {
        panic!("the first lock makes the seal password");
    };
    assert_eq!(
        ask(&d.desk, "47110", Some(&stored), SealPurpose::Unlock).await,
        SealVerdict::Correct
    );
    assert_eq!(
        ask(&d.desk, CODE, Some(&stored), SealPurpose::Unlock).await,
        SealVerdict::Wrong(Duration::ZERO),
        "a code is no seal password"
    );
}

#[tokio::test]
async fn an_unlock_without_any_password_is_refused_by_the_desk() {
    let d = desk();
    d.lookup.disable(ACCOUNT);
    for _ in 0..8 {
        assert_eq!(
            ask(&d.desk, "4711", None, SealPurpose::Unlock).await,
            SealVerdict::NoPassword,
            "counts no attempt"
        );
    }
    // With 2FA on, the same unlock is judged by the code.
    d.lookup.enable(ACCOUNT, sealed());
    assert_eq!(
        ask(&d.desk, CODE, None, SealPurpose::Unlock).await,
        SealVerdict::CodeCorrect
    );
}

#[tokio::test]
async fn a_failed_read_or_a_missing_key_is_unavailable_never_the_seal_password() {
    let d = desk();
    let stored = PasswordHasher::for_tests(1).hash("1234").await.unwrap();
    d.lookup.set_failing(true);
    assert_eq!(
        ask(&d.desk, "1234", Some(&stored), SealPurpose::Unlock).await,
        SealVerdict::Unavailable
    );
    d.lookup.set_failing(false);
    let clock = Arc::new(ManualClock::new(NOW_MS));
    let keyless = TotpSource {
        lookup: Arc::clone(&d.lookup) as Arc<dyn TotpLookup>,
        key: None,
    };
    let (keyless, _changes) =
        spawn_seal_desk_with_totp(PasswordHasher::for_tests(1), clock as _, keyless);
    for typed in [CODE, "1234"] {
        assert_eq!(
            ask(&keyless, typed, Some(&stored), SealPurpose::Lock).await,
            SealVerdict::Unavailable,
            "{typed}"
        );
    }
}

/// The panel: its change of the seal password asks the seal password even with 2FA on, and switching 2FA off
/// asks the code, never the seal password.
#[tokio::test]
async fn the_panel_checks_never_mix_the_code_and_the_seal_password() {
    let d = desk();
    let stored = PasswordHasher::for_tests(1).hash("1234").await.unwrap();
    assert_eq!(
        ask(&d.desk, "1234", Some(&stored), SealPurpose::SealPassword).await,
        SealVerdict::Correct
    );
    assert_eq!(
        ask(&d.desk, CODE, Some(&stored), SealPurpose::SealPassword).await,
        SealVerdict::Wrong(Duration::ZERO)
    );
    assert_eq!(
        ask(&d.desk, "1234", Some(&stored), SealPurpose::TwoFactorCode).await,
        SealVerdict::WrongCode(Duration::ZERO)
    );
    assert_eq!(
        ask(&d.desk, CODE, Some(&stored), SealPurpose::TwoFactorCode).await,
        SealVerdict::CodeCorrect
    );
    d.lookup.disable(ACCOUNT);
    assert_eq!(
        ask(&d.desk, CODE, Some(&stored), SealPurpose::TwoFactorCode).await,
        SealVerdict::NoPassword,
        "no 2FA to switch off"
    );
}

#[test]
fn a_code_step_is_taken_once_and_old_steps_are_forgotten() {
    let mut used = UsedCodes::default();
    assert!(used.take(ACCOUNT, 10));
    assert!(!used.take(ACCOUNT, 10));
    assert!(!used.take(ACCOUNT, 9));
    assert!(used.take(AccountId(4), 10), "each account for itself");
    assert!(used.take(ACCOUNT, 11));
    assert!(used.take(AccountId(5), 20));
    assert_eq!(used.0.len(), 1, "steps that cannot come back are forgotten");
}
