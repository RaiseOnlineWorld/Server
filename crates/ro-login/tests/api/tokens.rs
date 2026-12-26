//! The logs and the tokens: the password never logged, the LAN claim, the token keys from the drawn
//! secret, the kinds of token per endpoint, the official claim sets and the login report.

use super::*;

#[derive(Clone, Default)]
pub(super) struct Captured(pub(super) Arc<Mutex<Vec<u8>>>);

impl io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn password_never_appears_in_logs() {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    const PASSWORD: &str = "Pa55-w0rd-unique";
    const EMAIL: &str = "ali.unique@example.com";
    let f = fixture(auto_register(true));
    // an account with an e-mail address: the session token carries it (K123)
    let stored = stored_account(&f.accounts, "Ali", PASSWORD).await;
    assert!(f.accounts.set_email(stored.id, Some(EMAIL.to_owned())));
    let ticket = f.pre_login("Ali").await;
    let answer = f
        .post(
            "/login",
            None,
            Fixture::login_body("Ali", PASSWORD, &ticket),
        )
        .await;
    let HttpBody::LoginResponse(r) = answer.decoded("/login") else {
        panic!("login refused");
    };
    f.login("Ali", "Wr0ng-unique-pw").await;
    let ali = f.account("Ali").await;
    f.character(ali.id, "Hero_1").await;
    let list = f
        .post(
            "/characters",
            Some(&r.token),
            json!({"serverId": SERVER_ID}),
        )
        .await
        .json();
    let character_ticket = list["results"][0]["token"].as_str().unwrap().to_owned();
    let keys = f.state.token_keys();
    let route = keys
        .verify::<CharacterTicketClaims>(&character_ticket, now_s())
        .unwrap()
        .world_route;
    let session_claims: SessionTokenClaims = keys.verify(&r.token, now_s()).unwrap();
    assert_eq!(
        session_claims.email, EMAIL,
        "vacuum guard: the claim carries it"
    );
    f.post(
        "/characters",
        Some("forged.token.value"),
        json!({"serverId": 1}),
    )
    .await;
    // A well-signed token whose session World does not know reaches the session check, which logs
    // the refusal without the key.
    let unknown = session_token(&f, ali.id, UNKNOWN_SESSION_KEY);
    f.post("/characters", Some(&unknown), json!({"serverId": 1}))
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    f.post("/logout", Some(&r.token), json!({})).await;

    let logs = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("login accepted"), "vacuum guard: {logs}");
    assert!(logs.contains("login refused"), "vacuum guard: {logs}");
    assert!(logs.contains("session refused"), "vacuum guard: {logs}");
    // the derived keys (K123), as hexadecimal and base64url
    let key_texts: Vec<String> = jwt::TokenKind::ALL
        .into_iter()
        .flat_map(|kind| {
            let key = keys.key(kind);
            [
                key.iter().map(|b| format!("{b:02x}")).collect::<String>(),
                URL_SAFE_NO_PAD.encode(key),
            ]
        })
        .collect();
    for text in &key_texts {
        assert!(!logs.contains(text.as_str()), "a token key reached the log");
    }
    for secret in [
        PASSWORD,
        "Wr0ng-unique-pw",
        &ticket,
        &r.token,
        &r.token2,
        &r.token3,
        &r.session_key,
        &character_ticket,
        &unknown,
        UNKNOWN_SESSION_KEY,
        facts::HTTP_JWT_SIGN_KEY,
        // personal data and the route of the token claims (K123)
        EMAIL,
        &session_claims.sub,
        &route,
    ] {
        assert!(!logs.contains(secret), "a secret reached the log");
    }
}

#[tokio::test]
async fn a_lan_client_gets_the_lan_public_ip_in_the_claim_and_its_own_address_in_the_ip_key() {
    // Task 42 rule for the `ip` claim; the `ip` key of /login stays the peer address (a registered
    // deviation: the official response's key equals the token's claim, docs/phase-2/guessed-values.md).
    let cfg = LoginConfig {
        lan_public_ip: Some("198.51.100.20".parse().unwrap()),
        ..config()
    };
    let f = fixture_seeded(&cfg, FIXTURE_SEED);
    let answer = f
        .login_as("Ali", "pw-ali", "192.168.1.104:50123".parse().unwrap())
        .await;
    let HttpBody::LoginResponse(r) = answer.decoded("/login") else {
        panic!("login refused");
    };
    let claims: SessionTokenClaims = f.state.token_keys().verify(&r.token, now_s()).unwrap();
    assert_eq!(claims.ip, "198.51.100.20:50123");
    assert_eq!(r.client_address, "192.168.1.104:50123");
}

#[tokio::test]
async fn the_token_keys_come_from_the_drawn_secret() {
    // K123: the keys derive from a secret the injected RNG draws, never from a constant. Two
    // processes (two seeds) refuse each other's tokens, and no key is that of an all-zero secret.
    let a = fixture(auto_register(true));
    let b = fixture_seeded(&config(), 20);
    let zero = jwt::TokenKeys::derive(&[0u8; jwt::TOKEN_SECRET_BYTES]).unwrap();
    for kind in jwt::TokenKind::ALL {
        let (ka, kb) = (
            a.state.token_keys().key(kind),
            b.state.token_keys().key(kind),
        );
        assert_ne!(ka, kb, "{kind:?}: another secret");
        assert_ne!(ka, zero.key(kind), "{kind:?}: not the zero secret");
    }
    let token = a.token("Ali", "pw-ali").await;
    assert!(
        b.state
            .token_keys()
            .verify::<SessionTokenClaims>(&token, now_s())
            .is_err()
    );
    b.post("/servers", Some(&token), json!({}))
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    // a ticket of another process is refused like a forged one
    let ticket = a.pre_login("Ali").await;
    b.post(
        "/login",
        None,
        Fixture::login_body("Ali", "pw-ali", &ticket),
    )
    .await
    .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TICKET_INVALID);
}

#[tokio::test]
async fn a_token_of_another_kind_is_refused_at_every_endpoint() {
    // K123 review: the call sites pick the key by the claims type; guard them end to end.
    let f = fixture(auto_register(true));
    let token = f.token("Ali", "pw-ali").await;
    let ali = f.account("Ali").await;
    f.character(ali.id, "Hero_1").await;
    let list = f
        .post("/characters", Some(&token), json!({"serverId": SERVER_ID}))
        .await
        .json();
    let character_ticket = list["results"][0]["token"].as_str().unwrap().to_owned();
    let pre_login = f.pre_login("Ali").await;
    // /login takes only a pre-login ticket. The session token fits the `ticket` bound (catalog
    // LoginRequest.ticket, max_len 512) and is refused by the key; the character ticket is longer
    // and refused by the bound before any key is tried.
    const TICKET_MAX_LEN: usize = 512;
    assert!(token.len() <= TICKET_MAX_LEN, "{}", token.len());
    assert!(
        character_ticket.len() > TICKET_MAX_LEN,
        "{}",
        character_ticket.len()
    );
    f.post("/login", None, Fixture::login_body("Ali", "pw-ali", &token))
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TICKET_INVALID);
    f.post(
        "/login",
        None,
        Fixture::login_body("Ali", "pw-ali", &character_ticket),
    )
    .await
    .assert_refusal(StatusCode::BAD_REQUEST, facts::HTTP_REFUSAL_BAD_REQUEST);
    // Pre-login claims signed with another kind's key are refused by the key.
    for kind in [jwt::TokenKind::Session, jwt::TokenKind::Character] {
        let other_key = jwt::sign(
            &PreLoginTicketClaims {
                username: "Ali".to_owned(),
                ip: PEER.to_owned(),
                exp: now_s() + 50,
                iat: now_s(),
            },
            f.state.token_keys().key(kind),
        )
        .unwrap();
        f.post(
            "/login",
            None,
            Fixture::login_body("Ali", "pw-ali", &other_key),
        )
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TICKET_INVALID);
    }
    // every authenticated request takes only a session token
    for wrong in [&character_ticket, &pre_login] {
        f.post("/characters", Some(wrong), json!({"serverId": SERVER_ID}))
            .await
            .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    }
    // vacuum guard: the right kinds pass
    let ok = f
        .post(
            "/login",
            None,
            Fixture::login_body("Ali", "pw-ali", &pre_login),
        )
        .await;
    let HttpBody::LoginResponse(again) = ok.decoded("/login") else {
        panic!("the pre-login ticket was refused");
    };
    // (the new login ended the first session; its token lists)
    let listed = f
        .post(
            "/characters",
            Some(&again.token),
            json!({"serverId": SERVER_ID}),
        )
        .await;
    assert_eq!(listed.json()["results"].as_array().unwrap().len(), 1);
}

// covers: http:login
#[tokio::test]
async fn session_token_claims_match_the_official_set() {
    let f = fixture(auto_register(true));
    f.token("Ali", "pw-ali").await;
    let ali = f.account("Ali").await;
    assert!(
        f.accounts
            .set_email(ali.id, Some("ali@example.com".to_owned()))
    );
    let answer = f
        .login_as("Ali", "pw-ali", "192.168.1.104:50123".parse().unwrap())
        .await;
    let HttpBody::LoginResponse(r) = answer.decoded("/login") else {
        panic!("login refused");
    };
    assert_eq!(claim_names(&r.token), SESSION_CLAIMS, "names and order");
    let parts: Vec<&str> = r.token.split('.').collect();
    let header: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
    assert_eq!(header, json!({"typ": "JWT", "alg": "HS256"}));
    // HS256 with this process's session key (K123): an independent HMAC gives the signature.
    let keys = f.state.token_keys();
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(keys.key(jwt::TokenKind::Session)).unwrap();
    mac.update(format!("{}.{}", parts[0], parts[1]).as_bytes());
    assert_eq!(
        URL_SAFE_NO_PAD.decode(parts[2]).unwrap(),
        mac.finalize().into_bytes().to_vec()
    );
    let payload: Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
    assert_eq!(
        payload,
        json!({
            "user_id": ali.id.0,
            "username": "Ali",
            "email": "ali@example.com",
            // no lan_public_ip configured: a LAN peer is written as itself
            "ip": "192.168.1.104:50123",
            "security": "",
            "motherboard": "01234567-89ab-cdef-0123-456789abcdef",
            "is_login": true,
            "mobile_login": 0,
            "session_key": r.session_key,
            "sub": ali.sub,
            "preferred_username": "Ali",
            "exp": now_s() + i64::try_from(SESSION_TTL_S).unwrap(),
            "iat": now_s(),
        })
    );
    // An account without an e-mail address: the claim is empty.
    let kaan = f.token("Kaan", "pw-kaan").await;
    let claims: SessionTokenClaims = keys.verify(&kaan, now_s()).unwrap();
    assert_eq!(claims.email, "");
    assert_ne!(claims.sub, ali.sub, "a subject per account");
}

// covers: http:characters
#[tokio::test]
async fn character_ticket_claims_match_the_official_set() {
    let f = fixture(auto_register(true));
    let token = f.token("Ali", "pw-ali").await;
    let ali = f.account("Ali").await;
    let hero = f.character(ali.id, "Hero_1").await;
    let list = |token: String| {
        let f = &f;
        async move {
            let answer = f
                .post("/characters", Some(&token), json!({"serverId": SERVER_ID}))
                .await;
            let HttpBody::CharactersResponse(list) = answer.decoded("/characters") else {
                panic!("not a CharactersResponse");
            };
            list.characters[0].ticket.clone()
        }
    };
    // The list comes a moment after the login (2 and 3 s in the official captures): the ticket is
    // stamped at the list.
    f.clock.advance(Duration::from_secs(3));
    let listed_at = now_s() + 3;
    let ticket = list(token.clone()).await;
    let expected: Vec<&str> = SESSION_CLAIMS
        .iter()
        .chain(CHARACTER_CLAIMS.iter())
        .copied()
        .collect();
    assert_eq!(claim_names(&ticket), expected, "names and order");
    let keys = f.state.token_keys();
    let session: SessionTokenClaims = keys.verify(&token, listed_at).unwrap();
    let claims: CharacterTicketClaims = keys.verify(&ticket, listed_at).unwrap();
    // the 11 session claims that are not times, unchanged
    let payload = |t: &str| -> Value {
        serde_json::from_slice(
            &URL_SAFE_NO_PAD
                .decode(t.split('.').nth(1).unwrap())
                .unwrap(),
        )
        .unwrap()
    };
    let (session_payload, ticket_payload) = (payload(&token), payload(&ticket));
    for name in SESSION_CLAIMS
        .iter()
        .filter(|n| !matches!(**n, "iat" | "exp"))
    {
        assert_eq!(ticket_payload[name], session_payload[name], "{name}");
    }
    // its own times: issued at the list, valid for the session lifetime
    let ttl = i64::try_from(SESSION_TTL_S).unwrap();
    assert_eq!(
        session.iat,
        now_s(),
        "vacuum guard: the session token is older"
    );
    assert_eq!(claims.iat, listed_at);
    assert_eq!(claims.exp, listed_at + ttl);
    assert_eq!(claims.session_key, session.session_key);
    assert_eq!(claims.clan_id, -1, "no clan (http.characters.no_clan)");
    assert_eq!(i64::from(claims.character_id), hero.0);
    assert_eq!(claims.level, 1);
    assert_eq!(claims.zone_id, DORION);
    assert_eq!(claims.server_id, SERVER_ID);
    assert_eq!(claims.world_route.len(), 64);
    assert!(
        claims
            .world_route
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "lower-case hexadecimal"
    );
    // The route is stored with the character's instance: the next list carries the same one.
    let again: CharacterTicketClaims = keys.verify(&list(token).await, listed_at).unwrap();
    assert_eq!(again.world_route, claims.world_route);
}

#[tokio::test]
async fn login_reports_the_build_last_version_and_the_peer_address() {
    let f = fixture(auto_register(true));
    for (peer, expected) in [
        ("203.0.113.7:54321", "203.0.113.7:54321"),
        // An IPv4 client on a dual-stack listener.
        ("[::ffff:198.51.100.9]:4000", "198.51.100.9:4000"),
    ] {
        let answer = f.login_as("Ali", "pw-ali", peer.parse().unwrap()).await;
        let HttpBody::LoginResponse(r) = answer.decoded("/login") else {
            panic!("login refused");
        };
        assert_eq!(r.client_address, expected);
        assert_eq!(i64::from(r.last_version), facts::HTTP_LOGIN_LAST_VERSION);
        assert_eq!(r.last_version, 6, "build 2026-12-04 layer");
    }
}

/// The secret of `/pre-login` is counted, not judged: a wrong one gets its ticket too, and the text of the
/// operator reaches no log (Phase 8 Task 20).
#[tokio::test]
async fn a_wrong_prelogin_secret_is_counted_and_refuses_nobody() {
    const MADE_UP: &str = "made-up-salt-unique";
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let cfg = LoginConfig {
        pre_login_salt: ro_login::PreLoginSalt::new(MADE_UP),
        ..config()
    };
    let f = fixture_configured(&cfg, auto_register(true), |accounts| accounts);
    stored_account(&f.accounts, "Ali", "pw-ali").await;
    // `pre_login` sends 32 zeros, which fit no salt, and expects a ticket.
    let ticket = f.pre_login("Ali").await;
    let answer = f
        .post(
            "/login",
            None,
            Fixture::login_body("Ali", "pw-ali", &ticket),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("pre-login ticket issued"), "vacuum guard");
    assert!(!log.contains(MADE_UP));
    assert!(!format!("{cfg:?}").contains(MADE_UP));
}

/// R-SEC-1: the operator's text of the `/pre-login` secret reaches no log, at any level, neither with a secret that
/// fits nor with one that does not; nor does the secret a client sends, which is a hash of the name and the text.
/// The text here is made up.
#[tokio::test]
async fn the_prelogin_salt_never_reaches_a_log() {
    use md5::{Digest, Md5};
    const MADE_UP: &str = "made-up-salt-for-the-log-test";
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let cfg = LoginConfig {
        pre_login_salt: ro_login::PreLoginSalt::new(MADE_UP),
        ..config()
    };
    let f = fixture_configured(&cfg, auto_register(true), |accounts| accounts);
    let fitting: String = Md5::new()
        .chain_update("Ali".as_bytes())
        .chain_update(MADE_UP.as_bytes())
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let wrong = "f".repeat(32);
    for secret in [fitting.as_str(), wrong.as_str()] {
        let answer = f
            .send(
                Method::POST,
                "/pre-login",
                None,
                serde_json::to_vec(&json!({"secret": secret, "username": "Ali"})).unwrap(),
                PEER.parse().unwrap(),
            )
            .await;
        assert_eq!(answer.status, StatusCode::OK, "neither is refused");
    }
    let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert_eq!(
        log.matches("pre-login ticket issued").count(),
        2,
        "vacuum guard: {log}"
    );
    assert!(!log.contains(MADE_UP));
    assert!(!log.contains(&fitting));
    assert!(!format!("{cfg:?}").contains(MADE_UP));
    assert!(!format!("{:?}", cfg.pre_login_salt).contains(MADE_UP));
}
