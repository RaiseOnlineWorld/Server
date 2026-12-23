//! Snapshots of generated files. A change here must be reviewed like hand-written code.
#![allow(clippy::unwrap_used, reason = "tests")]

mod common;

use common::mini;
use ro_codegen::generate::generate_to_string;

#[test]
fn generated_code_snapshot() {
    let generated = generate_to_string(&mini()).unwrap();
    insta::assert_snapshot!("tcp_containers", generated.rust["tcp/opcode_21.rs"]);
    insta::assert_snapshot!("tcp_dispatch", generated.rust["tcp/mod.rs"]);
    insta::assert_snapshot!("rpcs", generated.rust["rpcs.rs"]);
    insta::assert_snapshot!("nmt", generated.rust["nmt.rs"]);
}

#[test]
fn generated_docs_snapshot() {
    let generated = generate_to_string(&mini()).unwrap();
    insta::assert_snapshot!("docs_tcp", generated.docs["tcp.md"]);
    insta::assert_snapshot!("docs_coverage", generated.docs["coverage.md"]);
}
