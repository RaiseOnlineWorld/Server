//! The game login's two-factor step (K414 (4), K412 (2); `docs/phase-11/re-p11-a2-followup-CORRECTION-login-2fa.md`):
//! for an account with 2FA on, `/login` answers `redirect: "security"` with the usual token and session key but
//! completes nothing: World only holds the session (r2-gm-auth-1), which opens for every door only once `/security`
//! took the account's current code, with the same token (the client gets no new one). Without 2FA nothing changes.
//! The code check itself is the game's desk (`ro-server`); here a fake.

use super::*;

use ro_login::two_factor::{CodeVerdict, LoginTwoFactor, LoginTwoFactorFuture};

/// The code the fake takes.
const RIGHT: &str = "123456";

/// 2FA in memory: the accounts that have it on, and the answer of the next checks.
#[derive(Default)]
struct FakeTwoFactor {
    on: Mutex<Vec<AccountId>>,
    /// `is_on` cannot tell.
    unreadable: AtomicBool,
    /// The verdict for every code instead of the right/wrong rule.
    verdict: Mutex<Option<CodeVerdict>>,
    /// The codes checked, by account.
    checked: Mutex<Vec<(AccountId, String)>>,
}

impl LoginTwoFactor for FakeTwoFactor {
    fn is_on(&self, account: AccountId) -> LoginTwoFactorFuture<'_, Option<bool>> {
        let answer = if self.unreadable.load(Ordering::SeqCst) {
            None
        } else {
            Some(self.on.lock().unwrap().contains(&account))
        };
        Box::pin(async move { answer })
    }

    fn check(&self, account: AccountId, code: String) -> LoginTwoFactorFuture<'_, CodeVerdict> {
        let verdict = (*self.verdict.lock().unwrap()).unwrap_or(if code == RIGHT {
            CodeVerdict::Correct
        } else {
            CodeVerdict::Wrong(Duration::ZERO)
        });
        self.checked.lock().unwrap().push((account, code));
        Box::pin(async move { verdict })
    }
}

/// A fixture whose login asks the 2FA of the fake; Ali has 2FA on when `is_on`.
async fn two_factor_fixture(is_on: bool) -> (Fixture, Arc<FakeTwoFactor>, AccountRow) {
    let mut f = fixture(auto_register(false));
    let fake = Arc::new(FakeTwoFactor::default());
    f.state = f
        .state
        .clone()
        .with_two_factor(Arc::clone(&fake) as Arc<dyn LoginTwoFactor>);
    let ali = stored_account(&f.accounts, "Ali", "secret-pw").await;
    if is_on {
        fake.on.lock().unwrap().push(ali.id);
    }
    (f, fake, ali)
}

impl Fixture {
    /// The step-1 answer of Ali's login.
    async fn first_step(&self) -> ro_protocol::http::LoginResponse {
        match self.login("Ali", "secret-pw").await.decoded("/login") {
            HttpBody::LoginResponse(answer) => answer,
            other => panic!("login refused: {other:?}"),
        }
    }

    async fn security(&self, token: Option<&str>, code: &str) -> Answer {
        self.post("/security", token, json!({ "code": code })).await
    }

    /// Whether `/servers` takes `token` now.
    async fn servers_take(&self, token: &str) -> bool {
        let answer = self.post("/servers", Some(token), json!({})).await;
        matches!(answer.decoded("/servers"), HttpBody::ServersResponse(_))
    }

    /// Whether World has no session at all, live or held.
    fn world_is_empty(&self) -> bool {
        self.world.sessions.lock().unwrap().is_empty() && self.world.held.lock().unwrap().is_empty()
    }
}

// covers: http:security
#[tokio::test]
async fn a_login_with_2fa_waits_for_the_code_and_the_session_is_not_usable_yet() {
    let (f, _fake, _) = two_factor_fixture(true).await;
    let first = f.first_step().await;
    assert_eq!(first.outcome, facts::HTTP_OUTCOME_SUCCESS);
    assert_eq!(first.redirect, facts::HTTP_LOGIN_REDIRECT_SECURITY);
    assert_eq!(first.message, facts::HTTP_LOGIN_MESSAGE_SECURITY);
    assert!(!first.token.is_empty() && !first.session_key.is_empty());
    assert!(!f.servers_take(&first.token).await, "not before the code");
    let characters = f
        .post(
            "/characters",
            Some(&first.token),
            json!({"serverId": SERVER_ID}),
        )
        .await;
    characters.assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
}

#[tokio::test]
async fn the_right_code_completes_the_login_with_the_first_token() {
    let (f, fake, ali) = two_factor_fixture(true).await;
    let first = f.first_step().await;
    let answer = f.security(Some(&first.token), RIGHT).await;
    assert_eq!(answer.status, StatusCode::OK);
    match answer.decoded("/security") {
        HttpBody::SecurityResponse(done) => {
            assert_eq!(done.outcome, facts::HTTP_OUTCOME_SUCCESS);
            assert_eq!(done.message, facts::HTTP_SECURITY_MESSAGE);
        }
        other => panic!("expected a SecurityResponse, got {other:?}"),
    }
    assert!(
        f.servers_take(&first.token).await,
        "the step-1 token goes on"
    );
    assert_eq!(
        fake.checked.lock().unwrap().clone(),
        [(ali.id, RIGHT.to_owned())]
    );
    // Done once: a second code is not asked.
    f.security(Some(&first.token), RIGHT)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TWO_FACTOR_NOT_ASKED);
}

#[tokio::test]
async fn a_wrong_code_or_a_waiting_account_is_refused_and_the_session_stays_closed() {
    let (f, fake, _) = two_factor_fixture(true).await;
    let first = f.first_step().await;
    for wrong in ["654321", "12345", "12a456", ""] {
        f.security(Some(&first.token), wrong)
            .await
            .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TWO_FACTOR_WRONG);
    }
    assert_eq!(
        fake.checked.lock().unwrap().len(),
        1,
        "only six digits reach the desk"
    );
    *fake.verdict.lock().unwrap() = Some(CodeVerdict::Wait(Duration::from_secs(60)));
    f.security(Some(&first.token), RIGHT)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TWO_FACTOR_WAIT);
    assert!(!f.servers_take(&first.token).await);
    *fake.verdict.lock().unwrap() = None;
    let done = f.security(Some(&first.token), RIGHT).await;
    assert!(matches!(
        done.decoded("/security"),
        HttpBody::SecurityResponse(_)
    ));
    assert!(f.servers_take(&first.token).await);
}

#[tokio::test]
async fn the_code_is_refused_after_its_time_and_the_session_ends() {
    let (f, _fake, _) = two_factor_fixture(true).await;
    let first = f.first_step().await;
    f.clock
        .advance(ro_login::two_factor::CODE_WINDOW + Duration::from_secs(1));
    f.security(Some(&first.token), RIGHT)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TWO_FACTOR_EXPIRED);
    assert!(f.world_is_empty(), "the session of the login ended");
    f.security(Some(&first.token), RIGHT)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
}

#[tokio::test]
async fn without_2fa_the_login_is_as_before() {
    let (f, fake, _) = two_factor_fixture(false).await;
    let first = f.first_step().await;
    assert_eq!(first.redirect, facts::HTTP_LOGIN_REDIRECT);
    assert_eq!(first.message, facts::HTTP_LOGIN_MESSAGE);
    assert!(f.servers_take(&first.token).await);
    f.security(Some(&first.token), RIGHT)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TWO_FACTOR_NOT_ASKED);
    assert!(fake.checked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn security_needs_a_live_session_token_and_its_one_key() {
    let (f, _fake, _) = two_factor_fixture(true).await;
    let first = f.first_step().await;
    f.security(None, RIGHT)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    f.security(Some("not-a-token"), RIGHT)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    let malformed = f
        .post("/security", Some(&first.token), json!({ "code": 123456 }))
        .await;
    malformed.assert_refusal(StatusCode::BAD_REQUEST, facts::HTTP_REFUSAL_BAD_REQUEST);
    assert!(!f.servers_take(&first.token).await);
}

#[tokio::test]
async fn a_2fa_state_that_cannot_be_read_refuses_the_login_and_keeps_no_session() {
    let (f, fake, _) = two_factor_fixture(true).await;
    fake.unreadable.store(true, Ordering::SeqCst);
    let answer = f.login("Ali", "secret-pw").await;
    answer.assert_refusal(
        StatusCode::SERVICE_UNAVAILABLE,
        facts::HTTP_REFUSAL_SERVER_ERROR,
    );
    assert!(f.world_is_empty(), "never a login without its code");
}

/// 2FA switched off between the two steps (a GM's switch-off, K414 (3)): the account asks no code any more.
#[tokio::test]
async fn a_2fa_switched_off_meanwhile_lets_the_login_go_on() {
    let (f, fake, _) = two_factor_fixture(true).await;
    let first = f.first_step().await;
    *fake.verdict.lock().unwrap() = Some(CodeVerdict::NotOn);
    let done = f.security(Some(&first.token), "000000").await;
    assert!(matches!(
        done.decoded("/security"),
        HttpBody::SecurityResponse(_)
    ));
    assert!(f.servers_take(&first.token).await);
}

#[tokio::test]
async fn a_logout_ends_a_login_that_waits_for_its_code() {
    let (f, _fake, _) = two_factor_fixture(true).await;
    let first = f.first_step().await;
    assert_eq!(
        f.world.held.lock().unwrap().len(),
        1,
        "vacuum guard: World holds the login's session"
    );
    let answer = f.post("/logout", Some(&first.token), json!({})).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(f.world_is_empty());
}

/// r2-gm-auth-1: a login that knows the password but not the code gets a session World only holds. It neither acts
/// as the owner, who plays with 2FA done, nor ends the owner's session; only its right code opens it, and only then
/// does it replace the owner's session, as a login does.
#[tokio::test]
async fn a_password_alone_neither_uses_nor_ends_the_owners_session() {
    let (f, _fake, ali) = two_factor_fixture(true).await;
    let owner = f.first_step().await;
    let done = f.security(Some(&owner.token), RIGHT).await;
    assert!(matches!(
        done.decoded("/security"),
        HttpBody::SecurityResponse(_)
    ));
    assert!(
        f.servers_take(&owner.token).await,
        "vacuum guard: the owner is in"
    );

    let other = f.first_step().await;
    assert_eq!(other.redirect, facts::HTTP_LOGIN_REDIRECT_SECURITY);
    let other_key = SessionKey::new(other.session_key.clone());
    assert!(
        !f.world.sessions.lock().unwrap().contains_key(&other_key),
        "no live session before the code: no door names the owner for it"
    );
    assert_eq!(
        f.world.held.lock().unwrap().get(&other_key),
        Some(&ali.id),
        "World holds it"
    );
    assert!(
        f.servers_take(&owner.token).await,
        "the owner's session stays"
    );
    assert!(!f.servers_take(&other.token).await);

    let done = f.security(Some(&other.token), RIGHT).await;
    assert!(matches!(
        done.decoded("/security"),
        HttpBody::SecurityResponse(_)
    ));
    assert!(f.servers_take(&other.token).await, "its code opened it");
    assert!(
        !f.servers_take(&owner.token).await,
        "and it replaced the owner's session, as a login does"
    );
}

/// auth-web-1: a new login of an account ends its earlier logins that still wait for their code (the newest login
/// wins, as World keeps one session per account), so logging in again and again without the code never reaches the
/// account's bound. The ended logins stay out; the newest one still waits for its code.
#[tokio::test]
async fn a_new_login_ends_the_accounts_earlier_logins_that_wait() {
    let (f, _fake, _) = two_factor_fixture(true).await;
    let rounds = ro_login::two_factor::MOST_WAITING_PER_ACCOUNT + 2;
    let mut tokens = Vec::with_capacity(rounds);
    for round in 0..rounds {
        let first = f.first_step().await;
        assert_eq!(
            first.redirect,
            facts::HTTP_LOGIN_REDIRECT_SECURITY,
            "login {round} waits for its code"
        );
        tokens.push(first.token);
    }
    assert_eq!(
        f.world.held.lock().unwrap().len(),
        1,
        "World holds the newest login alone: the earlier ones were ended"
    );
    let newest = tokens.pop().unwrap();
    assert!(!f.servers_take(&newest).await, "the newest one is closed");
    for ended in &tokens {
        assert!(!f.servers_take(ended).await, "an ended login stays out");
        f.security(Some(ended), RIGHT)
            .await
            .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    }
    let done = f.security(Some(&newest), RIGHT).await;
    assert!(matches!(
        done.decoded("/security"),
        HttpBody::SecurityResponse(_)
    ));
    assert!(f.servers_take(&newest).await);
}

/// auth-web-1, fail closed: an earlier login that World cannot end keeps its place at the gate and stays closed. It
/// is never forgotten while World may still hold it, so the account's bound is reached and the next login is
/// refused, never let in.
#[tokio::test]
async fn an_earlier_login_world_cannot_end_keeps_its_place_and_stays_closed() {
    let (f, _fake, _) = two_factor_fixture(true).await;
    let first = f.first_step().await;
    f.world.logout_fails.store(true, Ordering::SeqCst);
    for round in 1..ro_login::two_factor::MOST_WAITING_PER_ACCOUNT {
        let next = f.first_step().await;
        assert_eq!(
            next.redirect,
            facts::HTTP_LOGIN_REDIRECT_SECURITY,
            "login {round} waits for its code"
        );
    }
    assert_eq!(
        f.world.held.lock().unwrap().len(),
        ro_login::two_factor::MOST_WAITING_PER_ACCOUNT,
        "vacuum guard: World could end none of them"
    );
    assert!(
        !f.servers_take(&first.token).await,
        "the first one stays closed"
    );
    f.login("Ali", "secret-pw")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_LOGIN_WAIT);
    f.world.logout_fails.store(false, Ordering::SeqCst);
    let done = f.security(Some(&first.token), RIGHT).await;
    assert!(
        matches!(done.decoded("/security"), HttpBody::SecurityResponse(_)),
        "it still waits for its code"
    );
}
