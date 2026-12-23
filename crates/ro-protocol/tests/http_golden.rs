//! Login HTTP API bodies (R-PROTO-8, R-TEST-3): every official body of the sanitized fixture
//! `tests/golden/2026-12-04/http.jsonl` decodes with `decode_http_body` and re-serializes to the
//! same JSON value, key for key. No tolerance: a difference is fixed in the catalog, never in the
//! fixture. Malformed request bodies are errors, never panics.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ro_pcap::{assert_non_vacuous, load_fixture};
use ro_protocol::Dir;
use ro_protocol::http::{
    ENDPOINTS, Endpoint, HttpBody, HttpDecodeError, LoginRequest, Method, decode_http_body,
    decode_http_json,
};
use serde_json::{Value, json};

fn field<'a>(record: &'a Value, name: &str) -> &'a str {
    record[name]
        .as_str()
        .unwrap_or_else(|| panic!("record has no string `{name}`: {record}"))
}

fn dir(text: &str) -> Dir {
    match text {
        "c2s" => Dir::C2S,
        "s2c" => Dir::S2C,
        other => panic!("unknown direction {other}"),
    }
}

#[test]
fn every_official_http_body_deserializes_and_reserializes_key_equal() {
    let fx = load_fixture("2026-12-04", "http");
    let mut ok = 0;
    for r in &fx.records {
        let source = field(r, "source_ref");
        let v: Value = serde_json::from_str(field(r, "body")).unwrap();
        let typed = decode_http_body(field(r, "route"), dir(field(r, "dir")), &v)
            .unwrap_or_else(|e| panic!("{source}: {e}"));
        assert_eq!(serde_json::to_value(&typed).unwrap(), v, "{source}");
        // The method of the record is one the endpoint answers.
        let method = match field(r, "method") {
            "GET" => Method::Get,
            "POST" => Method::Post,
            other => panic!("{source}: method {other}"),
        };
        assert!(
            ENDPOINTS.contains(&(method, field(r, "route"))),
            "{source}: no route {method:?} {}",
            field(r, "route")
        );
        ok += 1;
    }
    assert_non_vacuous(ok, &fx);
}

#[test]
fn every_endpoint_of_the_brief_is_routed() {
    let want = [
        (Method::Get, "/check"),
        (Method::Post, "/pre-login"),
        (Method::Post, "/login"),
        (Method::Get, "/servers"),
        (Method::Post, "/servers"),
        (Method::Get, "/characters"),
        (Method::Post, "/characters"),
        (Method::Post, "/create-character"),
        (Method::Post, "/select-character"),
        (Method::Post, "/logout"),
    ];
    for route in want {
        assert!(ENDPOINTS.contains(&route), "{route:?}");
    }
    assert_eq!(ENDPOINTS.len(), want.len());
    assert_eq!(
        Endpoint::from_path("/select-character"),
        Some(Endpoint::SelectCharacter)
    );
}

#[test]
fn malformed_login_body_is_an_error_not_a_panic() {
    let mismatch = Err(HttpDecodeError::Mismatch {
        body: "LoginRequest",
    });
    let valid =
        json!({"username": "a", "password": "b", "ticket": "", "mac": "c", "motherboard": "d"});
    assert!(matches!(
        decode_http_body("/login", Dir::C2S, &valid),
        Ok(HttpBody::LoginRequest(_))
    ));
    let mut wrong_type = valid.clone();
    wrong_type["username"] = json!(5);
    let mut missing = valid.clone();
    missing.as_object_mut().unwrap().remove("password");
    let mut huge = valid.clone();
    huge["username"] = json!("x".repeat(1 << 20));
    let mut null = valid.clone();
    null["ticket"] = Value::Null;
    for body in [
        wrong_type,
        missing,
        huge,
        null,
        json!([]),
        json!("login"),
        json!(null),
    ] {
        assert_eq!(decode_http_body("/login", Dir::C2S, &body), mismatch);
    }
    for bytes in [
        &b""[..],
        b"{",
        b"\xff\xfe",
        b"{\"username\":\"a\"",
        b"[[[[[[[[[[",
    ] {
        assert_eq!(
            decode_http_json("/login", Dir::C2S, bytes),
            Err(HttpDecodeError::NotJson)
        );
    }
    // Nesting beyond serde_json's recursion limit is refused, not a stack overflow.
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    assert_eq!(
        decode_http_json("/login", Dir::C2S, deep.as_bytes()),
        Err(HttpDecodeError::NotJson)
    );
    // A decode error does not carry the value it refused (R-SEC-1).
    let secret = json!({"username": "a", "password": 12_345_678, "ticket": "", "mac": "c", "motherboard": "d"});
    let error = decode_http_body("/login", Dir::C2S, &secret).unwrap_err();
    assert!(!format!("{error} {error:?}").contains("12345678"));
}

#[test]
fn a_request_ignores_keys_it_does_not_code() {
    // `selectchacter` (meaning open, not coded) is accepted and dropped.
    let body = json!({"serverId": 1, "selectchacter": 1});
    let typed = decode_http_body("/characters", Dir::C2S, &body).unwrap();
    assert_eq!(
        serde_json::to_value(&typed).unwrap(),
        json!({"serverId": 1})
    );
    let typed: LoginRequest = serde_json::from_value(
        json!({"username": "a", "password": "b", "ticket": "", "mac": "c", "motherboard": "d", "x": 1}),
    )
    .unwrap();
    assert_eq!(typed.user_name, "a");
}

#[test]
fn a_response_with_a_key_the_catalog_does_not_know_is_refused() {
    let body = json!({"ticket": "t", "version": 0.1, "extra": true});
    assert_eq!(
        decode_http_body("/pre-login", Dir::S2C, &body),
        Err(HttpDecodeError::Mismatch {
            body: "PreLoginResponse"
        })
    );
    let refusal = json!({"type": "error", "message": "m"});
    assert!(matches!(
        decode_http_body("/pre-login", Dir::S2C, &refusal),
        Ok(HttpBody::ErrorEnvelope(_))
    ));
}

#[test]
fn bodiless_directions_and_unknown_paths_are_errors() {
    assert_eq!(
        decode_http_body("/check", Dir::C2S, &json!({})),
        Err(HttpDecodeError::NoBody {
            endpoint: Endpoint::Check,
            dir: Dir::C2S
        })
    );
    assert_eq!(
        decode_http_body("/login.php", Dir::C2S, &json!({})),
        Err(HttpDecodeError::UnknownPath)
    );
}

/// Bodies without a complete official sample in the fixture (the /characters response is cut in
/// the logs, /create-character and /logout were never recorded): hand-written values in the
/// catalog shape round-trip key for key (R-PROTO-8).
#[test]
fn bodies_without_an_official_sample_round_trip() {
    let entry = json!({
        "id": 11, "user_id": 7, "name": "Hero", "class": 112, "nation": 1, "Race": 13,
        "level": 82, "Zone": 6000, "SkinColorIndex": 1, "EyeIndex": 5, "Loyalty": 500,
        "HairIndex": 4, "HairRgb": -16_777_216, "LipKenar": 16_777_215, "LipOrta": 16_777_215,
        "EyeShadow": 19_538_455, "EyeLashRgb": 21_558_491, "MorfArray": "00FE",
        "TattoImageIdxHead": 0, "TattoColor": 0, "EyeRgb": 0, "MaskScalar": 10,
        "FadeDistance": 100, "Clan": -1, "ZoneName": "Dorion 1",
        "items": [{"itemNum": 330_150_025, "slotNumber": 9}], "token": "t.t.t"
    });
    let cases = [
        ("/characters", Dir::C2S, json!({"serverId": 4})),
        ("/characters", Dir::C2S, json!({"serverId": "4"})),
        (
            "/characters",
            Dir::S2C,
            json!({"type": "success", "nation": 1, "results": [entry]}),
        ),
        (
            "/characters",
            Dir::S2C,
            json!({"type": "success", "nation": 0, "results": []}),
        ),
        (
            "/create-character",
            Dir::C2S,
            json!({
                "name": "Hero", "serverId": 1, "nation": 1, "classid": 0, "Race": 1,
                "SkinColorIndex": 0, "EyeIndex": 7, "HairIndex": 5, "HairRgb": -1, "LipKenar": 2,
                "LipOrta": 3, "EyeShadow": 4, "EyeLash": 5, "EyeRgb": 6, "TattoColor": 7,
                "MorfArray": "00", "TattoImageIdxHead": 0, "MaskScalar": 10, "FadeDistance": 0
            }),
        ),
        (
            "/create-character",
            Dir::S2C,
            json!({"type": "success", "message": "m"}),
        ),
        ("/select-character", Dir::C2S, json!({"ticket": "t.t.t"})),
        ("/servers", Dir::C2S, json!({})),
        ("/logout", Dir::C2S, json!({})),
        (
            "/logout",
            Dir::S2C,
            json!({"type": "success", "message": "m"}),
        ),
        ("/check", Dir::S2C, json!({})),
    ];
    for (path, dir, body) in cases {
        let typed = decode_http_body(path, dir, &body).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(serde_json::to_value(&typed).unwrap(), body, "{path} {dir}");
    }
}

/// R-PROTO-8 for the other request bodies: wrong types, missing keys, strings over their bound
/// and non-objects are errors naming the object, never panics.
#[test]
fn malformed_request_bodies_are_errors_not_panics() {
    let long = |n: usize| json!("x".repeat(n));
    let create = json!({
        "name": "Hero", "serverId": 1, "nation": 1, "classid": 0, "Race": 1,
        "SkinColorIndex": 0, "EyeIndex": 7, "HairIndex": 5, "HairRgb": -1, "LipKenar": 2,
        "LipOrta": 3, "EyeShadow": 4, "EyeLash": 5, "EyeRgb": 6, "TattoColor": 7,
        "MorfArray": "00", "TattoImageIdxHead": 0, "MaskScalar": 10, "FadeDistance": 0
    });
    let with = |base: &Value, key: &str, value: Value| {
        let mut body = base.clone();
        body[key] = value;
        body
    };
    let without = |base: &Value, key: &str| {
        let mut body = base.clone();
        body.as_object_mut().unwrap().remove(key);
        body
    };
    let pre = json!({"secret": "s", "username": "u"});
    let characters = json!({"serverId": 1});
    let select = json!({"ticket": "t"});
    let cases: Vec<(&str, &str, Value)> = vec![
        (
            "/pre-login",
            "PreLoginRequest",
            with(&pre, "secret", json!(1)),
        ),
        ("/pre-login", "PreLoginRequest", without(&pre, "username")),
        (
            "/pre-login",
            "PreLoginRequest",
            with(&pre, "username", long(65)),
        ),
        (
            "/pre-login",
            "PreLoginRequest",
            with(&pre, "secret", long(1 << 20)),
        ),
        (
            "/characters",
            "CharactersRequest",
            without(&characters, "serverId"),
        ),
        (
            "/characters",
            "CharactersRequest",
            with(&characters, "serverId", long(33)),
        ),
        (
            "/characters",
            "CharactersRequest",
            with(&characters, "serverId", json!([1])),
        ),
        (
            "/characters",
            "CharactersRequest",
            with(&characters, "serverId", json!(true)),
        ),
        (
            "/create-character",
            "CreateCharacterRequest",
            without(&create, "Race"),
        ),
        (
            "/create-character",
            "CreateCharacterRequest",
            with(&create, "name", long(81)),
        ),
        (
            "/create-character",
            "CreateCharacterRequest",
            with(&create, "MorfArray", long(513)),
        ),
        (
            "/create-character",
            "CreateCharacterRequest",
            with(&create, "Race", json!("1")),
        ),
        (
            "/create-character",
            "CreateCharacterRequest",
            with(&create, "HairRgb", json!(4_294_967_296_i64)),
        ),
        (
            "/create-character",
            "CreateCharacterRequest",
            with(&create, "classid", json!({})),
        ),
        (
            "/select-character",
            "SelectCharacterRequest",
            without(&select, "ticket"),
        ),
        (
            "/select-character",
            "SelectCharacterRequest",
            with(&select, "ticket", long(2049)),
        ),
        (
            "/select-character",
            "SelectCharacterRequest",
            with(&select, "ticket", Value::Null),
        ),
    ];
    for (path, body_name, body) in &cases {
        assert_eq!(
            decode_http_body(path, Dir::C2S, body),
            Err(HttpDecodeError::Mismatch { body: body_name }),
            "{path}"
        );
    }
    for (path, valid) in [
        ("/pre-login", &pre),
        ("/characters", &characters),
        ("/create-character", &create),
        ("/select-character", &select),
    ] {
        assert!(decode_http_body(path, Dir::C2S, valid).is_ok(), "{path}");
        for not_an_object in [json!([]), json!("x"), json!(1), Value::Null] {
            assert!(
                decode_http_body(path, Dir::C2S, &not_an_object).is_err(),
                "{path}"
            );
        }
    }
}
