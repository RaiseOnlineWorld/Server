//! The 2FA section of the security page (K412 (2)): a setup, with the account password, stores a new secret as
//! pending and shows it to the panel session that started it alone, which may start again with a new key
//! (r2-gm-auth-2); the first right code of that session, with the account password again (K423 (2)), switches it
//! on and ends the account's game sessions;
//! switching it off asks the account password and the current code. Without the server's key nothing is offered.

use ro_db::TwoFactor;
use ro_db::totp::{self, TotpKey};

use super::*;

const SETUP: &str = "/panel/2fa/setup";
const VERIFY: &str = "/panel/2fa/verify";
const OFF: &str = "/panel/2fa/off";

impl Fixture {
    /// The pending secret's current code, read with the test key from what the fake stored.
    fn pending_code(&self) -> String {
        let TwoFactor::Pending(sealed) = self.gateway.two_factor.lock().unwrap().clone() else {
            panic!("a pending setup");
        };
        let secret = totp::open(&test_totp_key(), &sealed).expect("sealed with the test key");
        format!("{:06}", totp::code_at(&secret, START_MILLIS / 1000))
    }

    fn two_factor_now(&self) -> TwoFactor {
        self.gateway.two_factor.lock().unwrap().clone()
    }
}

#[tokio::test]
async fn a_setup_shows_its_secret_and_the_right_code_switches_it_on() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let page = f.get(&ali, "/panel/security").await;
    assert!(
        page.body.contains(r#"action="/panel/2fa/setup""#),
        "{}",
        page.body
    );

    let shown = f.submit(&ali, SETUP, &[("present", PASSWORD)]).await;
    let TwoFactor::Pending(sealed) = f.two_factor_now() else {
        panic!("pending: {:?}", f.two_factor_now());
    };
    let secret = totp::open(&test_totp_key(), &sealed).unwrap();
    let manual = secret.base32();
    assert_eq!(manual.len(), 32, "160 bits");
    assert!(
        shown.body.contains(&manual),
        "the key by hand: {}",
        shown.body
    );
    assert!(
        shown
            .body
            .contains("otpauth://totp/account.example.org:Ali?secret="),
        "the URI: {}",
        shown.body
    );
    assert!(shown.body.contains(r#"action="/panel/2fa/verify""#));
    // The page shows the same pending key again when it is opened again.
    assert!(f.get(&ali, "/panel/security").await.body.contains(&manual));

    let code = f.pending_code();
    let on = f
        .submit(&ali, VERIFY, &[("present", PASSWORD), ("code", &code)])
        .await;
    assert!(on.body.contains("2FA is on"), "{}", on.body);
    assert_eq!(f.two_factor_now(), TwoFactor::Enabled(sealed.clone()));
    let account = f.ali.id;
    assert_eq!(
        f.gateway.changes(),
        [
            Asked::StartTwoFactor(account),
            Asked::EnableTwoFactor(account, sealed),
            Asked::EndGameSessions(account),
        ]
    );
    assert!(
        on.body.contains(r#"action="/panel/2fa/off""#),
        "{}",
        on.body
    );
    assert!(
        !on.body.contains(&manual),
        "the key is shown only while pending"
    );
}

#[tokio::test]
async fn a_wrong_code_does_not_switch_it_on_and_too_many_wait() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    f.submit(&ali, SETUP, &[("present", PASSWORD)]).await;
    let right = f.pending_code();
    let wrong = if right == "000000" {
        "000001"
    } else {
        "000000"
    };
    for _ in 0..5 {
        let page = f
            .submit(&ali, VERIFY, &[("present", PASSWORD), ("code", wrong)])
            .await;
        assert!(page.body.contains("The code is wrong"), "{}", page.body);
    }
    // A code of another form is refused before it counts.
    let bad = f
        .submit(&ali, VERIFY, &[("present", PASSWORD), ("code", "12345")])
        .await;
    assert!(bad.body.contains("6 digits"), "{}", bad.body);
    let waits = f
        .submit(&ali, VERIFY, &[("present", PASSWORD), ("code", &right)])
        .await;
    assert!(
        waits.body.contains("Too many wrong codes"),
        "{}",
        waits.body
    );
    assert!(
        matches!(f.two_factor_now(), TwoFactor::Pending(_)),
        "still off"
    );
    assert!(
        !f.gateway
            .changes()
            .iter()
            .any(|asked| matches!(asked, Asked::EnableTwoFactor(..))),
        "never enabled"
    );
    // An hour later, the session kept alive meanwhile (it ends after 30 idle minutes).
    for _ in 0..3 {
        f.clock.advance(Duration::from_secs(20 * 60));
        assert_eq!(f.get(&ali, "/panel/security").await.status, StatusCode::OK);
    }
    let later = f.pending_code_at_clock();
    let on = f
        .submit(&ali, VERIFY, &[("present", PASSWORD), ("code", &later)])
        .await;
    assert!(on.body.contains("2FA is on"), "after the hour: {}", on.body);
}

#[tokio::test]
async fn a_setup_asks_the_account_password() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let page = f
        .submit(&ali, SETUP, &[("present", "wrong-password")])
        .await;
    assert!(
        page.body.contains("present account password is wrong"),
        "{}",
        page.body
    );
    assert_eq!(f.two_factor_now(), TwoFactor::Off);
    assert_eq!(f.gateway.changes(), []);
}

/// K423 (2): switching on asks the account password again, with the code; a wrong password enables nothing and
/// is told before the code is judged.
#[tokio::test]
async fn switching_on_asks_the_account_password_again() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let shown = f.submit(&ali, SETUP, &[("present", PASSWORD)]).await;
    let verify_form = shown
        .body
        .split(r#"action="/panel/2fa/verify""#)
        .nth(1)
        .and_then(|rest| rest.split("</form>").next())
        .unwrap_or_else(|| panic!("vacuum guard: the code form: {}", shown.body));
    assert!(
        verify_form.contains(r#"name="present""#),
        "the code form has the password field: {verify_form}"
    );
    let TwoFactor::Pending(sealed) = f.two_factor_now() else {
        panic!("pending: {:?}", f.two_factor_now());
    };
    let code = f.pending_code();
    let wrong = f
        .submit(
            &ali,
            VERIFY,
            &[("present", "wrong-password"), ("code", &code)],
        )
        .await;
    assert!(
        wrong.body.contains("present account password is wrong"),
        "{}",
        wrong.body
    );
    // A form without the password field is refused as a foreign one.
    let csrf = f.csrf(&ali).await;
    let missing = f
        .post(&ali, VERIFY, &[("csrf", &csrf), ("code", &code)])
        .await;
    assert_eq!(missing.status, StatusCode::FORBIDDEN, "{}", missing.body);
    assert_eq!(f.two_factor_now(), TwoFactor::Pending(sealed.clone()));
    assert_eq!(f.gateway.changes(), [Asked::StartTwoFactor(f.ali.id)]);

    let on = f
        .submit(&ali, VERIFY, &[("present", PASSWORD), ("code", &code)])
        .await;
    assert!(on.body.contains("2FA is on"), "{}", on.body);
    assert_eq!(f.two_factor_now(), TwoFactor::Enabled(sealed));
}

#[tokio::test]
async fn switching_off_asks_the_account_password_and_the_code() {
    let f = fixture().await;
    *f.gateway.two_factor.lock().unwrap() = TwoFactor::Enabled(vec![1; 69]);
    let ali = f.logged_in().await;
    let page = f.get(&ali, "/panel/security").await;
    assert!(
        page.body.contains(r#"action="/panel/2fa/off""#),
        "{}",
        page.body
    );
    assert!(!page.body.contains(r#"action="/panel/2fa/setup""#));

    let wrong_password = f
        .submit(
            &ali,
            OFF,
            &[("present", "wrong-password"), ("code", "123456")],
        )
        .await;
    assert!(
        wrong_password
            .body
            .contains("present account password is wrong")
    );
    let no_code = f
        .submit(&ali, OFF, &[("present", PASSWORD), ("code", "12a456")])
        .await;
    assert!(no_code.body.contains("6 digits"), "{}", no_code.body);
    assert_eq!(f.gateway.changes(), [], "nothing asked of the server");

    // The server side judges the code (the game's desk, one count with the game's attempts).
    *f.gateway.answer.lock().unwrap() =
        Err(PanelFailure::WrongTwoFactorCode(Duration::from_secs(120)));
    let wrong = f
        .submit(&ali, OFF, &[("present", PASSWORD), ("code", "123456")])
        .await;
    assert!(wrong.body.contains("2FA code is wrong"), "{}", wrong.body);
    assert!(wrong.body.contains("2 min"), "{}", wrong.body);
    assert!(f.two_factor_now().is_enabled());

    *f.gateway.answer.lock().unwrap() = Ok(());
    let off = f
        .submit(&ali, OFF, &[("present", PASSWORD), ("code", "654321")])
        .await;
    assert!(off.body.contains("2FA is off"), "{}", off.body);
    assert_eq!(f.two_factor_now(), TwoFactor::Off);
    let account = f.ali.id;
    assert_eq!(
        f.gateway.changes(),
        [
            Asked::DisableTwoFactor(account, "123456".to_owned()),
            Asked::DisableTwoFactor(account, "654321".to_owned()),
        ]
    );
}

#[tokio::test]
async fn without_the_servers_key_2fa_is_not_offered() {
    let f = fixture_with_totp(None).await;
    let ali = f.logged_in().await;
    let page = f.get(&ali, "/panel/security").await;
    assert!(
        page.body.contains("not available on this server"),
        "{}",
        page.body
    );
    assert!(!page.body.contains(r#"action="/panel/2fa/setup""#));
    let refused = f.submit(&ali, SETUP, &[("present", PASSWORD)]).await;
    assert!(
        refused.body.contains("not available on this server"),
        "{}",
        refused.body
    );
    assert_eq!(f.two_factor_now(), TwoFactor::Off);
    assert_eq!(f.gateway.changes(), []);
}

#[tokio::test]
async fn the_2fa_forms_refuse_a_missing_or_foreign_token() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    for (path, fields) in [
        (SETUP, vec![("present", PASSWORD)]),
        (VERIFY, vec![("present", PASSWORD), ("code", "123456")]),
        (OFF, vec![("present", PASSWORD), ("code", "123456")]),
    ] {
        let missing = f.post(&ali, path, &fields).await;
        assert_eq!(missing.status, StatusCode::FORBIDDEN, "{path}");
        let mut foreign = vec![("csrf", "00")];
        foreign.extend_from_slice(&fields);
        let answer = f.post(&ali, path, &foreign).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{path}");
    }
    assert_eq!(f.gateway.changes(), []);
    assert_eq!(f.two_factor_now(), TwoFactor::Off);
}

/// r2-gm-auth-2: a pending key is the secret of the panel session that started the setup. Another session of the
/// account (somebody else who knows the password, or the owner after a password change ended the other's session)
/// neither sees it nor switches it on; it is offered a new setup instead, which replaces the pending key.
#[tokio::test]
async fn a_pending_key_belongs_to_the_session_that_started_it() {
    let f = fixture().await;
    let starter = f.logged_in().await;
    let other = f.logged_in().await;
    f.submit(&starter, SETUP, &[("present", PASSWORD)]).await;
    let TwoFactor::Pending(sealed) = f.two_factor_now() else {
        panic!("pending: {:?}", f.two_factor_now());
    };
    let manual = totp::open(&test_totp_key(), &sealed).unwrap().base32();
    assert!(
        f.get(&starter, "/panel/security")
            .await
            .body
            .contains(&manual),
        "vacuum guard: the starting session sees its key"
    );

    let page = f.get(&other, "/panel/security").await;
    assert!(!page.body.contains(&manual), "{}", page.body);
    assert!(!page.body.contains("otpauth://"), "{}", page.body);
    assert!(
        page.body.contains(r#"action="/panel/2fa/setup""#),
        "a new setup is offered: {}",
        page.body
    );
    assert!(!page.body.contains(r#"action="/panel/2fa/verify""#));

    let code = f.pending_code();
    let refused = f
        .submit(&other, VERIFY, &[("present", PASSWORD), ("code", &code)])
        .await;
    assert!(
        refused.body.contains("The 2FA stands differently by now"),
        "{}",
        refused.body
    );
    assert_eq!(f.two_factor_now(), TwoFactor::Pending(sealed.clone()));
    assert!(
        !f.gateway
            .changes()
            .iter()
            .any(|asked| matches!(asked, Asked::EnableTwoFactor(..))),
        "never enabled from another session"
    );

    // The other session's own setup replaces the key; the first session no longer sees or switches on either.
    f.submit(&other, SETUP, &[("present", PASSWORD)]).await;
    let TwoFactor::Pending(replaced) = f.two_factor_now() else {
        panic!("pending: {:?}", f.two_factor_now());
    };
    assert_ne!(replaced, sealed, "a fresh key");
    let starter_page = f.get(&starter, "/panel/security").await;
    assert!(!starter_page.body.contains(&manual));
    assert!(
        !starter_page
            .body
            .contains(&totp::open(&test_totp_key(), &replaced).unwrap().base32())
    );
    let code = f.pending_code();
    let on = f
        .submit(&other, VERIFY, &[("present", PASSWORD), ("code", &code)])
        .await;
    assert!(on.body.contains("2FA is on"), "{}", on.body);
    assert_eq!(f.two_factor_now(), TwoFactor::Enabled(replaced));
}

/// r2-gm-auth-2: while a setup waits for its code, its session may start again: a new key replaces the pending one.
#[tokio::test]
async fn a_pending_setup_may_start_again_with_a_new_key() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let shown = f.submit(&ali, SETUP, &[("present", PASSWORD)]).await;
    let TwoFactor::Pending(first) = f.two_factor_now() else {
        panic!("pending: {:?}", f.two_factor_now());
    };
    assert!(
        shown.body.contains(r#"action="/panel/2fa/verify""#),
        "vacuum guard: the pending page: {}",
        shown.body
    );
    assert!(
        shown.body.contains(r#"action="/panel/2fa/setup""#),
        "the pending page offers a new start: {}",
        shown.body
    );
    let again = f.submit(&ali, SETUP, &[("present", PASSWORD)]).await;
    let TwoFactor::Pending(second) = f.two_factor_now() else {
        panic!("pending: {:?}", f.two_factor_now());
    };
    assert_ne!(first, second, "a fresh key");
    let old = totp::open(&test_totp_key(), &first).unwrap().base32();
    let new = totp::open(&test_totp_key(), &second).unwrap().base32();
    assert!(!again.body.contains(&old) && again.body.contains(&new));
}

impl Fixture {
    /// The pending secret's code at the fixture clock's present time.
    fn pending_code_at_clock(&self) -> String {
        let TwoFactor::Pending(sealed) = self.two_factor_now() else {
            panic!("a pending setup");
        };
        let secret = totp::open(&test_totp_key(), &sealed).unwrap();
        format!(
            "{:06}",
            totp::code_at(&secret, self.clock.unix_millis() / 1000)
        )
    }
}

/// The key the fixture's panel seals with.
fn test_totp_key() -> TotpKey {
    TotpKey::new(TEST_TOTP_KEY).unwrap()
}
