//! The reset of a forgotten account password by e-mail (K300 (2), K308 (7)).

use super::*;
use ro_db::AccountAuthority;
use ro_login::panel::recovery::{
    ASKED_PER_SOURCE, LINK_LIFETIME, MAILS_PER_ACCOUNT, WRONG_PER_SOURCE,
};
use ro_util::source_limit::AllowedNetworks;

const ALI_MAIL: &str = "ali@example.org";
const LINK: &str = "https://account.example.org/panel/reset?token=";
const FRESH: &str = "fresh-password";

impl Fixture {
    fn give_ali_an_address(&self) {
        assert!(
            self.accounts
                .set_email(self.ali.id, Some(ALI_MAIL.to_owned()))
        );
    }

    async fn ask(&self, browser: &Browser, name: &str, email: &str) -> Answer {
        self.post(
            browser,
            "/panel/forgot",
            &[("name", name), ("email", email)],
        )
        .await
    }

    /// The token of the newest mail.
    async fn token(&self) -> String {
        let mails = self.mails().await;
        let mail = mails.last().expect("a mail");
        let (_, rest) = mail.text.split_once(LINK).expect("the link");
        let token: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
        assert_eq!(token.len(), 64, "256 bits");
        token
    }

    async fn set_password(&self, browser: &Browser, token: &str, new: &str, again: &str) -> Answer {
        self.post(
            browser,
            "/panel/reset",
            &[("token", token), ("new", new), ("again", again)],
        )
        .await
    }
}

/// K300 (2): no wait for the owner; the new password ends every session, in the panel and in the game.
#[tokio::test]
async fn a_mailed_link_sets_a_new_password_at_once() {
    let f = fixture().await;
    f.give_ali_an_address();
    let ali = f.logged_in().await;
    let asked = f.ask(&Browser::new(), "ALI", "Ali@Example.org").await;
    assert_eq!(asked.status, StatusCode::OK);
    assert!(asked.body.contains("on its way"), "{}", asked.body);
    let mails = f.mails().await;
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, ALI_MAIL);
    assert_eq!(mails[0].subject, "Reset of your account password");
    assert!(mails[0].text.contains("Ali"), "the account's name");
    let token = f.token().await;

    let form = f
        .get(&Browser::new(), &format!("/panel/reset?token={token}"))
        .await;
    assert_eq!(form.status, StatusCode::OK);
    assert!(form.body.contains(&format!(r#"value="{token}""#)));
    let done = f.set_password(&Browser::new(), &token, FRESH, FRESH).await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    assert!(done.body.contains("Your account password was changed"));
    let changes = f.gateway.changes();
    let [
        Asked::StorePassword(account, old, new),
        Asked::EndGameSessions(ended),
    ] = &changes[..]
    else {
        panic!("{changes:?}");
    };
    assert_eq!((*account, *ended), (f.ali.id, f.ali.id));
    assert_eq!(
        *old, f.ali.password_hash,
        "in place of the one it was asked under"
    );
    assert!(
        PasswordHasher::for_tests(1)
            .verify(FRESH, new)
            .await
            .unwrap()
    );
    assert_eq!(
        f.get(&ali, "/panel/overview").await.location(),
        "/panel/login",
        "the panel's session ended"
    );
    let again = f.set_password(&Browser::new(), &token, FRESH, FRESH).await;
    assert_eq!(again.status, StatusCode::NOT_FOUND, "used once");
    assert_eq!(f.gateway.changes().len(), 2);
}

/// K397 (5): a password reset by mail warns the address by a second, plain mail without a link.
#[tokio::test]
async fn a_reset_by_mail_warns_the_address_afterwards() {
    let f = fixture().await;
    f.give_ali_an_address();
    f.ask(&Browser::new(), "Ali", ALI_MAIL).await;
    let token = f.token().await;
    f.set_password(&Browser::new(), &token, FRESH, "other")
        .await;
    assert_eq!(f.mails().await.len(), 1, "a refused form sends nothing");
    let done = f.set_password(&Browser::new(), &token, FRESH, FRESH).await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    let mails = f.mails().await;
    assert_eq!(mails.len(), 2, "vacuum guard: the link, then the warning");
    assert_eq!(mails[1].to, ALI_MAIL);
    assert_eq!(mails[1].subject, "Your account password was changed");
    assert!(mails[1].text.contains("link sent to this address"));
    assert!(!mails[1].text.contains("http"), "no link");
}

/// The same page whether the name and the address fit an account or not; a mail only when they do.
#[tokio::test]
async fn a_reset_request_tells_nothing_about_the_account() {
    let f = fixture().await;
    let browser = Browser::new();
    let mut answers = vec![f.ask(&browser, "Ali", ALI_MAIL).await];
    assert_eq!(f.mails().await.len(), 0, "Ali has no address yet");
    f.give_ali_an_address();
    answers.push(f.ask(&browser, "Nobody", ALI_MAIL).await);
    answers.push(f.ask(&browser, "Ali", "other@example.org").await);
    assert_eq!(f.mails().await.len(), 0);
    answers.push(f.ask(&browser, "Ali", ALI_MAIL).await);
    assert_eq!(f.mails().await.len(), 1, "vacuum guard: this one fits");
    assert!(f.accounts.close(f.ali.id));
    answers.push(f.ask(&browser, "Ali", ALI_MAIL).await);
    assert_eq!(f.mails().await.len(), 1, "a closed account gets none");
    for answer in &answers {
        assert_eq!(
            (answer.status, &answer.body),
            (answers[3].status, &answers[3].body)
        );
    }
}

/// The mail speaks the language of the page it was asked on.
#[tokio::test]
async fn the_mail_speaks_the_pages_language() {
    let f = fixture().await;
    f.give_ali_an_address();
    let turkish = Browser {
        cookie: "panel_lang=tr".to_owned(),
        ..Browser::new()
    };
    let asked = f.ask(&turkish, "Ali", ALI_MAIL).await;
    assert!(asked.body.contains("yola çıktı"), "{}", asked.body);
    let mails = f.mails().await;
    assert_eq!(mails[0].subject, "Hesap şifrenin sıfırlanması");
    assert!(
        mails[0].text.contains("bir saat içinde"),
        "{}",
        mails[0].text
    );
    assert!(mails[0].text.contains(LINK));
}

#[tokio::test]
async fn a_link_works_for_one_hour() {
    let f = fixture().await;
    f.give_ali_an_address();
    f.ask(&Browser::new(), "Ali", ALI_MAIL).await;
    let token = f.token().await;
    f.clock.advance(LINK_LIFETIME - Duration::from_secs(1));
    let path = format!("/panel/reset?token={token}");
    assert_eq!(f.get(&Browser::new(), &path).await.status, StatusCode::OK);
    f.clock.advance(Duration::from_secs(1));
    let late = f.get(&Browser::new(), &path).await;
    assert_eq!(late.status, StatusCode::NOT_FOUND);
    assert!(
        late.body.contains("This link is not valid"),
        "{}",
        late.body
    );
    let posted = f.set_password(&Browser::new(), &token, FRESH, FRESH).await;
    assert_eq!(posted.status, StatusCode::NOT_FOUND);
    assert_eq!(f.gateway.changes(), []);
}

/// A newer link and a password changed on the security page make a mailed link worthless.
#[tokio::test]
async fn a_newer_link_or_a_changed_password_ends_a_link() {
    let f = fixture().await;
    f.give_ali_an_address();
    f.ask(&Browser::new(), "Ali", ALI_MAIL).await;
    let first = f.token().await;
    f.ask(&Browser::new(), "Ali", ALI_MAIL).await;
    let second = f.token().await;
    assert_ne!(first, second);
    let get = async |token: &str| {
        f.get(&Browser::new(), &format!("/panel/reset?token={token}"))
            .await
            .status
    };
    assert_eq!(get(&first).await, StatusCode::NOT_FOUND, "replaced");
    assert_eq!(get(&second).await, StatusCode::OK);
    let ali = f.logged_in().await;
    let fields = [
        ("present", PASSWORD),
        ("new", "another-password"),
        ("again", "another-password"),
    ];
    let csrf = f.csrf(&ali).await;
    let mut all = vec![("csrf", csrf.as_str())];
    all.extend_from_slice(&fields);
    f.post(&ali, "/panel/password", &all).await;
    assert_eq!(
        get(&second).await,
        StatusCode::NOT_FOUND,
        "the password changed"
    );
}

/// The form's two passwords are checked as on the security page; the link stays for the next try.
#[tokio::test]
async fn a_bad_new_password_keeps_the_link() {
    let f = fixture().await;
    f.give_ali_an_address();
    f.ask(&Browser::new(), "Ali", ALI_MAIL).await;
    let token = f.token().await;
    for (new, again, told) in [
        (FRESH, "fresh-passwork", "not the same"),
        ("short", "short", "6 to 64"),
    ] {
        let page = f.set_password(&Browser::new(), &token, new, again).await;
        assert_eq!(page.status, StatusCode::OK, "{told}");
        assert!(page.body.contains(told), "{told}: {}", page.body);
    }
    assert_eq!(f.gateway.changes(), []);
    let done = f.set_password(&Browser::new(), &token, FRESH, FRESH).await;
    assert!(done.body.contains("Your account password was changed"));
}

#[tokio::test]
async fn an_account_gets_a_few_mails_and_an_address_asks_a_few_times() {
    let f = fixture().await;
    f.give_ali_an_address();
    let browser = Browser::new();
    let mut answered = 0_usize;
    for n in 0..ASKED_PER_SOURCE {
        let asked = f.ask(&browser, "Ali", ALI_MAIL).await;
        assert_eq!(asked.status, StatusCode::OK, "{n}");
        answered += 1;
    }
    let mails = f.mails().await.len();
    assert_eq!(mails, usize::try_from(MAILS_PER_ACCOUNT).unwrap());
    assert!(
        answered > mails,
        "vacuum guard: the account's mail limit ({mails}) was reached before the source's ({answered})"
    );
    let refused = f.ask(&browser, "Ali", ALI_MAIL).await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn an_address_opens_a_few_wrong_links() {
    let f = fixture().await;
    let wrong = format!("/panel/reset?token={}", "0".repeat(64));
    for n in 0..WRONG_PER_SOURCE {
        let answer = f.get(&Browser::new(), &wrong).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{n}");
    }
    let answer = f.get(&Browser::new(), &wrong).await;
    assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS);
}

/// K234 (4): a GM's password is reset only from the GMs' networks.
#[tokio::test]
async fn a_gm_gets_a_link_only_inside_the_gm_networks() {
    let f = fixture_with(AllowedNetworks::only("192.0.2.0/24").unwrap()).await;
    f.give_ali_an_address();
    f.accounts.set_authority("Ali", 0).await.unwrap();
    let elsewhere = Browser {
        peer: "203.0.113.5:50000".parse().unwrap(),
        ..Browser::new()
    };
    let inside = Browser {
        peer: "192.0.2.10:50000".parse().unwrap(),
        ..Browser::new()
    };
    let outside = f.ask(&elsewhere, "Ali", ALI_MAIL).await;
    assert_eq!(outside.status, StatusCode::OK, "the same answer");
    assert_eq!(f.mails().await.len(), 0);
    f.ask(&inside, "Ali", ALI_MAIL).await;
    let token = f.token().await;
    let refused = f.set_password(&elsewhere, &token, FRESH, FRESH).await;
    assert_eq!(
        refused.status,
        StatusCode::NOT_FOUND,
        "the link went elsewhere"
    );
    assert_eq!(f.gateway.changes(), []);
}

/// No line holds the link, the address or a password (R-SEC-1).
#[tokio::test]
async fn no_link_address_or_password_reaches_a_log() {
    #[derive(Clone, Default)]
    struct Lines(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Lines {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let lines = Lines::default();
    let writer = lines.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let f = fixture().await;
    f.give_ali_an_address();
    f.ask(&Browser::new(), "Ali", ALI_MAIL).await;
    let token = f.token().await;
    f.set_password(&Browser::new(), &token, FRESH, FRESH).await;
    let fields = [
        ("name", "Kaan"),
        ("email", "kaan@example.org"),
        ("password", "kaan-password"),
        ("again", "kaan-password"),
    ];
    f.post(&Browser::new(), "/panel/register", &fields).await;

    let text = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
    for done in [
        "panel reset mail asked for",
        "account password reset by e-mail",
        "account created in the panel",
    ] {
        assert!(text.contains(done), "vacuum guard: {done}: {text}");
    }
    for secret in [
        token.as_str(),
        ALI_MAIL,
        "kaan@example.org",
        FRESH,
        "kaan-password",
        "$argon2id$",
    ] {
        assert!(!text.contains(secret), "{secret}");
    }
}
