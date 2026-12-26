//! The decided refusals of the catalog (Phase 8 Task 2; K112, K219 (7)): the records with a `refusal`
//! or a `never_sent` key, the checks of both keys and their section of the implementation matrix.
//!
//! Such a record is `implemented`: the refusal is written on purpose. It counts as done like every
//! other record, once a test names it (`matrix.rs`). The section keeps three kinds apart: a refusal
//! without an answer, a refusal with an answer and a message that is never sent.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::kind::{event_key, rpc_key};
use crate::matrix::Matrix;
use crate::model::{Catalog, Dir, ImplState, NO_ANSWER, NeverSentMark, NmtDir, RefusalMark};
use crate::validate::ValidationError;

/// A record with at least one of the two keys, whatever its carrier.
pub(crate) struct Decided<'c> {
    /// Record kind as validation names it.
    kind: &'static str,
    /// Record key as validation names it.
    key: String,
    /// The record id of the matrix.
    pub(crate) id: String,
    /// Whether the client may send it.
    from_client: bool,
    /// Whether the server may send it.
    from_server: bool,
    impl_state: Option<ImplState>,
    /// The key `refusal`.
    pub(crate) refusal: Option<&'c RefusalMark>,
    /// The key `never_sent`.
    pub(crate) never_sent: Option<&'c NeverSentMark>,
}

/// Every record with one of the keys, in the order of the catalog per carrier.
pub(crate) fn decided(c: &Catalog) -> Vec<Decided<'_>> {
    let mut out = Vec::new();
    for opcode in &c.tcp {
        for m in &opcode.sub_opcodes {
            out.push(Decided {
                kind: "tcp_message",
                key: crate::generate::tcp_message_key(opcode, m),
                id: format!("tcp:{:#04x}:{}", opcode.id, m.name),
                from_client: m.direction == Dir::C2S,
                from_server: m.direction == Dir::S2C,
                impl_state: m.impl_state,
                refusal: m.refusal.as_ref(),
                never_sent: m.never_sent.as_ref(),
            });
        }
    }
    for r in &c.rpcs {
        let key = rpc_key(&r.class, &r.name);
        out.push(Decided {
            kind: "rpc",
            id: format!("rpc:{key}"),
            key,
            from_client: r.direction == Dir::C2S,
            from_server: r.direction == Dir::S2C,
            impl_state: r.impl_state,
            refusal: r.refusal.as_ref(),
            never_sent: r.never_sent.as_ref(),
        });
    }
    for n in &c.nmt {
        out.push(Decided {
            kind: "nmt",
            key: n.name.clone(),
            id: format!("nmt:{}", n.name),
            from_client: matches!(n.direction, Some(NmtDir::C2S | NmtDir::Both)),
            from_server: matches!(n.direction, Some(NmtDir::S2C | NmtDir::Both)),
            impl_state: n.impl_state,
            refusal: n.refusal.as_ref(),
            never_sent: n.never_sent.as_ref(),
        });
    }
    for e in &c.socketio_events {
        let key = event_key(e.service.as_str(), e.direction.as_str(), &e.name);
        out.push(Decided {
            kind: "socketio_event",
            id: format!("socketio:{key}"),
            key,
            from_client: e.direction == Dir::C2S,
            from_server: e.direction == Dir::S2C,
            impl_state: e.impl_state,
            refusal: e.refusal.as_ref(),
            // A Socket.IO event has no key `never_sent`.
            never_sent: None,
        });
    }
    out.retain(|d| d.refusal.is_some() || d.never_sent.is_some());
    out
}

/// Whether `text` names a user decision: `K` and a number.
fn is_decision(text: &str) -> bool {
    text.strip_prefix('K')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The validation findings of the keys `refusal` and `never_sent`.
pub(crate) fn findings(c: &Catalog) -> Vec<ValidationError> {
    let all = decided(c);
    let sent: BTreeSet<String> = crate::matrix::records(c)
        .into_iter()
        .filter(|r| matches!(r.direction, "s2c" | "both"))
        .map(|r| r.id)
        .collect();
    let never: BTreeSet<&str> = all
        .iter()
        .filter(|d| d.never_sent.is_some())
        .map(|d| d.id.as_str())
        .collect();
    let mut out = Vec::new();
    for d in &all {
        let mut wrong = |problem: String| {
            out.push(ValidationError::MatrixKey {
                kind: d.kind,
                key: d.key.clone(),
                problem,
            });
        };
        let marks = [
            d.refusal
                .map(|m| ("refusal", d.from_client, "client", &m.decision, &m.reason)),
            d.never_sent.map(|m| {
                (
                    "never_sent",
                    d.from_server,
                    "server",
                    &m.decision,
                    &m.reason,
                )
            }),
        ];
        for (name, sends, sender, decision, reason) in marks.into_iter().flatten() {
            if !sends {
                wrong(format!(
                    "`{name}` on a record the {sender} does not send (K219)"
                ));
            }
            if !is_decision(decision) {
                wrong(format!(
                    "`{name}`: `decision` is `{decision}`, expected a user decision such as `K207`"
                ));
            }
            if reason.trim().is_empty() {
                wrong(format!("`{name}` needs a `reason`"));
            }
        }
        if d.impl_state != Some(ImplState::Implemented) {
            wrong(format!(
                "a decided record is `implemented`, not `{}` (K219 (7))",
                d.impl_state.map_or("-", ImplState::as_str)
            ));
        }
        if let Some(answer) = d.refusal.and_then(RefusalMark::answered_by) {
            if !sent.contains(answer) {
                wrong(format!(
                    "`refusal`: `answer` is `{answer}`, expected `{NO_ANSWER}` or the id of a record \
                     the server sends"
                ));
            } else if never.contains(answer) {
                wrong(format!(
                    "`refusal`: the answer `{answer}` is never sent (its `never_sent`)"
                ));
            }
        }
    }
    out.extend(split_tcp_keys(c));
    out
}

/// A payload without a codec is known by its opcode and sub-opcode alone, so all client layouts that
/// share them are refused, or none.
fn split_tcp_keys(c: &Catalog) -> Vec<ValidationError> {
    let mut out = Vec::new();
    for opcode in &c.tcp {
        let client = || {
            opcode
                .sub_opcodes
                .iter()
                .filter(|m| m.direction == Dir::C2S)
        };
        for m in client().filter(|m| m.refusal.is_none()) {
            if client().any(|o| o.sub_id == m.sub_id && o.refusal.is_some()) {
                out.push(ValidationError::MatrixKey {
                    kind: "tcp_message",
                    key: crate::generate::tcp_message_key(opcode, m),
                    problem: "another layout of the same opcode and sub-opcode has a `refusal`: \
                              refuse all of them or none"
                        .to_owned(),
                });
            }
        }
    }
    out
}

/// How many records of a phase are decided, by kind.
#[derive(Default)]
struct Totals {
    silent: usize,
    answered: usize,
    never_sent: usize,
}

/// A text in a table cell.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// The last section of `implementation-matrix.md`: the decided records, counted per phase and listed.
/// The tables have another shape than those above, which the acceptance scripts read by position.
pub(crate) fn document(c: &Catalog, matrix: &Matrix) -> String {
    let phases: BTreeMap<&str, u8> = matrix
        .rows
        .iter()
        .filter_map(|r| Some((r.record.id.as_str(), r.record.phase?)))
        .collect();
    let mut totals: BTreeMap<u8, Totals> = BTreeMap::new();
    let mut rows = String::new();
    for d in decided(c) {
        let t = totals
            .entry(phases.get(d.id.as_str()).copied().unwrap_or(0))
            .or_default();
        if let Some(m) = d.refusal {
            let what = match m.answered_by() {
                None => {
                    t.silent += 1;
                    "refused without an answer".to_owned()
                }
                Some(answer) => {
                    t.answered += 1;
                    format!("refused, answered with `{answer}`")
                }
            };
            let _ = writeln!(
                rows,
                "| `{}` | {what} | {} | {} | {} |",
                d.id,
                m.level.as_str(),
                m.decision,
                cell(&m.reason)
            );
        }
        if let Some(m) = d.never_sent {
            t.never_sent += 1;
            let _ = writeln!(
                rows,
                "| `{}` | never sent | - | {} | {} |",
                d.id,
                m.decision,
                cell(&m.reason)
            );
        }
    }
    let mut out = String::from(
        "## Decided refusals\n\nUser decision K219 (7): a refusal written on purpose, logged and tested \
         counts as implemented. These records are in the totals above as `implemented` (catalog keys \
         `refusal` and `never_sent`). Refused without an answer: the server drops the request and sends \
         nothing. Refused with an answer: the client is told with the named record. Never sent: the \
         server could send it and does not.\n\n",
    );
    if rows.is_empty() {
        out.push_str("None.\n");
        return out;
    }
    out.push_str(
        "| Owner | refused without an answer | refused with an answer | never sent |\n| --- | --- | --- | --- |\n",
    );
    for (phase, t) in &totals {
        let _ = writeln!(
            out,
            "| phase {phase} | {} | {} | {} |",
            t.silent, t.answered, t.never_sent
        );
    }
    out.push_str(
        "\n| Record | What | Level | Decision | Reason |\n| --- | --- | --- | --- | --- |\n",
    );
    out.push_str(&rows);
    out
}
