//! The login HTTP API records: loading, validation and the generated `http` module (Task 7).
#![allow(clippy::unwrap_used, reason = "tests")]

mod common;

use common::{errors, load_files, mini};
use ro_codegen::generate::generate_to_string;
use ro_codegen::{Catalog, LoadError, ValidationError};

/// The committed example catalog; its `http/endpoints.toml` holds the HTTP records.
fn mini_http() -> Catalog {
    let c = mini();
    assert!(!c.endpoints.is_empty() && !c.http_objects.is_empty());
    c
}

const OBJECTS: &str = r#"
[[http_object]]
name = "Req"
direction = "c2s"
source = "test"
status = "verified"
fields = [{ name = "user_name", wire = "username", type = "string", max_len = 8, meaning = "name" }]

[[http_object]]
name = "Resp"
direction = "s2c"
source = "test"
status = "verified"
fields = [{ name = "outcome", wire = "type", type = "string", meaning = "result" }]
"#;

fn endpoint(name: &str, method: &str, path: &str) -> String {
    format!(
        "[[endpoint]]\nname = \"{name}\"\nmethod = [{method}]\npath = \"{path}\"\n\
         request = \"Req\"\nresponse = \"Resp\"\nsource = \"test\"\nstatus = \"verified\"\n"
    )
}

#[test]
fn endpoint_without_source_is_rejected() {
    let file = "[[endpoint]]\nname = \"login\"\nmethod = [\"POST\"]\npath = \"/login\"\n\
                response = \"Resp\"\nstatus = \"verified\"\n";
    let result = load_files(&[("http/a.toml", file), ("http/o.toml", OBJECTS)]);
    assert!(
        matches!(&result, Err(LoadError::Parse { file, message, .. })
            if file == "http/a.toml" && message.contains("source")),
        "{result:?}"
    );
}

#[test]
fn duplicate_route_is_a_validation_error() {
    let a = endpoint("login", "\"POST\"", "/login");
    let b = endpoint("login_again", "\"GET\", \"POST\"", "/login");
    let found = errors(&[
        ("http/a.toml", &a),
        ("http/b.toml", &b),
        ("http/o.toml", OBJECTS),
    ]);
    assert!(
        matches!(&found[..], [ValidationError::DuplicateRoute { method: "POST", path, locations }]
            if path == "/login" && locations.len() == 2),
        "{found:?}"
    );
}

#[test]
fn a_valid_endpoint_has_no_errors() {
    let a = endpoint("login", "\"POST\"", "/login");
    let found = errors(&[("http/a.toml", &a), ("http/o.toml", OBJECTS)]);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn references_directions_and_bounds_are_checked() {
    // The response points to a c2s object, the request to nothing.
    let file = "[[endpoint]]\nname = \"login\"\nmethod = [\"POST\"]\npath = \"login\"\n\
                request = \"Missing\"\nresponse = \"Req\"\nsource = \"t\"\nstatus = \"verified\"\n\
                [[http_object]]\nname = \"Req\"\ndirection = \"c2s\"\nsource = \"t\"\nstatus = \"verified\"\n\
                fields = [{ name = \"user_name\", wire = \"username\", type = \"string\", meaning = \"m\" },\
                { name = \"level\", wire = \"lvl\", type = \"i32\", max_len = 4, meaning = \"m\" },\
                { name = \"inner\", wire = \"inner\", type = \"object:Out\", meaning = \"m\" }]\n\
                [[http_object]]\nname = \"Out\"\ndirection = \"s2c\"\nsource = \"t\"\nstatus = \"verified\"\n";
    let found = errors(&[("http/a.toml", file)]);
    let text: Vec<String> = found.iter().map(ToString::to_string).collect();
    let has = |want: &str| text.iter().any(|t| t.contains(want));
    assert!(has("field `path`: a path starts with `/`"), "{text:?}");
    assert!(
        has("field `request`: refers to http_object Missing"),
        "{text:?}"
    );
    assert!(has("field `response`: `Req` is a c2s object"), "{text:?}");
    assert!(
        has("field `user_name`: a string sent by the client needs `max_len`"),
        "{text:?}"
    );
    assert!(
        has("field `level`: `max_len` applies to strings only"),
        "{text:?}"
    );
    assert!(
        has("field `inner`: `Out` is a s2c object inside a c2s object"),
        "{text:?}"
    );
    assert_eq!(found.len(), 6, "{text:?}");
}

#[test]
fn a_wire_key_twice_and_an_endpoint_without_method_are_errors() {
    let file = r#"
[[endpoint]]
name = "login"
method = []
path = "/login"
response = "Resp"
source = "t"
status = "verified"

[[http_object]]
name = "Resp"
direction = "s2c"
source = "t"
status = "verified"
fields = [
    { name = "outcome", wire = "type", type = "string", meaning = "m" },
    { name = "kind", wire = "type", type = "string", meaning = "m" },
]
"#;
    let found = errors(&[("http/a.toml", file)]);
    let text: Vec<String> = found.iter().map(ToString::to_string).collect();
    assert!(
        text.iter()
            .any(|t| t.contains("endpoint `login`, field `method`: no method")),
        "{text:?}"
    );
    assert!(
        text.iter()
            .any(|t| t.contains("http_object `Resp`, field `kind`: wire key `type` twice")),
        "{text:?}"
    );
    assert_eq!(found.len(), 2, "{text:?}");
}

#[test]
fn an_object_may_not_take_a_generated_type_name() {
    let file = "[[http_object]]\nname = \"Endpoint\"\ndirection = \"s2c\"\nsource = \"t\"\nstatus = \"verified\"\n";
    let found = errors(&[("http/a.toml", file)]);
    assert!(
        matches!(&found[..], [ValidationError::InvalidIdentifier { reason, .. }]
            if reason.contains("`Endpoint`")),
        "{found:?}"
    );
}

#[test]
fn generated_http_types_snapshot() {
    insta::assert_snapshot!(generate_to_string(&mini_http()).unwrap().rust["http.rs"]);
}

#[test]
fn generated_http_docs_snapshot() {
    insta::assert_snapshot!(generate_to_string(&mini_http()).unwrap().docs["http.md"]);
}
