//! The "add e-mail" form of the security page (K309 (4)): an account made in the game gives an address, a
//! mail with a single-use link goes to it, and only the confirmed address is stored; an address of another
//! account is never stored (K309 (2)) and is not told either: it gets a note instead of the link (K404 (7)).

use super::*;
use ro_login::panel::email::{CONFIRM_LIFETIME, CONFIRM_MAILS_PER_ACCOUNT};

const NEW_MAIL: &str = "Ali@Example.org";
const LINK: &str = "https://account.example.org/panel/email/confirm?token=";

impl Fixture {
    /// Asks for the address `email` with the account password `present`; the page it leads to.
    async fn add_email(&self, browser: &Browser, email: &str, present: &str) -> Answer {
        self.submit(
            browser,
            "/panel/email/add",
            &[("email", email), ("present", present)],
        )
        .await
    }

    /// The token of the newest confirmation mail.
    async fn confirm_token(&self) -> String {
        let mails = self.mails().await;
        let mail = mails.last().expect("a mail");
        let (_, rest) = mail.text.split_once(LINK).expect("the link");
        let token: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
        assert_eq!(token.len(), 64, "256 bits");
        token
    }

    async fn confirm(&self, browser: &Browser, token: &str) -> Answer {
        self.post(browser, "/panel/email/confirm", &[("token", token)])
            .await
    }
}

/// The address is stored only after the mailed link was used, once, from any browser.
#[tokio::test]
async fn an_address_is_added_by_its_mailed_link() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let security = f.get(&ali, "/panel/security").await;
    assert!(
        security.body.contains(r#"action="/panel/email/add""#),
        "{}",
        security.body
    );
    let asked = f.add_email(&ali, " Ali@Example.org ", PASSWORD).await;
    assert!(
        asked
            .body
            .contains("A mail with a link went to the address"),
        "{}",
        asked.body
    );
    let mails = f.mails().await;
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, NEW_MAIL, "as typed, without the blanks");
    assert_eq!(mails[0].subject, "Confirm your e-mail address");
    assert!(
        !mails[0].text.contains("Ali "),
        "the mail names no account: it may reach a stranger"
    );
    assert_eq!(f.gateway.changes(), [], "nothing stored before the link");

    let token = f.confirm_token().await;
    let elsewhere = Browser::new();
    let page = f
        .get(&elsewhere, &format!("/panel/email/confirm?token={token}"))
        .await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert!(page.body.contains(r#"action="/panel/email/confirm""#));
    assert!(page.body.contains(&format!(r#"value="{token}""#)));
    assert_eq!(f.gateway.changes(), [], "opening the link stores nothing");

    let done = f.confirm(&elsewhere, &token).await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    assert!(
        done.body.contains("Your e-mail address was confirmed"),
        "{}",
        done.body
    );
    assert_eq!(
        f.gateway.changes(),
        [Asked::AddEmail(f.ali.id, NEW_MAIL.to_owned())]
    );
    let again = f.confirm(&elsewhere, &token).await;
    assert_eq!(again.status, StatusCode::NOT_FOUND, "used once");
    assert_eq!(f.gateway.changes().len(), 1);
}

/// A bad address, a wrong account password and an account that has one already get no mail. An address of
/// another account gets the same answer as a free one and a note without a link instead of the confirmation
/// (K404 (7), P9-617): the page does not tell that the address is taken.
#[tokio::test]
async fn the_form_sends_nothing_for_what_it_refuses() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let refused = f.add_email(&ali, "ali@localhost", PASSWORD).await;
    assert!(
        refused.body.contains("This is not an e-mail address"),
        "{}",
        refused.body
    );
    let wrong = f.add_email(&ali, NEW_MAIL, "wrong-password").await;
    assert!(
        wrong
            .body
            .contains("Your present account password is wrong"),
        "{}",
        wrong.body
    );
    f.gateway
        .emails_in_use
        .lock()
        .unwrap()
        .push("ali@example.org".to_owned());
    let taken = f.add_email(&ali, NEW_MAIL, PASSWORD).await;
    assert!(
        taken.body.contains("A mail with a link went"),
        "the same answer as a free address: {}",
        taken.body
    );
    assert!(!taken.body.contains("belongs to another account"));
    let mails = f.mails().await;
    assert_eq!(mails.len(), 1, "a note to the taken address");
    assert_eq!(mails[0].to, NEW_MAIL);
    assert!(mails[0].text.contains("already belongs to a game account"));
    assert!(!mails[0].text.contains("http"), "no link to confirm");
    assert!(f.gateway.changes().is_empty(), "nothing stored");

    f.gateway.emails_in_use.lock().unwrap().clear();
    let sent = f.add_email(&ali, NEW_MAIL, PASSWORD).await;
    assert!(
        sent.body.contains("A mail with a link went"),
        "{}",
        sent.body
    );
    assert_eq!(f.mails().await.len(), 2, "vacuum guard: a free address");
    assert!(
        f.mails().await[1].text.contains(LINK),
        "the confirmation link"
    );

    assert!(
        f.accounts
            .set_email(f.ali.id, Some("own@example.org".to_owned()))
    );
    let has_one = f.add_email(&ali, "third@example.org", PASSWORD).await;
    assert!(
        has_one
            .body
            .contains("This account has an e-mail address already"),
        "{}",
        has_one.body
    );
    assert_eq!(
        f.mails().await.len(),
        2,
        "no mail for an account that has an address"
    );
    assert_eq!(f.gateway.changes(), []);
}

/// What the confirmation finds when the address was taken or set meanwhile, or the account closed.
#[tokio::test]
async fn the_confirmation_tells_what_the_database_found() {
    for (answer, status, told) in [
        (
            Ok(EmailAdding::Taken),
            StatusCode::CONFLICT,
            "belongs to another account by now",
        ),
        (
            Ok(EmailAdding::HasOne),
            StatusCode::CONFLICT,
            "This account has an e-mail address already",
        ),
        (
            Err(PanelFailure::AccountGone),
            StatusCode::NOT_FOUND,
            "This link is not valid",
        ),
        (
            Err(PanelFailure::Unavailable),
            StatusCode::SERVICE_UNAVAILABLE,
            "not available right now",
        ),
    ] {
        let f = fixture().await;
        let ali = f.logged_in().await;
        *f.gateway.adding.lock().unwrap() = answer;
        f.add_email(&ali, NEW_MAIL, PASSWORD).await;
        let token = f.confirm_token().await;
        let page = f.confirm(&Browser::new(), &token).await;
        assert_eq!(page.status, status, "{answer:?}: {}", page.body);
        assert!(page.body.contains(told), "{answer:?}: {}", page.body);
        assert_eq!(
            f.gateway.changes(),
            [Asked::AddEmail(f.ali.id, NEW_MAIL.to_owned())],
            "vacuum guard: it was asked"
        );
    }
}

/// A link works for 24 hours; a newer one and a changed account password end it.
#[tokio::test]
async fn a_link_ends_by_time_by_a_newer_one_and_by_a_new_password() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    f.add_email(&ali, NEW_MAIL, PASSWORD).await;
    let first = f.confirm_token().await;
    f.add_email(&ali, "other@example.org", PASSWORD).await;
    let second = f.confirm_token().await;
    assert_eq!(
        f.confirm(&Browser::new(), &first).await.status,
        StatusCode::NOT_FOUND,
        "replaced by the newer one"
    );
    let open = format!("/panel/email/confirm?token={second}");
    f.clock
        .advance(CONFIRM_LIFETIME - std::time::Duration::from_secs(1));
    assert_eq!(f.get(&Browser::new(), &open).await.status, StatusCode::OK);
    f.clock.advance(std::time::Duration::from_secs(1));
    let late = f.get(&Browser::new(), &open).await;
    assert_eq!(late.status, StatusCode::NOT_FOUND, "too old");

    let f = fixture().await;
    let ali = f.logged_in().await;
    f.add_email(&ali, NEW_MAIL, PASSWORD).await;
    let token = f.confirm_token().await;
    let csrf = f.csrf(&ali).await;
    let changed = f
        .post(
            &ali,
            "/panel/password",
            &[
                ("csrf", csrf.as_str()),
                ("present", PASSWORD),
                ("new", "fresh-password"),
                ("again", "fresh-password"),
            ],
        )
        .await;
    assert_eq!(
        changed.location(),
        "/panel/security",
        "vacuum guard: the password changed: {}",
        changed.body
    );
    let page = f.confirm(&Browser::new(), &token).await;
    assert_eq!(page.status, StatusCode::NOT_FOUND, "{}", page.body);
    assert!(
        !f.gateway
            .changes()
            .iter()
            .any(|asked| matches!(asked, Asked::AddEmail(..)))
    );
}

/// An account gets only so many confirmation mails within the hour.
#[tokio::test]
async fn an_account_gets_a_few_confirmation_mails_an_hour() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    for _ in 0..CONFIRM_MAILS_PER_ACCOUNT {
        f.add_email(&ali, NEW_MAIL, PASSWORD).await;
    }
    let sent = f.mails().await.len();
    assert!(sent > 1, "vacuum guard: {sent} mails went before the hold");
    let held = f.add_email(&ali, NEW_MAIL, PASSWORD).await;
    assert!(
        held.body.contains("Too many confirmation mails"),
        "{}",
        held.body
    );
    assert_eq!(
        f.mails().await.len(),
        usize::try_from(CONFIRM_MAILS_PER_ACCOUNT).unwrap()
    );
}

/// The form, the mail and the answers in Turkish.
#[tokio::test]
async fn the_form_and_the_mail_speak_turkish() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let turkish = Browser {
        cookie: format!("{}; panel_lang=tr", ali.cookie),
        ..ali
    };
    let security = f.get(&turkish, "/panel/security").await;
    assert!(
        security.body.contains("E-posta adresi"),
        "{}",
        security.body
    );
    let asked = f.add_email(&turkish, NEW_MAIL, PASSWORD).await;
    assert!(
        asked
            .body
            .contains("adrese bağlantı içeren bir e-posta gönderildi"),
        "{}",
        asked.body
    );
    let mails = f.mails().await;
    assert_eq!(mails[0].subject, "E-posta adresini onayla");
    assert!(mails[0].text.contains("24 saat"), "{}", mails[0].text);
}

/// An account that has an address sees no form.
#[tokio::test]
async fn an_account_with_an_address_sees_no_form() {
    let f = fixture().await;
    f.gateway
        .account
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .has_email = true;
    let ali = f.logged_in().await;
    let security = f.get(&ali, "/panel/security").await;
    assert!(
        !security.body.contains(r#"action="/panel/email/add""#),
        "{}",
        security.body
    );
    assert!(
        security.body.contains("This account has an e-mail address"),
        "{}",
        security.body
    );
}
