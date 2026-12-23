//! Account repositories that change one answer of the in-memory one, and the other refusals: World
//! unavailable, a character ticket as a session token, a dev listener outside loopback, a stalled body.

use super::*;

// ---------------------------------------------------------------------------------------------
// Account repositories that change one answer of the in-memory one.

/// Every account it finds is closed (`game.account.status = 'closed'`).
struct ClosedAccounts(Arc<MemAccountRepo>);

impl AccountRepo for ClosedAccounts {
    async fn find_by_login(&self, login: &str) -> Result<Option<AccountRow>, ro_db::DbError> {
        let found = self.0.find_by_login(login).await?;
        Ok(found.map(|mut row| {
            row.status = "closed".to_owned();
            row
        }))
    }
    async fn create(
        &self,
        login: &str,
        hash: &ro_db::PasswordHash,
    ) -> Result<AccountRow, ro_db::CreateAccountError> {
        self.0.create(login, hash).await
    }
    async fn touch_login(&self, id: AccountId, at: jiff::Timestamp) -> Result<(), ro_db::DbError> {
        self.0.touch_login(id, at).await
    }
}

/// The first lookup misses although the account exists, as when another login creates the name
/// between this login's lookup and its insert.
struct RacingAccounts {
    inner: Arc<MemAccountRepo>,
    miss_next: AtomicBool,
}

impl AccountRepo for RacingAccounts {
    async fn find_by_login(&self, login: &str) -> Result<Option<AccountRow>, ro_db::DbError> {
        if self.miss_next.swap(false, Ordering::SeqCst) {
            return Ok(None);
        }
        self.inner.find_by_login(login).await
    }
    async fn create(
        &self,
        login: &str,
        hash: &ro_db::PasswordHash,
    ) -> Result<AccountRow, ro_db::CreateAccountError> {
        self.inner.create(login, hash).await
    }
    async fn touch_login(&self, id: AccountId, at: jiff::Timestamp) -> Result<(), ro_db::DbError> {
        self.inner.touch_login(id, at).await
    }
}

#[tokio::test]
async fn a_closed_account_is_refused_with_the_credentials_envelope() {
    let f = fixture_with(auto_register(true), |a| Arc::new(ClosedAccounts(a)));
    stored_account(&f.accounts, "Ali", "pw-ali").await;
    f.login("Ali", "pw-ali")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CREDENTIALS);
    assert!(f.world.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_name_created_by_a_racing_login_is_checked_against_its_password() {
    for (password, accepted) in [("pw-ali", true), ("not-the-pw", false)] {
        let f = fixture_with(auto_register(true), |a| {
            Arc::new(RacingAccounts {
                inner: a,
                miss_next: AtomicBool::new(true),
            })
        });
        let ali = stored_account(&f.accounts, "Ali", "pw-ali").await;
        let answer = f.login("Ali", password).await;
        if accepted {
            let HttpBody::LoginResponse(r) = answer.decoded("/login") else {
                panic!(
                    "the racing login was refused: {} {}",
                    answer.status,
                    String::from_utf8_lossy(&answer.bytes)
                );
            };
            assert_eq!(i64::from(r.user_id), ali.id.0);
        } else {
            answer.assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CREDENTIALS);
        }
        // No second account was created.
        assert_eq!(f.account("ali").await.id, ali.id);
    }
}

#[tokio::test]
async fn world_unavailable_is_a_503_envelope() {
    let f = fixture(auto_register(true));
    let token = f.token("Ali", "pw-ali").await;
    f.world.unavailable.store(true, Ordering::SeqCst);
    f.login("Ali", "pw-ali").await.assert_refusal(
        StatusCode::SERVICE_UNAVAILABLE,
        facts::HTTP_REFUSAL_SERVER_ERROR,
    );
    for path in ["/servers", "/characters"] {
        f.post(path, Some(&token), json!({"serverId": SERVER_ID}))
            .await
            .assert_refusal(
                StatusCode::SERVICE_UNAVAILABLE,
                facts::HTTP_REFUSAL_SERVER_ERROR,
            );
    }
}

#[tokio::test]
async fn a_character_ticket_is_not_a_session_token() {
    let f = fixture(auto_register(true));
    let token = f.token("Ali", "pw-ali").await;
    let ali = f.account("Ali").await;
    f.character(ali.id, "Hero_1").await;
    let list = f
        .post("/characters", Some(&token), json!({"serverId": SERVER_ID}))
        .await
        .json();
    let ticket = list["results"][0]["token"].as_str().unwrap().to_owned();
    // Same session, same account, valid signature: refused only for its kind.
    f.post("/servers", Some(&ticket), json!({}))
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    let ok = f.post("/servers", Some(&token), json!({})).await;
    assert_eq!(ok.status, StatusCode::OK);
    assert_eq!(ok.json()["type"], "success");
}

#[tokio::test]
async fn a_dev_listener_outside_loopback_is_refused() {
    let f = fixture(auto_register(true));
    for addr in ["0.0.0.0:9200", "192.0.2.10:9200", "[::]:9200"] {
        let cfg = LoginConfig {
            dev_bind: Some(addr.parse().unwrap()),
            ..config()
        };
        let result = serve(cfg, f.state.clone(), std::future::pending::<()>()).await;
        match result {
            Err(LoginError::DevBindNotLoopback { addr: refused }) => {
                assert_eq!(refused, addr.parse::<SocketAddr>().unwrap());
            }
            other => panic!("{addr}: expected DevBindNotLoopback, got {other:?}"),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_stalled_body_is_answered_408_within_the_request_timeout() {
    use futures::StreamExt as _;
    let f = fixture(auto_register(true));
    // Headers announce 16 000 bytes (under the body limit); one byte arrives, then nothing.
    let body =
        futures::stream::once(async { Ok::<_, io::Error>(axum::body::Bytes::from_static(b"{")) })
            .chain(futures::stream::pending());
    let request = Request::builder()
        .method(Method::POST)
        .uri("/login")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_LENGTH, "16000")
        .body(Body::from_stream(body))
        .unwrap();
    let peer: SocketAddr = PEER.parse().unwrap();
    let started = tokio::time::Instant::now();
    let response = router(f.state.clone())
        .layer(Extension(ConnectInfo(peer)))
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(started.elapsed(), ro_login::config::REQUEST_TIMEOUT);
    assert_eq!(response.status(), StatusCode::REQUEST_TIMEOUT);
    assert_eq!(response.headers().get(header::CONNECTION).unwrap(), "close");
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap(),
        json!({"type": "error", "message": facts::HTTP_REFUSAL_BAD_REQUEST})
    );
}
