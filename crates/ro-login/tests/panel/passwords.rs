//! The two passwords and the reset of the forgotten one.

use super::*;

const NEW: [(&str, &str); 3] = [
    ("present", PASSWORD),
    ("new", "another-password"),
    ("again", "another-password"),
];

/// Every other session of the account ends, in the panel and in the game; this browser gets a new one.
#[tokio::test]
async fn a_password_change_ends_the_other_sessions() {
    let f = fixture().await;
    let (ali, thief) = (f.logged_in().await, f.logged_in().await);
    let csrf = f.csrf(&ali).await;
    let mut fields = vec![("csrf", csrf.as_str())];
    fields.extend_from_slice(&NEW);
    let changed = f.post(&ali, "/panel/password", &fields).await;
    assert_eq!(changed.location(), "/panel/security", "{}", changed.body);
    for browser in [&thief, &ali] {
        let page = f.get(browser, "/panel/overview").await;
        assert_eq!(page.location(), "/panel/login", "an old cookie");
    }
    let renewed = Browser {
        cookie: cookie_of(&changed),
        ..Browser::new()
    };
    let page = f.get(&renewed, "/panel/security").await;
    assert!(page.body.contains("Your account password was changed"));
    let changes = f.gateway.changes();
    let [
        Asked::StorePassword(account, old, new),
        Asked::EndGameSessions(ended),
    ] = &changes[..]
    else {
        panic!("{changes:?}");
    };
    assert_eq!((*account, *ended), (f.ali.id, f.ali.id));
    assert_eq!(*old, f.ali.password_hash, "only the judged password");
    let hasher = PasswordHasher::for_tests(1);
    assert!(hasher.verify("another-password", new).await.unwrap());
}

/// An unconfirmed change may stand, so the old sessions end all the same.
#[tokio::test]
async fn an_unconfirmed_password_change_ends_the_sessions_too() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let csrf = f.csrf(&ali).await;
    *f.gateway.answer.lock().unwrap() = Err(PanelFailure::OutcomeUnknown);
    let mut fields = vec![("csrf", csrf.as_str())];
    fields.extend_from_slice(&NEW);
    let answer = f.post(&ali, "/panel/password", &fields).await;
    assert!(answer.body.contains("not confirmed"), "{}", answer.body);
    assert_eq!(
        f.get(&ali, "/panel/overview").await.location(),
        "/panel/login"
    );
    assert_eq!(f.gateway.changes().len(), 2, "the game's sessions as well");
}

#[tokio::test]
async fn a_bad_password_form_changes_nothing() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    for (present, new, again, told) in [
        (
            "wrong-password",
            "another-password",
            "another-password",
            "present account password is wrong",
        ),
        (
            PASSWORD,
            "another-password",
            "another-passwork",
            "not the same",
        ),
        (PASSWORD, "short", "short", "6 to 64"),
        (PASSWORD, PASSWORD, PASSWORD, "is the old one"),
    ] {
        let fields = [("present", present), ("new", new), ("again", again)];
        let page = f.submit(&ali, "/panel/password", &fields).await;
        assert!(page.body.contains(told), "{told}: {}", page.body);
    }
    assert_eq!(f.gateway.changes(), []);
}

/// The old protection password goes to the game's desk as typed; only the new one is hashed here.
#[tokio::test]
async fn the_seal_password_is_changed_with_the_old_one() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let form = |old, new, again| [("old", old), ("new", new), ("again", again)];
    let path = "/panel/seal-password";
    for (fields, told) in [
        (form("1234", "123", "123"), "4 to 9 digits"),
        (form("1234", "1234567890", "1234567890"), "4 to 9 digits"),
        (form("1234", "12a4", "12a4"), "4 to 9 digits"),
        (form("1234", "5678", "5679"), "not the same"),
        (form("1234", "1234", "1234"), "is the old one"),
    ] {
        let page = f.submit(&ali, path, &fields).await;
        assert!(page.body.contains(told), "{told}: {}", page.body);
    }
    assert_eq!(f.gateway.changes(), []);
    let page = f.submit(&ali, path, &form("12345", "5678", "5678")).await;
    assert!(page.body.contains("protection password was changed"));
    let changes = f.gateway.changes();
    let [Asked::ChangeSeal(account, old, new)] = &changes[..] else {
        panic!("{changes:?}");
    };
    assert_eq!((*account, old.as_str()), (f.ali.id, "12345"));
    let hasher = PasswordHasher::for_tests(1);
    assert!(hasher.verify("5678", new).await.unwrap());

    let minute = Duration::from_secs(60);
    for (failure, told) in [
        (
            PanelFailure::WrongSealPassword(Duration::ZERO),
            "is wrong. Nothing",
        ),
        (
            PanelFailure::WrongSealPassword(minute),
            "Try again in 1 min.",
        ),
        (PanelFailure::SealWait(minute * 5), "Try again in 5 min."),
    ] {
        *f.gateway.answer.lock().unwrap() = Err(failure);
        let page = f.submit(&ali, path, &form("1111", "5678", "5678")).await;
        assert!(page.body.contains(told), "{told}: {}", page.body);
    }
}

/// K374 (3): a protection-password change that lost a race against another session's is told so, and its
/// session stays: the next request is served and the next change goes through.
#[tokio::test]
async fn a_lost_seal_race_is_told_and_the_session_stays() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let path = "/panel/seal-password";
    let told = "changed meanwhile";
    let done = "It works in the game at once.";
    let fields = [("old", "1234"), ("new", "5678"), ("again", "5678")];
    // Vacuum guard: a single change is not told the race.
    let page = f.submit(&ali, path, &fields).await;
    assert!(page.body.contains(done));
    assert!(!page.body.contains(told), "{}", page.body);

    *f.gateway.answer.lock().unwrap() = Err(PanelFailure::SealChangedMeanwhile);
    let csrf = f.csrf(&ali).await;
    let mut posted = vec![("csrf", csrf.as_str())];
    posted.extend_from_slice(&fields);
    let lost = f.post(&ali, path, &posted).await;
    assert_eq!(lost.location(), "/panel/security", "{}", lost.body);
    let page = f.get(&ali, lost.location()).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body.contains(
            "The item protection password was changed meanwhile. Nothing was changed. Try again."
        ),
        "{}",
        page.body
    );

    let overview = f.get(&ali, "/panel/overview").await;
    assert_eq!(overview.status, StatusCode::OK, "the session stays");
    *f.gateway.answer.lock().unwrap() = Ok(());
    let page = f
        .submit(
            &ali,
            path,
            &[("old", "5678"), ("new", "2468"), ("again", "2468")],
        )
        .await;
    assert!(page.body.contains(done));
    let changes = f.gateway.changes();
    assert_eq!(changes.len(), 3, "{changes:?}");
    assert!(
        changes
            .iter()
            .all(|asked| matches!(asked, Asked::ChangeSeal(account, _, _) if *account == f.ali.id)),
        "{changes:?}"
    );

    // The account that is gone still ends the session: the race's notice is its own.
    *f.gateway.answer.lock().unwrap() = Err(PanelFailure::AccountGone);
    let csrf = f.csrf(&ali).await;
    let mut posted = vec![("csrf", csrf.as_str())];
    posted.extend_from_slice(&fields);
    let gone = f.post(&ali, path, &posted).await;
    assert_eq!(gone.location(), "/panel/login");
    assert_eq!(
        f.get(&ali, "/panel/overview").await.location(),
        "/panel/login"
    );
}

/// K233 (3): asking and finishing need the account password; stopping is one click on every page.
#[tokio::test]
async fn a_running_reset_is_told_on_every_page_and_stopped_with_one_click() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let request = "/panel/seal-reset/request";
    let page = f
        .submit(&ali, request, &[("present", "wrong-password")])
        .await;
    assert!(page.body.contains("present account password is wrong"));
    assert_eq!(f.gateway.changes(), []);
    f.submit(&ali, request, &[("present", PASSWORD)]).await;
    assert_eq!(f.gateway.changes(), [Asked::RequestReset(f.ali.id)]);

    let alarm = "Somebody asked to reset the item protection password";
    let quiet = f.get(&ali, "/panel/overview").await.body;
    assert!(!quiet.contains(alarm), "vacuum guard: none runs");
    for reset in [SealReset::Waits(in_hours(72)), SealReset::Open(in_hours(9))] {
        *f.gateway.reset.lock().unwrap() = reset;
        for path in ["overview", "orders", "gifts", "security", "history"] {
            let page = f.get(&ali, &format!("/panel/{path}")).await.body;
            assert!(page.contains(alarm), "{path}");
            assert!(
                page.contains(r#"action="/panel/seal-reset/stop""#),
                "{path}"
            );
        }
    }
    let page = f.submit(&ali, "/panel/seal-reset/stop", &[]).await;
    assert!(page.body.contains("change it now"));
    assert_eq!(
        f.gateway.changes().last(),
        Some(&Asked::StopReset(f.ali.id))
    );
}

#[tokio::test]
async fn a_reset_ends_with_a_new_password_only_when_it_is_open() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let fields = [("present", PASSWORD), ("new", "5678"), ("again", "5678")];
    let finish = "/panel/seal-reset/finish";
    for shut in [
        SealReset::None,
        SealReset::Barred(in_hours(1)),
        SealReset::Waits(in_hours(1)),
    ] {
        *f.gateway.reset.lock().unwrap() = shut;
        let page = f.submit(&ali, finish, &fields).await;
        assert!(page.body.contains("stands differently"), "{shut:?}");
        assert!(!page.body.contains(r#"action="/panel/seal-reset/finish""#));
    }
    assert_eq!(f.gateway.changes(), []);
    *f.gateway.reset.lock().unwrap() = SealReset::Open(in_hours(1));
    f.submit(&ali, finish, &fields).await;
    let changes = f.gateway.changes();
    assert!(
        matches!(&changes[..], [Asked::FinishReset(account, _)] if *account == f.ali.id),
        "{changes:?}"
    );
}

/// The lines of the whole visit, at every level, hold no password, cookie or form token (R-SEC-1).
#[tokio::test]
async fn no_password_reaches_a_log() {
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
    let wrong = f
        .try_login(&Browser::new(), "Ali", "mistyped-password")
        .await;
    assert_eq!(wrong.status, StatusCode::FORBIDDEN);
    let ali = f.logged_in().await;
    let csrf = f.csrf(&ali).await;
    let seal = [("old", "739182"), ("new", "864209"), ("again", "864209")];
    f.submit(&ali, "/panel/seal-password", &seal).await;
    let mut fields = vec![("csrf", csrf.as_str())];
    fields.extend_from_slice(&NEW);
    f.post(&ali, "/panel/password", &fields).await;

    let text = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
    assert!(
        text.contains("panel login accepted"),
        "vacuum guard: {text}"
    );
    assert!(text.contains("account password changed"), "vacuum guard");
    let cookie = ali.cookie.split_once('=').unwrap().1;
    for secret in [
        "mistyped-password",
        PASSWORD,
        "another-password",
        "739182",
        "864209",
        cookie,
        csrf.as_str(),
        "$argon2id$",
    ] {
        assert!(!text.contains(secret), "{secret}");
    }
}

/// K395: a reset of the item protection password that began on the panel warns an account with an e-mail address by
/// a plain mail without a link; an account without one gets none, and a refused request sends none.
#[tokio::test]
async fn a_begun_protection_reset_warns_the_address_by_mail() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let request = "/panel/seal-reset/request";
    f.submit(&ali, request, &[("present", PASSWORD)]).await;
    assert_eq!(f.gateway.changes(), [Asked::RequestReset(f.ali.id)]);
    assert!(f.mails().await.is_empty(), "no address, no mail");
    assert!(
        f.accounts
            .set_email(f.ali.id, Some("ali@example.org".to_owned()))
    );
    f.submit(&ali, request, &[("present", "wrong-password")])
        .await;
    assert!(
        f.mails().await.is_empty(),
        "a refused request sends nothing"
    );
    f.submit(&ali, request, &[("present", PASSWORD)]).await;
    let mails = f.mails().await;
    assert_eq!(mails.len(), 1, "{mails:?}");
    assert_eq!(mails[0].to, "ali@example.org");
    assert!(
        mails[0].text.contains("item protection password"),
        "the reset is named"
    );
    assert!(!mails[0].text.contains("http"), "no link");
    assert_eq!(
        f.gateway.changes().len(),
        2,
        "the reset itself runs as before"
    );
}

/// K397 (5): a changed account password warns an account with an e-mail address by a plain mail without a link;
/// an account without one gets none, and a refused change sends none.
#[tokio::test]
async fn a_changed_account_password_warns_the_address_by_mail() {
    let f = fixture().await;
    assert!(
        f.accounts
            .set_email(f.ali.id, Some("ali@example.org".to_owned()))
    );
    let ali = f.logged_in().await;
    let csrf = f.csrf(&ali).await;
    let wrong = [
        ("csrf", csrf.as_str()),
        ("present", "wrong-password"),
        ("new", "another-password"),
        ("again", "another-password"),
    ];
    f.post(&ali, "/panel/password", &wrong).await;
    assert!(f.mails().await.is_empty(), "a refused change sends nothing");
    let mut fields = vec![("csrf", csrf.as_str())];
    fields.extend_from_slice(&NEW);
    f.post(&ali, "/panel/password", &fields).await;
    let mails = f.mails().await;
    assert_eq!(mails.len(), 1, "vacuum guard: {mails:?}");
    assert_eq!(mails[0].to, "ali@example.org");
    assert_eq!(mails[0].subject, "Your account password was changed");
    assert!(
        mails[0].text.contains("account panel"),
        "the change is named"
    );
    assert!(!mails[0].text.contains("http"), "no link");
}

/// K397 (5): without an e-mail address a changed account password sends no mail.
#[tokio::test]
async fn a_changed_account_password_without_an_address_sends_no_mail() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let csrf = f.csrf(&ali).await;
    let mut fields = vec![("csrf", csrf.as_str())];
    fields.extend_from_slice(&NEW);
    let changed = f.post(&ali, "/panel/password", &fields).await;
    assert_eq!(
        changed.location(),
        "/panel/security",
        "vacuum guard: changed"
    );
    assert!(f.mails().await.is_empty());
}
