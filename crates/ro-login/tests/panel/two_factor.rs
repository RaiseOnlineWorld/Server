//! The 2FA section of the security page (K412 (2)): a setup, with the account password, stores a new secret as
//! pending and shows it; the first right code switches it on and ends the account's game sessions; switching it
//! off asks the account password and the current code. Without the server's key nothing is offered.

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
    let on = f.submit(&ali, VERIFY, &[("code", &code)]).await;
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
        let page = f.submit(&ali, VERIFY, &[("code", wrong)]).await;
        assert!(page.body.contains("The code is wrong"), "{}", page.body);
    }
    // A code of another form is refused before it counts.
    let bad = f.submit(&ali, VERIFY, &[("code", "12345")]).await;
    assert!(bad.body.contains("6 digits"), "{}", bad.body);
    let waits = f.submit(&ali, VERIFY, &[("code", &right)]).await;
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
    let on = f.submit(&ali, VERIFY, &[("code", &later)]).await;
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
        (VERIFY, vec![("code", "123456")]),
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
