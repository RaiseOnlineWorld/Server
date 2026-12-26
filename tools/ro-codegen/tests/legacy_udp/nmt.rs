//! NMT and constants.

use ro_codegen::legacy::constants::convert_constants;
use ro_codegen::legacy::nmt::{convert_nmt, convert_nmt_with_fixes};
use ro_codegen::model::{NmtTy, Status};

use crate::{STATIC, sample};

// ---------------------------------------------------------------- NMT

/// A corpus line with a synthetic body of the Dorion capture.
fn corpus_line(index: u8, frame: u64, body: &str) -> String {
    serde_json::json!({
        "nmt_index": index, "nmt_name": "x", "nmt_body_hex": body,
        "pcap": "zone-20261204-141121-multi_00001_x.pcap", "frame": frame,
        "direction": "c2s",
    })
    .to_string()
}

fn handshake_corpus() -> Vec<String> {
    vec![
        // Hello: u8, u32, empty FString, u16.
        corpus_line(0, 1, "0101020304000000000000"),
        // Challenge: FString "AB".
        corpus_line(3, 2, "03000000414200"),
        // Login: "0", "x", the empty unique id, "P".
        corpus_line(5, 3, "02000000300002000000780003020000005000"),
        // Welcome: "a", "b", "".
        corpus_line(1, 4, "02000000610002000000620000000000"),
        // Netspeed: i32.
        corpus_line(4, 5, "a0860100"),
        // Join: no body.
        corpus_line(9, 6, ""),
    ]
}

#[test]
fn nmt_layouts_are_checked_against_the_corpus() {
    let mut corpus = handshake_corpus();
    let doc = sample("nmt-wire-formats-sample.md");
    let import = convert_nmt(&doc, &corpus.join("\n")).unwrap();
    let get = |name: &str| import.messages.iter().find(|m| m.name == name).unwrap();
    let hello = get("Hello");
    assert_eq!(hello.meta.status, Status::Verified);
    assert_eq!(hello.phase, Some(1));
    let types: Vec<String> = hello.params.iter().map(|p| p.ty.to_string()).collect();
    assert_eq!(types, ["u8", "u32", "fstring", "u16"]);
    assert!(hello.params.iter().all(|p| !p.meaning.is_empty()));
    let login = get("Login");
    assert_eq!(login.meta.status, Status::Verified);
    assert_eq!(login.params[2].ty, NmtTy::UniqueNetId);
    // The parameters that carry a credential are marked from the [[secret]] rows of the fix table
    // (G-Q-30); no other parameter is.
    let secrets: Vec<(&str, &str)> = import
        .messages
        .iter()
        .flat_map(|m| {
            m.params
                .iter()
                .filter(|p| p.secret)
                .map(move |p| (m.name.as_str(), p.name.as_str()))
        })
        .collect();
    assert_eq!(
        secrets,
        [
            ("Hello", "EncryptionToken"),
            ("Login", "URL"),
            ("JoinSplit", "SplitURL")
        ]
    );
    // Never captured: engine source only.
    let upgrade = get("Upgrade");
    assert_eq!(
        (upgrade.meta.status, upgrade.phase),
        (Status::Guessed, None)
    );
    // Unnamed parameters get the names of the fix table; keyword and placeholder names are replaced.
    assert_eq!(get("Skip").params[0].name, "PackageGuid");
    let specific: Vec<(&str, Option<&str>)> = get("GameSpecific")
        .params
        .iter()
        .map(|p| (p.name.as_str(), p.client_name.as_deref()))
        .collect();
    assert_eq!(
        specific,
        [("MessageByte", Some("Type")), ("MessageStr", Some("Data"))]
    );
    let info = &get("DestructionInfo").params[0];
    assert_eq!(info.ty, NmtTy::Unresolved("FActorDestructionInfo".into()));
    assert_eq!(info.status, Some(Status::Guessed));
    // A captured body that does not fit the layout stops the import.
    corpus[4] = corpus_line(4, 5, "a08601");
    let error = convert_nmt(&doc, &corpus.join("\n"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("Netspeed"), "{error}");
}

/// The secret assertion above is not vacuous (G-Q-58, R-TEST-1): without its `[[secret]]` row
/// the fix table no longer marks `NMT_Hello.EncryptionToken`, while the other rows still mark
/// theirs.
#[test]
fn without_its_secret_row_the_hello_token_is_not_marked() {
    let committed = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("legacy/udp-fixes.toml"),
    )
    .unwrap();
    let row = "[[secret]]\nowner = \"NMT_Hello\"\nname = \"EncryptionToken\"\n";
    // Line endings as committed (the checkout may write CRLF).
    let text = committed.replace("\r\n", "\n");
    assert_eq!(
        text.matches(row).count(),
        1,
        "the row is in the committed table"
    );
    // The row with its `basis` line, the last line of the table.
    let at = text.find(row).unwrap();
    let basis_end = text[at + row.len()..].find('\n').unwrap();
    let block = &text[at..at + row.len() + basis_end + 1];
    assert!(
        block.ends_with("\"\n") && block.contains("\nbasis = "),
        "{block}"
    );
    let without = text.replacen(block, "", 1);
    let doc = sample("nmt-wire-formats-sample.md");
    let corpus = handshake_corpus().join("\n");
    let marked = |fixes: &str| -> Vec<(String, String)> {
        convert_nmt_with_fixes(&doc, &corpus, fixes)
            .unwrap()
            .messages
            .iter()
            .flat_map(|m| {
                m.params
                    .iter()
                    .filter(|p| p.secret)
                    .map(move |p| (m.name.clone(), p.name.clone()))
            })
            .collect()
    };
    let pair = |m: &str, p: &str| (m.to_owned(), p.to_owned());
    assert_eq!(
        marked(&text),
        [
            pair("Hello", "EncryptionToken"),
            pair("Login", "URL"),
            pair("JoinSplit", "SplitURL")
        ]
    );
    assert_eq!(
        marked(&without),
        [pair("Login", "URL"), pair("JoinSplit", "SplitURL")]
    );
}

#[test]
fn nmt_phase1_needs_the_handshake_in_the_capture() {
    let doc = sample("nmt-wire-formats-sample.md");
    // Join after the boundary frame: not Phase 1, and the rule requires it.
    let mut corpus = handshake_corpus();
    corpus[5] = corpus_line(9, 9999, "");
    let error = convert_nmt(&doc, &corpus.join("\n"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("Join"), "{error}");
}

// ---------------------------------------------------------------- constants

#[test]
fn build_value_checksums_are_no_constants() {
    let import = convert_constants(STATIC).unwrap();
    // A class network checksum varies by build (R-PROTO-11): the actor class one goes into the class
    // build layer, the sub-object one without a catalog class is reported for the gap list.
    assert!(import.constants.is_empty(), "{:?}", import.constants);
    assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
    assert!(
        import.warnings[0].contains("BehaviorComponent"),
        "{:?}",
        import.warnings
    );
    // The evidence cites capture frames and NetGUIDs: not imported.
    assert!(
        !import.warnings[0].contains("frame"),
        "{:?}",
        import.warnings
    );
}
