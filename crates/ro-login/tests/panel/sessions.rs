//! Logins and sessions of the panel.

use super::*;

#[tokio::test]
async fn a_page_without_a_session_leads_to_the_login() {
    let f = fixture().await;
    let mut stranger = Browser::new();
    for cookie in ["", "__Host-panel=", "__Host-panel=00ff", "panel=x"] {
        stranger.cookie = cookie.to_owned();
        for path in ["/panel/overview", "/panel/orders", "/panel/history"] {
            let answer = f.get(&stranger, path).await;
            assert_eq!(answer.status, StatusCode::SEE_OTHER, "{cookie} {path}");
            assert_eq!(answer.location(), "/panel/login");
        }
    }
}

#[tokio::test]
async fn the_cookie_is_locked_to_the_panel() {
    let f = fixture().await;
    let answer = f.try_login(&Browser::new(), "Ali", PASSWORD).await;
    let cookie = answer.cookie();
    let id = cookie_of(&answer);
    let id = id.strip_prefix("__Host-panel=").unwrap();
    assert_eq!(id.len(), 64, "256 bits");
    for part in ["; Path=/", "; HttpOnly", "; SameSite=Strict", "; Secure"] {
        assert!(cookie.contains(part), "{part}: {cookie}");
    }
    assert!(!cookie.contains("Domain"));
    assert_eq!(
        *f.gateway.asked.lock().unwrap(),
        [Asked::LoggedIn(f.ali.id)],
        "a line of the history"
    );
    // Another login is another session.
    let second = f.try_login(&Browser::new(), "Ali", PASSWORD).await;
    assert_ne!(cookie_of(&second), cookie_of(&answer));
}

/// An unknown name, a wrong password and a closed account get the same answer for the same work.
#[tokio::test]
async fn the_answer_does_not_tell_whether_an_account_exists() {
    let f = fixture().await;
    let hash = PasswordHasher::for_tests(1).hash(PASSWORD).await.unwrap();
    let closed = f.accounts.create("Closed", &hash).await.unwrap();
    assert!(f.accounts.close(closed.id));
    let mut answers = Vec::new();
    for (name, password) in [
        ("Ali", "wrong-password"),
        ("Nobody", "wrong-password"),
        ("Closed", PASSWORD),
    ] {
        let before = f.passwords.runs();
        let answer = f.try_login(&Browser::new(), name, password).await;
        assert_eq!(f.passwords.runs() - before, 1, "{name}: one Argon2 run");
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{name}");
        assert_eq!(answer.cookie(), "", "{name}");
        answers.push(answer.body);
    }
    assert!(answers[0].contains("The account name or the password is wrong."));
    assert_eq!(answers[0], answers[1]);
    assert_eq!(answers[0], answers[2]);
}

/// The waits are the login's (Phase 8 Task 3): the sixth wrong password of a name from an address
/// starts one, for an unknown name too, and the right password is not heard meanwhile.
#[tokio::test]
async fn wrong_passwords_wait_as_at_the_login() {
    let f = fixture().await;
    let browser = Browser::new();
    for name in ["Ali", "Nobody"] {
        for _ in 0..6 {
            let answer = f.try_login(&browser, name, "wrong-password").await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{name}");
        }
        let runs = f.passwords.runs();
        let waits = f.try_login(&browser, name, PASSWORD).await;
        assert_eq!(waits.status, StatusCode::TOO_MANY_REQUESTS, "{name}");
        assert_eq!(f.passwords.runs(), runs, "{name}: not judged");
    }
    // The owner comes from another address.
    let owner = Browser {
        peer: "198.51.100.4:1000".parse().unwrap(),
        ..Browser::new()
    };
    let answer = f.try_login(&owner, "Ali", PASSWORD).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    f.clock.advance(Duration::from_secs(60));
    let answer = f.try_login(&browser, "Ali", PASSWORD).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn an_ended_session_cannot_act() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let csrf = f.csrf(&ali).await;
    let out = f.post(&ali, "/panel/logout", &[("csrf", &csrf)]).await;
    assert_eq!(out.location(), "/panel/login");
    assert!(out.cookie().contains("Max-Age=0"), "{}", out.cookie());

    let idle = f.logged_in().await;
    let idle_csrf = f.csrf(&idle).await;
    f.clock.advance(session::IDLE);
    for (browser, csrf) in [(&ali, &csrf), (&idle, &idle_csrf)] {
        let page = f.get(browser, "/panel/overview").await;
        assert_eq!(page.location(), "/panel/login");
        let act = f
            .post(browser, "/panel/seal-reset/stop", &[("csrf", csrf)])
            .await;
        assert_eq!(act.location(), "/panel/login");
    }
    assert_eq!(f.gateway.changes(), []);
}

#[tokio::test]
async fn an_account_that_is_gone_ends_its_session() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    *f.gateway.account.lock().unwrap() = Err(PanelFailure::AccountGone);
    assert_eq!(
        f.get(&ali, "/panel/overview").await.location(),
        "/panel/login"
    );
    // The session itself is over, not only this page.
    assert_eq!(
        f.get(&ali, "/panel/history").await.location(),
        "/panel/login"
    );
}

#[tokio::test]
async fn one_account_does_not_ask_without_end() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let mut served = 0;
    while f.get(&ali, "/panel/history").await.status == StatusCode::OK {
        served += 1;
        assert!(served < 1_000, "no limit");
    }
    assert_eq!(served, 120, "calls a minute");
    assert_eq!(
        f.get(&ali, "/panel/history").await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
    f.clock.advance(Duration::from_secs(60));
    assert_eq!(f.get(&ali, "/panel/history").await.status, StatusCode::OK);
}
