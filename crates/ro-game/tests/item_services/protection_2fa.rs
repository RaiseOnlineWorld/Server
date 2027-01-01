//! `Server_ProtectItem` with the account's 2FA code (K412 (2), K411 (5); official: F 17945, 2025-04-01): once
//! 2FA is on, the lock and the unlock take the current 6-digit code instead of the seal password; no seal
//! password is ever made by them, and the chat lines speak of the code.

use std::sync::Arc;
use std::time::Duration;

use ro_db::totp::{NONCE_BYTES, TotpKey, TotpSecret, seal};
use ro_db::{ItemTxnRecord, PasswordHash, PasswordHasher};
use ro_game::item::service::{
    MemTotpLookup, SealPurpose, SealVerdict, TotpLookup, TotpSource, spawn_seal_desk_with_totp,
};
use ro_protocol::FString;
use ro_protocol::enums::ItemFlag;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::{ItemId, ManualClock};

use crate::{RED, Services, flag_change, flagged, held, inv, served_by, services};

const PROTECTED: ItemFlag = ItemFlag::ItemFlagSealedNone;
/// RFC 6238 appendix B: at T = 1111111111 the secret "12345678901234567890" gives ...050471.
const DESK_NOW_MS: i64 = 1_111_111_111_000;
const CODE: &str = "050471";

/// A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
fn hash() -> PasswordHash {
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2VhbHNlYWxzZWFs$Zmlyc3RmaXJzdGZpcnN0")
        .unwrap()
}

fn request(slot: i32, item: ItemId, password: &str) -> pc::ServerProtectItemParams {
    pc::ServerProtectItemParams {
        itemslot: Some(slot),
        required_item_id: Some(item.0),
        protection_password: Some(FString::new(password)),
    }
}

fn with_premium(mut s: Services) -> Services {
    // A premium kind of the test rows (Farm); any active premium will do.
    let own = crate::helper::premium(&s, 3);
    s.player_mut().premiums = own;
    s
}

/// The real desk with 2FA; the player's account has it on with the RFC secret.
async fn with_2fa_desk() -> Services {
    let key = TotpKey::new(&"k".repeat(32)).unwrap();
    let secret = TotpSecret::from_bytes(*b"12345678901234567890");
    let lookup = Arc::new(MemTotpLookup::default());
    let totp = TotpSource {
        lookup: Arc::clone(&lookup) as Arc<dyn TotpLookup>,
        key: Some(key.clone()),
    };
    let (desk, _changes) = spawn_seal_desk_with_totp(
        PasswordHasher::for_tests(2),
        Arc::new(ManualClock::new(DESK_NOW_MS)),
        totp,
    );
    let s = with_premium(served_by(Some(desk)).await);
    lookup.enable(s.player().account, seal(&key, &secret, [3; NONCE_BYTES]));
    s
}

/// Sends `password` for slot 0 and waits for the real desk; the record of a commit, if one was asked.
async fn protect_with_real_desk(s: &mut Services, password: &str) -> Option<ItemTxnRecord> {
    s.rest_protection();
    let mark = s.mark();
    s.controller_rpc(&request(0, RED, password));
    for _ in 0..400 {
        tokio::time::sleep(Duration::from_millis(5)).await;
        s.h.tick();
        if !s
            .controller_calls::<pc::ClientProtectionItemResultParams>(mark)
            .is_empty()
        {
            return None;
        }
        if s.player().is_busy() {
            return Some(s.answer(Ok(())));
        }
    }
    panic!("the desk never answered");
}

/// With the desk's word that the code is the current one: locked and unlocked, no seal password, and lines
/// that speak of the code without the extra-digit hint of K194.
#[tokio::test]
async fn a_lock_with_2fa_takes_the_current_code() {
    let mut s = with_premium(services().await);
    s.set_items(&[(inv(0), held(1, RED, 1))]);
    for (from, to) in [(0, 100), (100, 0)] {
        s.rest_protection();
        s.lines().await;
        s.controller_rpc(&request(0, RED, CODE));
        let check = s.check();
        assert_eq!(check.stored, None, "no seal password");
        assert_eq!(check.password.typed(), Some(CODE));
        check.reply.send(SealVerdict::CodeCorrect).unwrap();
        s.h.tick();
        let record = s.answer(Ok(()));
        assert_eq!(flag_change(&record), (1, from, to));
        assert_eq!(
            record.seal_password, None,
            "a 2FA lock makes no seal password"
        );
        let lines = s.lines().await;
        let [(text, true)] = &lines[..] else {
            panic!("one line of a success: {lines:?}");
        };
        assert!(
            text.contains("2FA code") || text.contains("new code"),
            "{text}"
        );
        assert!(!text.contains("extra digit"), "{text}");
    }
    assert_eq!(s.player().seal_password, None);
}

/// With the real desk: the seal password is no code, a wrong code is refused, the current one passes once.
#[tokio::test]
async fn a_lock_with_2fa_refuses_the_seal_password_and_a_stale_code() {
    let mut s = with_2fa_desk().await;
    s.player_mut().seal_password = Some(hash());
    s.set_items(&[(inv(0), held(1, RED, 1))]);
    for typed in ["1234", "050472"] {
        s.lines().await;
        assert!(
            protect_with_real_desk(&mut s, typed).await.is_none(),
            "{typed}"
        );
        let lines = s.lines().await;
        assert!(
            matches!(&lines[..], [(text, false)] if text.contains("2FA code")),
            "{typed}: {lines:?}"
        );
    }
    let record = protect_with_real_desk(&mut s, CODE)
        .await
        .expect("the current code");
    assert_eq!(flag_change(&record), (1, 0, 100));
    assert_eq!(s.item(inv(0)), Some(flagged(held(1, RED, 1), PROTECTED)));
    // The same code again (RFC 6238 section 5.2): refused, the item stays locked.
    s.lines().await;
    assert!(
        protect_with_real_desk(&mut s, CODE).await.is_none(),
        "taken once"
    );
    assert_eq!(s.item(inv(0)), Some(flagged(held(1, RED, 1), PROTECTED)));
    let lines = s.lines().await;
    assert!(
        matches!(&lines[..], [(text, false)] if text.contains("already used")),
        "{lines:?}"
    );
}

/// An account that never had a seal password locks with 2FA, and still has none afterwards.
#[tokio::test]
async fn a_first_lock_with_2fa_creates_no_seal_password() {
    let mut s = with_2fa_desk().await;
    assert_eq!(s.player().seal_password, None, "vacuum guard");
    s.set_items(&[(inv(0), held(1, RED, 1))]);
    let record = protect_with_real_desk(&mut s, CODE)
        .await
        .expect("the current code");
    assert_eq!(record.seal_password, None);
    assert_eq!(s.player().seal_password, None);
    assert_eq!(s.item(inv(0)), Some(flagged(held(1, RED, 1), PROTECTED)));
}

/// The fake desk's word on a wrong code: refused with the code's text and its wait.
#[tokio::test]
async fn a_wrong_code_says_how_long_to_wait() {
    let mut s = with_premium(services().await);
    s.set_items(&[(inv(0), held(1, RED, 1))]);
    s.lines().await;
    s.controller_rpc(&request(0, RED, "999999"));
    assert_eq!(s.check_purpose(), SealPurpose::Lock);
    s.rest_protection();
    s.lines().await;
    s.controller_rpc(&request(0, RED, "999999"));
    s.judge(SealVerdict::WrongCode(Duration::from_secs(120)));
    s.no_job();
    let lines = s.lines().await;
    assert!(
        matches!(&lines[..], [(text, false)] if text.contains("2FA code") && text.contains("2 min")),
        "{lines:?}"
    );
}

impl Services {
    /// The purpose of the asked check, which is answered "not available".
    fn check_purpose(&mut self) -> SealPurpose {
        let check = self.check();
        let purpose = check.purpose;
        check.reply.send(SealVerdict::Unavailable).unwrap();
        self.h.tick();
        purpose
    }
}
