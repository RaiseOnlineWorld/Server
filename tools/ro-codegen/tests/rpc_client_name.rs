//! An RPC renamed in the catalog (`client_name`) keeps the client's function name in the generated
//! code: the constant `NAME` and the table entry name the function the client has.
#![allow(clippy::unwrap_used, reason = "tests")]

mod common;

use ro_codegen::generate::generate_to_string;

#[test]
fn generated_rpc_names_are_the_clients() {
    let dir = common::write(&[(
        "udp/r.toml",
        "[[rpc]]
class = \"C\"
name = \"ClientUpdateBp\"
client_name = \"ClientUpdate\"
direction = \"s2c\"
source = \"s\"
status = \"verified\"
params = [{ name = \"Count\", type = \"i32\" }]
",
    )]);
    let catalog = ro_codegen::load(dir.path(), &common::b("x")).unwrap();
    let generated = generate_to_string(&catalog).unwrap();
    let rpcs = &generated.rust["rpcs.rs"];
    // The Rust identifier comes from the catalog name, the strings from the client's.
    assert!(rpcs.contains("pub struct ClientUpdateBp"), "{rpcs}");
    assert!(
        rpcs.contains("pub const NAME: &'static str = \"ClientUpdate\";"),
        "{rpcs}"
    );
    assert!(rpcs.contains("name: \"ClientUpdate\","), "{rpcs}");
    assert!(!rpcs.contains("\"ClientUpdateBp\""), "{rpcs}");
}
