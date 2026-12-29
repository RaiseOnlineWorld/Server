//! Login, characters and servers: auto registration, the refusals with the official envelope, the
//! session the characters need, the server list, and the shapes of check and pre-login.

use super::*;

// ---------------------------------------------------------------------------------------------
// Tests

// covers: http:login
#[tokio::test]
async fn unknown_name_with_auto_register_creates_account_and_logs_in() {
    let f = fixture(auto_register(true));
    assert!(f.accounts.find_by_login("NewUser").await.unwrap().is_none());

    let answer = f.login("NewUser", "s3cret-pw").await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(
        answer.content_type.as_deref(),
        Some(facts::HTTP_RESPONSE_CONTENT_TYPE)
    );
    let HttpBody::LoginResponse(r) = answer.decoded("/login") else {
        panic!("not a LoginResponse");
    };
    let account = f.account("NewUser").await;
    assert!(account.password_hash.as_str().starts_with("$argon2id$"));
    assert!(!account.password_hash.as_str().contains("s3cret-pw"));
    assert_eq!(
        account.last_login_at.map(|t| t.as_millisecond()),
        Some(START_MILLIS)
    );

    assert_eq!(r.outcome, "success");
    assert_eq!(r.redirect, "authorized");
    assert_eq!(r.message, "Giriş başarılı.");
    assert_eq!(i64::from(r.user_id), account.id.0);
    assert_eq!(r.account_name, "NewUser");
    assert_eq!(r.nation, 0);
    // The session key is World's.
    assert_eq!(f.world.opened.lock().unwrap().len(), 1);
    assert_eq!(r.session_key, f.world.opened.lock().unwrap()[0].as_str());
    // token2/token3: two distinct random 32-hex strings.
    for t in [&r.token2, &r.token3] {
        assert_eq!(t.len(), 32);
        assert!(t.bytes().all(|b| b.is_ascii_hexdigit()));
    }
    assert_ne!(r.token2, r.token3);
    // The session token carries the session.
    let claims: SessionTokenClaims = f.state.token_keys().verify(&r.token, now_s()).unwrap();
    assert_eq!(i64::from(claims.user_id), account.id.0);
    assert_eq!(claims.session_key, r.session_key);
    assert_eq!(
        claims.exp - claims.iat,
        i64::try_from(SESSION_TTL_S).unwrap()
    );

    // The created account logs in with its password, and only with it.
    let again = f.login("newuser", "s3cret-pw").await;
    assert!(matches!(
        again.decoded("/login"),
        HttpBody::LoginResponse(_)
    ));
    f.login("NewUser", "wrong")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CREDENTIALS);
    // The second login of the account ended its first session at World.
    assert_eq!(f.world.sessions.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn unknown_name_without_auto_register_is_refused() {
    for settings in [auto_register(false), MemServerSettings::new()] {
        let f = fixture(settings);
        f.login("Nobody", "pw-pw-pw")
            .await
            .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CREDENTIALS);
        assert!(f.accounts.find_by_login("Nobody").await.unwrap().is_none());
        assert!(f.world.opened.lock().unwrap().is_empty());
    }
    // An unreadable setting is not "on" either.
    let f = fixture(MemServerSettings::new().with("auto_register", "ture"));
    f.login("Nobody", "pw-pw-pw")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CREDENTIALS);
    assert!(f.accounts.find_by_login("Nobody").await.unwrap().is_none());
}

#[tokio::test]
async fn wrong_password_is_refused_with_the_official_envelope() {
    let f = fixture(auto_register(true));
    f.token("Ali", "right-pw").await;

    let answer = f.login("Ali", "wrong-pw").await;
    answer.assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CREDENTIALS);
    assert!(matches!(
        answer.decoded("/login"),
        HttpBody::ErrorEnvelope(_)
    ));
    // Names outside the login-name rule never reach the repository.
    f.login("a b", "right-pw")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CREDENTIALS);

    // The ticket: empty (the official refusal), of another name, forged, expired.
    let refuse = |ticket: String, user: &'static str| {
        let body = Fixture::login_body(user, "right-pw", &ticket);
        let f = &f;
        async move { f.post("/login", None, body).await }
    };
    refuse(String::new(), "Ali")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TICKET_INVALID);
    let kaan_ticket = f.pre_login("Kaan").await;
    refuse(kaan_ticket, "Ali")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TICKET_INVALID);
    let forged = jwt::sign(
        &PreLoginTicketClaims {
            username: "Ali".to_owned(),
            ip: PEER.to_owned(),
            exp: now_s() + 50,
            iat: now_s(),
        },
        b"not the server's key",
    )
    .unwrap();
    refuse(forged, "Ali")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TICKET_INVALID);
    // The official ticket lives 50 s (exp - iat): refused at 50 s, accepted at 49 s.
    let old = f.pre_login("Ali").await;
    f.clock.advance(Duration::from_secs(50));
    refuse(old, "Ali")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_TICKET_INVALID);
    let ticket = f.pre_login("ali").await;
    f.clock.advance(Duration::from_secs(49));
    let ok = refuse(ticket, "Ali").await;
    assert!(matches!(ok.decoded("/login"), HttpBody::LoginResponse(_)));
}

// covers: http:characters http:logout
#[tokio::test]
async fn characters_requires_a_valid_session() {
    let f = fixture(auto_register(true));
    let token = f.token("Ali", "pw-ali").await;
    let ali = f.account("Ali").await;
    let hero = f.character(ali.id, "Hero_1").await;
    let body = json!({"serverId": SERVER_ID});

    // No token, garbage, and a well-signed token of a session World does not know.
    f.post("/characters", None, body.clone())
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    f.post("/characters", Some("garbage"), body.clone())
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    let forged = session_token(&f, ali.id, UNKNOWN_SESSION_KEY);
    f.post("/characters", Some(&forged), body.clone())
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    // A live session's key with another account id in the token.
    let mut claims: SessionTokenClaims = f.state.token_keys().verify(&token, now_s()).unwrap();
    claims.user_id += 1;
    let other = f.state.token_keys().sign(&claims).unwrap();
    f.post("/characters", Some(&other), body.clone())
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);

    // The valid session sees its character, by POST and by GET.
    let answer = f.post("/characters", Some(&token), body.clone()).await;
    assert_eq!(answer.status, StatusCode::OK);
    let HttpBody::CharactersResponse(list) = answer.decoded("/characters") else {
        panic!("not a CharactersResponse");
    };
    assert_eq!(list.outcome, "success");
    assert_eq!(list.nation, 1);
    assert_eq!(list.characters.len(), 1, "vacuum guard");
    let c = &list.characters[0];
    assert_eq!(i64::from(c.character_id), hero.0);
    assert_eq!(i64::from(c.user_id), ali.id.0);
    assert_eq!(c.name, "Hero_1");
    assert_eq!((c.player_class, c.nation, c.race, c.level), (101, 1, 12, 1));
    assert_eq!(c.zone, DORION);
    assert_eq!(c.zone_name, "Dorion 1");
    assert_eq!(c.clan_id, -1);
    assert!(c.equipped_items.is_empty());
    assert_eq!((c.hair_rgb, c.eye_rgb, c.eye_lash_rgb), (-4, 5, 9));
    assert_eq!(c.head_tattoo_image_index, 255);
    // Catalog `CharacterListEntry.MorfArray`: 123 bytes = 246 characters (official responses).
    assert_eq!(MORPH_ARRAY_LEN, 123);
    assert_eq!(c.morph_hex.len(), MORPH_ARRAY_LEN * 2);
    assert!(c.morph_hex.starts_with("000102030405"));
    assert_eq!(c.morph_hex, c.morph_hex.to_uppercase());
    let ticket: CharacterTicketClaims = f.state.token_keys().verify(&c.ticket, now_s()).unwrap();
    assert_eq!(i64::from(ticket.character_id), hero.0);
    assert_eq!(ticket.server_id, SERVER_ID);
    assert_eq!(ticket.session_key, claims.session_key);

    let get = f
        .send(
            Method::GET,
            "/characters",
            Some(&token),
            Body::empty(),
            PEER.parse().unwrap(),
        )
        .await;
    assert_eq!(get.json()["results"].as_array().unwrap().len(), 1);
    // The serverId may come as a decimal string; another server is refused.
    let as_string = f
        .post("/characters", Some(&token), json!({"serverId": "1"}))
        .await;
    assert_eq!(as_string.status, StatusCode::OK);
    f.post("/characters", Some(&token), json!({"serverId": 2}))
        .await
        .assert_refusal(StatusCode::BAD_REQUEST, facts::HTTP_REFUSAL_BAD_REQUEST);

    // An account without characters: empty list, nation 0.
    let kaan = f.token("Kaan", "pw-kaan").await;
    let empty = f
        .post("/characters", Some(&kaan), body.clone())
        .await
        .json();
    assert_eq!(empty["results"], json!([]));
    assert_eq!(empty["nation"], 0);

    // After logout the token is dead.
    let answer = f.post("/logout", Some(&token), json!({})).await;
    assert_eq!(
        answer.json(),
        json!({"type": "success", "message": "Logged out"})
    );
    f.post("/characters", Some(&token), body.clone())
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);

    // A token past its lifetime is dead even while World still knows the session.
    let fresh = f.token("Ali", "pw-ali").await;
    f.clock.advance(Duration::from_secs(SESSION_TTL_S));
    f.post("/characters", Some(&fresh), body)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
}

// covers: http:servers
#[tokio::test]
async fn servers_lists_one_server_with_the_configured_id_and_name() {
    let f = fixture(auto_register(true));
    f.post("/servers", None, json!({}))
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    let token = f.token("Ali", "pw-ali").await;
    let expected = json!({
        "type": "success",
        "results": [{"ID": SERVER_ID, "High": 3, "Name": SERVER_NAME}]
    });
    let post = f.post("/servers", Some(&token), json!({})).await;
    assert_eq!(post.status, StatusCode::OK);
    assert_eq!(post.json(), expected);
    assert!(matches!(
        post.decoded("/servers"),
        HttpBody::ServersResponse(_)
    ));
    let get = f
        .send(
            Method::GET,
            "/servers",
            Some(&token),
            Body::empty(),
            PEER.parse().unwrap(),
        )
        .await;
    assert_eq!(get.json(), expected);
}

// covers: http:servers
#[tokio::test]
async fn servers_lists_every_open_game_server_in_order() {
    // K116: the open rows of game.game_server, in their sort order; the own server (id 1) need
    // not be first, and /characters still takes only the own id.
    let cfg = LoginConfig {
        servers: vec![
            ListedServer {
                id: 7,
                name: "Second".to_owned(),
            },
            ListedServer {
                id: SERVER_ID,
                name: SERVER_NAME.to_owned(),
            },
        ],
        ..config()
    };
    let f = fixture_configured(&cfg, auto_register(true), |accounts| accounts);
    let token = f.token("Ali", "pw-ali").await;
    let post = f.post("/servers", Some(&token), json!({})).await;
    assert_eq!(post.status, StatusCode::OK);
    assert_eq!(
        post.json(),
        json!({
            "type": "success",
            "results": [
                {"ID": 7, "High": 3, "Name": "Second"},
                {"ID": SERVER_ID, "High": 3, "Name": SERVER_NAME}
            ]
        })
    );
    // No open server: an empty list, still a success.
    let none = LoginConfig {
        servers: vec![],
        ..config()
    };
    let f = fixture_configured(&none, auto_register(true), |accounts| accounts);
    let token = f.token("Ali", "pw-ali").await;
    let post = f.post("/servers", Some(&token), json!({})).await;
    assert_eq!(post.json(), json!({"type": "success", "results": []}));
}

// covers: http:check http:pre_login
#[tokio::test]
async fn check_and_pre_login_answer_the_cataloged_shapes() {
    let f = fixture(auto_register(true));
    let check = f
        .send(
            Method::GET,
            "/check",
            None,
            Body::empty(),
            PEER.parse().unwrap(),
        )
        .await;
    assert_eq!(check.status, StatusCode::OK);
    assert_eq!(check.json(), json!({}));
    // The secret is not verified (K91 item 12): any value gets a ticket.
    let answer = f
        .post(
            "/pre-login",
            None,
            json!({"secret": "x", "username": "Ali"}),
        )
        .await;
    let body = answer.json();
    assert_eq!(body["version"], json!(0.1));
    assert!(body["ticket"].as_str().is_some_and(|t| !t.is_empty()));
    assert_eq!(body.as_object().unwrap().len(), 2);
}

/// Phase 6 Task 19: a banned account reads why, and only who knows its password.
#[tokio::test]
async fn a_banned_account_is_refused_with_its_own_text() {
    let f = fixture(auto_register(true));
    f.token("Ali", "right-pw").await;
    f.world.punished.store(true, Ordering::SeqCst);
    f.login("Ali", "right-pw")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_PUNISHED);
    f.login("Ali", "wrong-pw")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CREDENTIALS);
    assert_eq!(f.world.opened.lock().unwrap().len(), 1, "no new session");
}

/// K391 (2), K392: a clan nation change pauses the logins of every member account (10 minutes, official forum guide):
/// the right password is refused with our text until the pause ends, and no session opens meanwhile.
#[tokio::test]
async fn a_paused_account_cannot_log_in_until_its_pause_ends() {
    let f = fixture(auto_register(true));
    f.token("Mover", "right-pw").await;
    let opened = f.world.opened.lock().unwrap().len();
    let account = f.account("Mover").await;
    let now = jiff::Timestamp::from_millisecond(START_MILLIS).unwrap();
    let until = now + jiff::SignedDuration::from_mins(10);
    assert!(f.accounts.pause_login(account.id, until));
    f.login("Mover", "right-pw")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_LOGIN_PAUSED);
    // A wrong password learns nothing of the pause.
    f.login("Mover", "wrong")
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CREDENTIALS);
    assert_eq!(f.world.opened.lock().unwrap().len(), opened);
    f.clock.advance(std::time::Duration::from_secs(10 * 60));
    f.token("Mover", "right-pw").await;
    assert_eq!(f.world.opened.lock().unwrap().len(), opened + 1);
}
