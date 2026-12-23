//! The pre-login ticket: its header, claims and lifetime, its IP for a peer and for a LAN peer, and the
//! envelope of malformed and oversized bodies.

use super::*;

/// The header and the claims of `ticket` as the JSON text that was signed.
fn ticket_parts(ticket: &str) -> (String, String) {
    let parts: Vec<&str> = ticket.split('.').collect();
    assert_eq!(parts.len(), 3, "a JWT has three parts");
    let text = |part: &str| String::from_utf8(URL_SAFE_NO_PAD.decode(part).unwrap()).unwrap();
    (text(parts[0]), text(parts[1]))
}

/// The `ip` claim of `ticket`.
fn ticket_ip(ticket: &str) -> String {
    let (_, payload) = ticket_parts(ticket);
    let claims: Value = serde_json::from_str(&payload).unwrap();
    claims["ip"].as_str().unwrap().to_owned()
}

// covers: http:pre_login
#[tokio::test]
async fn pre_login_ticket_has_the_official_header_claims_and_lifetime() {
    // Official pre-login tickets (prototype logs/server_fullproxy2.log:128,
    // server_fullproxy3.log:128): header {"typ":"JWT","alg":"HS256"}, claims username, ip, exp, iat
    // in this order, exp - iat = 50.
    let f = fixture(auto_register(true));
    let iat = now_s();
    let ticket = f.pre_login("Ali").await;
    let (header, payload) = ticket_parts(&ticket);
    assert_eq!(header, r#"{"typ":"JWT","alg":"HS256"}"#);
    let exp = iat + 50;
    assert_eq!(
        payload,
        format!(r#"{{"username":"Ali","ip":"{PEER}","exp":{exp},"iat":{iat}}}"#)
    );
}

// covers: http:pre_login
#[tokio::test]
async fn pre_login_ticket_ip_is_the_peer_address_without_lan_public_ip() {
    let f = fixture(auto_register(true));
    for (peer, expected) in [
        (PEER, PEER),
        ("192.168.1.104:50123", "192.168.1.104:50123"),
        ("127.0.0.1:9", "127.0.0.1:9"),
        ("[::ffff:203.0.113.7]:4000", "203.0.113.7:4000"),
    ] {
        let ticket = f.pre_login_from("Ali", peer.parse().unwrap()).await;
        assert_eq!(ticket_ip(&ticket), expected, "{peer}");
    }
}

// covers: http:pre_login http:login
#[tokio::test]
async fn pre_login_ticket_ip_is_the_lan_public_ip_for_a_lan_peer() {
    // A documentation address (RFC 5737) standing for the LAN's public address.
    const LAN_PUBLIC: &str = "198.51.100.20";
    let cfg = LoginConfig {
        lan_public_ip: Some(LAN_PUBLIC.parse().unwrap()),
        ..config()
    };
    let f = fixture_configured(&cfg, auto_register(true), |accounts| accounts);
    for (peer, expected) in [
        ("192.168.1.104:50123", "198.51.100.20:50123"),
        ("10.0.0.5:4000", "198.51.100.20:4000"),
        ("127.0.0.1:9", "198.51.100.20:9"),
        ("[::ffff:192.168.1.5]:8", "198.51.100.20:8"),
        (PEER, PEER),
    ] {
        let ticket = f.pre_login_from("Ali", peer.parse().unwrap()).await;
        assert_eq!(ticket_ip(&ticket), expected, "{peer}");
    }
    // /login takes the ticket and does not compare its `ip` with the address it comes from.
    let peer: SocketAddr = "192.168.1.104:50123".parse().unwrap();
    let ticket = f.pre_login_from("Ali", peer).await;
    let answer = f
        .send(
            Method::POST,
            "/login",
            None,
            serde_json::to_vec(&Fixture::login_body("Ali", "pw-ali", &ticket)).unwrap(),
            peer,
        )
        .await;
    match answer.decoded("/login") {
        HttpBody::LoginResponse(r) => assert_eq!(r.client_address, "192.168.1.104:50123"),
        other => panic!("expected a LoginResponse, got {other:?}"),
    }
}

#[tokio::test]
async fn malformed_and_oversized_bodies_return_4xx_envelope() {
    let f = fixture(auto_register(true));
    let peer: SocketAddr = PEER.parse().unwrap();
    // Not UTF-8, not JSON.
    for bytes in [vec![0xff, 0xfe, 0x00, 0x80], b"{\"username\":".to_vec()] {
        f.send(Method::POST, "/login", None, bytes, peer)
            .await
            .assert_refusal(StatusCode::BAD_REQUEST, facts::HTTP_REFUSAL_BAD_REQUEST);
    }
    // Numbers where strings belong, a missing key, a string over its bound.
    let ticket = f.pre_login("Ali").await;
    let mut numbers = Fixture::login_body("Ali", "pw", &ticket);
    numbers["username"] = json!(12345);
    let mut missing = Fixture::login_body("Ali", "pw", &ticket);
    missing.as_object_mut().unwrap().remove("password");
    let long = Fixture::login_body(&"a".repeat(65), "pw", &ticket);
    for body in [numbers, missing, long] {
        f.post("/login", None, body)
            .await
            .assert_refusal(StatusCode::BAD_REQUEST, facts::HTTP_REFUSAL_BAD_REQUEST);
    }
    f.post("/pre-login", None, json!({"secret": 1, "username": "Ali"}))
        .await
        .assert_refusal(StatusCode::BAD_REQUEST, facts::HTTP_REFUSAL_BAD_REQUEST);
    // 1 MB is refused before it is parsed.
    let mut huge = br#"{"username":""#.to_vec();
    huge.extend(std::iter::repeat_n(b'a', 1024 * 1024));
    huge.extend(br#""}"#);
    f.send(Method::POST, "/login", None, huge, peer)
        .await
        .assert_refusal(
            StatusCode::PAYLOAD_TOO_LARGE,
            facts::HTTP_REFUSAL_BAD_REQUEST,
        );
    // An unknown path and a method the endpoint does not answer.
    f.post("/no-such-route", None, json!({}))
        .await
        .assert_refusal(StatusCode::NOT_FOUND, facts::HTTP_REFUSAL_NOT_FOUND);
    f.send(Method::GET, "/login", None, Body::empty(), peer)
        .await
        .assert_refusal(
            StatusCode::METHOD_NOT_ALLOWED,
            facts::HTTP_REFUSAL_NOT_FOUND,
        );
    // An oversized Authorization header is not checked.
    let token = f.token("Ali", "pw-ali").await;
    let long_token = format!("{token}{}", "a".repeat(8 * 1024));
    f.post("/servers", Some(&long_token), json!({}))
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
}
