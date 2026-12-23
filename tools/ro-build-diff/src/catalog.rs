//! Findings from our protocol catalog: messages, replicated classes, enums, constants.

use std::collections::BTreeSet;

use ro_codegen::diff::{CatalogDiff, RecordChange, RecordDiff, ValueDiff};
use ro_codegen::ident;
use ro_codegen::model::ImplState;

use crate::finding::{Area, Danger, Finding};

/// The findings of a catalog comparison, in no order.
pub fn findings(diff: &CatalogDiff) -> Vec<Finding> {
    let mut out: Vec<Finding> = diff.records.iter().map(finding).collect();
    if !diff.lost_verified.is_empty() {
        let mut lost = Finding::new(
            Danger::Unknown,
            Area::Messages,
            format!(
                "{} of the protocol matrix must be proven again",
                crate::finding::count(diff.lost_verified.len(), "message")
            ),
            "They were `verified` for the old client and something they consist of changed. Set their \
             status back until a capture or a reading of the new client proves them.",
        );
        lost.details = diff
            .lost_verified
            .iter()
            .map(|(id, why)| format!("{id}: {why}"))
            .collect();
        out.push(lost);
    }
    out
}

/// What a person calls a record of this kind.
fn kind_name(record: &RecordDiff) -> &'static str {
    match record.kind {
        "tcp_message" | "tcp_opcode" => "TCP message",
        "rpc" => "Call",
        "nmt" => "Connection message",
        "endpoint" => "Login web request",
        "http_object" => "Login web object",
        "socketio_event" => "Chat/clan/auction message",
        "socketio_service" => "Chat/clan/auction service",
        "udp_class" => "Replicated class",
        "packet" => "Packet header",
        "struct" => "Struct",
        "enum" => "Enum",
        "constant" => "Constant",
        "fact" => "Fact",
        // A kind added to the catalog later is still shown.
        other => other,
    }
}

fn finding(record: &RecordDiff) -> Finding {
    let what = kind_name(record);
    let key = &record.key;
    let known_as = if record.name == *key {
        format!("{what} `{key}`")
    } else {
        format!("{what} `{key}` ({})", record.name)
    };
    let (danger, title, advice) = match &record.change {
        RecordChange::Added => (
            Danger::Unknown,
            format!("{known_as} is new"),
            "Find out when the client sends or expects it and what its fields mean before it is coded \
             (R-PROTO-1).",
        ),
        RecordChange::Removed => removed(record, &known_as),
        RecordChange::Changed(values) => changed(record, &known_as, values),
    };
    let area = if record.kind == "enum" {
        Area::Enums
    } else {
        Area::Messages
    };
    let mut finding = Finding::new(danger, area, title, advice);
    if let RecordChange::Changed(values) = &record.change {
        finding.details = values.iter().map(ToString::to_string).collect();
    }
    if let Some(message) = &record.message {
        let state = message
            .impl_state
            .map_or("not in the matrix", ImplState::as_str);
        finding.details.push(format!(
            "direction {}, our server: {state}",
            message.direction
        ));
    }
    if !record.used_by.is_empty() {
        let used: Vec<&str> = record.used_by.iter().map(String::as_str).collect();
        finding.details.push(format!("used by {}", used.join(", ")));
    }
    let places = record.at.iter().map(|place| format!("catalog/{place}"));
    finding.touches.catalog.extend(places);
    finding.words = words(record);
    if record.kind == "enum" && danger == Danger::Harmless && record.is_wire() {
        // No message carries it, but code or a mapping may still count on its values.
        finding.if_used = Some(Danger::PlaysWrong);
    }
    finding
}

fn removed(record: &RecordDiff, known_as: &str) -> (Danger, String, &'static str) {
    let is_used = !record.used_by.is_empty();
    let is_sent = record
        .message
        .as_ref()
        .is_some_and(|m| m.impl_state != Some(ImplState::None));
    let danger = if is_used || is_sent {
        Danger::Breaks
    } else {
        Danger::PlaysWrong
    };
    (
        danger,
        format!("{known_as} is gone"),
        "Check that the new client really lacks it. If so, the server must stop sending or expecting it, \
         and the layer of the new build removes the record (`removed = true`).",
    )
}

fn changed(
    record: &RecordDiff,
    known_as: &str,
    values: &[ValueDiff],
) -> (Danger, String, &'static str) {
    if !record.is_wire() {
        return (
            Danger::Harmless,
            format!("{known_as}: only our own notes differ"),
            "Nothing on the wire changed.",
        );
    }
    let wire: Vec<&ValueDiff> = values.iter().filter(|v| v.wire).collect();
    if record.kind == "enum" {
        return changed_enum(record, known_as, &wire);
    }
    let last = |v: &ValueDiff| v.path.rsplit('/').next().unwrap_or_default().to_owned();
    let has = |names: &[&str]| wire.iter().any(|v| names.contains(&last(v).as_str()));
    let mut parts = Vec::new();
    if has(&["opcode", "sub_id", "index", "handle", "id", "when"]) {
        parts.push("another number");
    }
    if has(&["direction", "kind"]) {
        parts.push("another direction");
    }
    let is_entry = |v: &&ValueDiff| v.path.contains('/') && (v.from.is_none() || v.to.is_none());
    if wire.iter().any(is_entry) || has(&["type", "bits", "len"]) || has_order(&wire) {
        parts.push("other fields");
    }
    if parts.is_empty() {
        parts.push("other values");
    }
    (
        Danger::Breaks,
        format!("{known_as} has {}", parts.join(" and ")),
        "Client and server read each other's bytes wrong until the catalog of the new build is right and \
         the code is generated again.",
    )
}

fn has_order(values: &[&ValueDiff]) -> bool {
    values.iter().any(|v| v.path.ends_with(" (order)"))
}

/// An enum: moved and removed values are wrong in every message that carries them; new values are
/// refused by the decoder. Without a message only code can care.
fn changed_enum(
    record: &RecordDiff,
    known_as: &str,
    values: &[&ValueDiff],
) -> (Danger, String, &'static str) {
    let only_new = values.iter().all(|v| v.from.is_none());
    let is_sent = !record.used_by.is_empty();
    match (is_sent, only_new) {
        (true, false) => (
            Danger::Breaks,
            format!("{known_as}: values moved or are gone, and messages carry it"),
            "The same number now means something else. Take the new values over, generate again and check \
             every place that names one of them.",
        ),
        (true, true) => (
            Danger::PlaysWrong,
            format!("{known_as} has new values, and messages carry it"),
            "A message with a new value is refused until the value is in the catalog. Find out what it \
             means.",
        ),
        (false, _) => (
            Danger::Harmless,
            format!("{known_as} has other values"),
            "No message carries it.",
        ),
    }
}

/// The names the generated code and our own code have for a record.
fn words(record: &RecordDiff) -> BTreeSet<String> {
    let name = &record.name;
    let mut words = BTreeSet::new();
    match record.kind {
        "constant" | "fact" => words.extend(ident::screaming(name)),
        // Generated codecs of a class are `<Class>Rep`; code names the client's class in strings.
        "udp_class" => {
            words.insert(name.clone());
            words.extend(ident::camel(name).map(|camel| format!("{camel}Rep")));
        }
        "rpc" => {
            words.insert(name.clone());
            words.extend(ident::camel(name).map(|camel| format!("{camel}Params")));
        }
        _ => {
            words.insert(name.clone());
            words.extend(ident::camel(name));
        }
    }
    words
}
