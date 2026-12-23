//! The generated login HTTP API module of the mini catalog.
#![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

use ro_protocol::Dir;
use ro_protocol::http::{
    ENDPOINTS, Endpoint, HttpBody, HttpDecodeError, LoginRequest, Method, StringOrNumber,
    decode_http_body, decode_http_json,
};
use serde_json::json;

#[test]
fn routes_and_paths() {
    assert_eq!(
        ENDPOINTS,
        &[(Method::Get, "/check"), (Method::Post, "/login")]
    );
    assert_eq!(Endpoint::from_path("/login"), Some(Endpoint::Login));
    assert_eq!(Endpoint::from_path("/login/"), None);
    assert_eq!(Endpoint::Check.methods(), &[Method::Get]);
    assert_eq!(Endpoint::Login.path(), "/login");
    assert_eq!(Endpoint::ALL.len(), 2);
}

#[test]
fn a_response_round_trips_with_its_nested_list() {
    let body = json!({"type": "success", "userid": 7, "version": 0.1,
        "results": [{"Name": "A"}, {"Name": "B"}]});
    let typed = decode_http_body("/login", Dir::S2C, &body).unwrap();
    assert!(matches!(typed, HttpBody::LoginResponse(_)));
    assert_eq!(serde_json::to_value(&typed).unwrap(), body);
}

#[test]
fn a_refusal_decodes_as_the_error_object() {
    let body = json!({"type": "error", "message": "no"});
    let typed = decode_http_body("/login", Dir::S2C, &body).unwrap();
    assert!(matches!(typed, HttpBody::ErrorEnvelope(_)));
    assert_eq!(serde_json::to_value(&typed).unwrap(), body);
}

#[test]
fn a_response_refuses_unknown_keys() {
    let body = json!({"type": "error", "message": "no", "extra": 1});
    assert_eq!(
        decode_http_body("/login", Dir::S2C, &body),
        Err(HttpDecodeError::Mismatch {
            body: "LoginResponse"
        })
    );
}

#[test]
fn a_request_ignores_unknown_keys_and_keeps_the_number_form() {
    let body = json!({"username": "abc", "serverId": "4", "other": true});
    let HttpBody::LoginRequest(request) = decode_http_body("/login", Dir::C2S, &body).unwrap()
    else {
        panic!("not a request");
    };
    assert_eq!(request.server_id, StringOrNumber::String("4".into()));
    assert_eq!(request.server_id.as_i64(), Some(4));
    let typed: LoginRequest =
        serde_json::from_value(json!({"username": "a", "serverId": 4.0})).unwrap();
    assert_eq!(typed.server_id.as_i64(), Some(4));
    let typed: LoginRequest =
        serde_json::from_value(json!({"username": "a", "serverId": 4.5})).unwrap();
    assert_eq!(typed.server_id.as_i64(), None);
}

#[test]
fn malformed_requests_are_errors() {
    let mismatch = Err(HttpDecodeError::Mismatch {
        body: "LoginRequest",
    });
    for body in [
        json!({"username": 5, "serverId": 1}),
        json!({"serverId": 1}),
        json!({"username": "a".repeat(17), "serverId": 1}),
        json!({"username": "a", "serverId": "123456789"}),
        json!({"username": "a", "serverId": [1]}),
        json!([1, 2]),
    ] {
        assert_eq!(
            decode_http_body("/login", Dir::C2S, &body),
            mismatch,
            "{body}"
        );
    }
    assert_eq!(
        decode_http_body("/nowhere", Dir::C2S, &json!({})),
        Err(HttpDecodeError::UnknownPath)
    );
    assert_eq!(
        decode_http_body("/check", Dir::C2S, &json!({})),
        Err(HttpDecodeError::NoBody {
            endpoint: Endpoint::Check,
            dir: Dir::C2S
        })
    );
    assert_eq!(
        decode_http_json("/login", Dir::C2S, b"{\"username\":"),
        Err(HttpDecodeError::NotJson)
    );
}

#[test]
fn an_empty_object_round_trips() {
    let typed = decode_http_body("/check", Dir::S2C, &json!({})).unwrap();
    assert_eq!(serde_json::to_value(&typed).unwrap(), json!({}));
}
