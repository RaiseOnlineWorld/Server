//! `refusals.rs`: the decided refusals (Phase 8 Task 2; catalog keys `refusal` and `never_sent`) as
//! lookup tables for the dispatch points.
//!
//! - `RPCS`: `(class, client function name, refusal)`, sorted by class and name.
//! - `TCP`: `(opcode, sub-opcode, refusal)`, sorted; `TCP_RECORDS`: the same refusals sorted by record
//!   id, for a message that is already decoded.
//! - `NMT`: `(message name, refusal)`, sorted.
//! - `SOCKETIO`: `(service, event name on the wire, refusal)` of the Socket.IO events a client emits, sorted.
//! - `NEVER_SENT`: the records the server never sends, sorted by record id.
//!
//! The types and the lookups live in the hand-written `ro_protocol::refusal`.

use proc_macro2::{Literal, TokenStream};
use quote::quote;

use super::{GenError, Model};
use crate::model::{RefusalLevel, RefusalMark};
use crate::refusal::decided;

pub(super) fn module(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let rpcs = rpcs(m);
    let tcp = tcp(m)?;
    let tcp_records = tcp_records(m);
    let nmt = nmt(m);
    let socketio = socketio(m);
    let never_sent = never_sent(m);
    Ok(quote! {
        #![doc = " The decided refusals (K219 (7)) as lookup tables. The types and the lookups are in"]
        #![doc = " `crate::refusal`."]
        /// `(class, client function name, refusal)`, sorted by class and name.
        pub const RPCS: &[(&str, &str, crate::refusal::Refusal)] = &[#(#rpcs),*];

        /// `(opcode, sub-opcode, refusal)`, sorted; no sub-opcode: the opcode has none.
        pub const TCP: &[(u8, Option<u8>, crate::refusal::Refusal)] = &[#(#tcp),*];

        /// The refusals of TCP messages, sorted by record id.
        pub const TCP_RECORDS: &[crate::refusal::Refusal] = &[#(#tcp_records),*];

        /// `(message name without NMT_, refusal)`, sorted.
        pub const NMT: &[(&str, crate::refusal::Refusal)] = &[#(#nmt),*];

        /// `(service, event name on the wire, refusal)` of the Socket.IO events a client emits, sorted.
        pub const SOCKETIO: &[(&str, &str, crate::refusal::Refusal)] = &[#(#socketio),*];

        /// The records the server never sends, sorted by record id.
        pub const NEVER_SENT: &[crate::refusal::NeverSent] = &[#(#never_sent),*];
    })
}

fn refusal(record: &str, mark: &RefusalMark) -> TokenStream {
    let level = match mark.level {
        RefusalLevel::Expected => quote!(crate::refusal::RefusalLevel::Expected),
        RefusalLevel::Low => quote!(crate::refusal::RefusalLevel::Low),
        RefusalLevel::Medium => quote!(crate::refusal::RefusalLevel::Medium),
        RefusalLevel::High => quote!(crate::refusal::RefusalLevel::High),
    };
    let answer = match mark.answered_by() {
        None => quote!(crate::refusal::Answer::None),
        Some(id) => quote!(crate::refusal::Answer::Record(#id)),
    };
    let (decision, reason) = (&mark.decision, &mark.reason);
    quote! {
        crate::refusal::Refusal {
            record: #record,
            level: #level,
            answer: #answer,
            decision: #decision,
            reason: #reason,
        }
    }
}

fn rpcs(m: &Model<'_>) -> Vec<TokenStream> {
    let mut rows: Vec<(&str, &str, String, &RefusalMark)> = m
        .catalog
        .rpcs
        .iter()
        .filter_map(|r| {
            let wire = r.client_name.as_deref().unwrap_or(&r.name);
            let record = format!("rpc:{}", crate::kind::rpc_key(&r.class, &r.name));
            Some((r.class.as_str(), wire, record, r.refusal.as_ref()?))
        })
        .collect();
    rows.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    rows.into_iter()
        .map(|(class, name, record, mark)| {
            let refusal = refusal(&record, mark);
            quote! { (#class, #name, #refusal) }
        })
        .collect()
}

fn tcp(m: &Model<'_>) -> Result<Vec<TokenStream>, GenError> {
    let mut rows = Vec::new();
    for opcode in &m.catalog.tcp {
        for message in &opcode.sub_opcodes {
            let Some(mark) = &message.refusal else {
                continue;
            };
            let record = format!("tcp:{:#04x}:{}", opcode.id, message.name);
            let sub = match message.sub_id {
                None => None,
                Some(sub) => Some(u8::try_from(sub).map_err(|_| GenError::Unsupported {
                    what: format!("TCP record `{record}` has a sub-opcode above one byte"),
                })?),
            };
            rows.push((opcode.id, sub, record, mark));
        }
    }
    rows.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    Ok(rows
        .into_iter()
        .map(|(opcode, sub, record, mark)| {
            let opcode = Literal::u8_unsuffixed(opcode);
            let sub = match sub {
                Some(sub) => {
                    let sub = Literal::u8_unsuffixed(sub);
                    quote!(Some(#sub))
                }
                None => quote!(None),
            };
            let refusal = refusal(&record, mark);
            quote! { (#opcode, #sub, #refusal) }
        })
        .collect())
}

fn tcp_records(m: &Model<'_>) -> Vec<TokenStream> {
    let mut rows: Vec<(String, &RefusalMark)> = m
        .catalog
        .tcp
        .iter()
        .flat_map(|o| o.sub_opcodes.iter().map(move |message| (o, message)))
        .filter_map(|(o, message)| {
            let record = format!("tcp:{:#04x}:{}", o.id, message.name);
            Some((record, message.refusal.as_ref()?))
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows.iter()
        .map(|(record, mark)| refusal(record, mark))
        .collect()
}

fn nmt(m: &Model<'_>) -> Vec<TokenStream> {
    let mut rows: Vec<(&str, &RefusalMark)> = m
        .catalog
        .nmt
        .iter()
        .filter_map(|n| Some((n.name.as_str(), n.refusal.as_ref()?)))
        .collect();
    rows.sort_by_key(|(name, _)| *name);
    rows.into_iter()
        .map(|(name, mark)| {
            let refusal = refusal(&format!("nmt:{name}"), mark);
            quote! { (#name, #refusal) }
        })
        .collect()
}

fn socketio(m: &Model<'_>) -> Vec<TokenStream> {
    let mut rows: Vec<(&str, &str, String, &RefusalMark)> = m
        .catalog
        .socketio_events
        .iter()
        .filter_map(|e| {
            let service = e.service.as_str();
            let key = crate::kind::event_key(service, e.direction.as_str(), &e.name);
            Some((
                service,
                e.event.as_str(),
                format!("socketio:{key}"),
                e.refusal.as_ref()?,
            ))
        })
        .collect();
    rows.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    rows.into_iter()
        .map(|(service, event, record, mark)| {
            let refusal = refusal(&record, mark);
            quote! { (#service, #event, #refusal) }
        })
        .collect()
}

fn never_sent(m: &Model<'_>) -> Vec<TokenStream> {
    let mut rows: Vec<_> = decided(m.catalog)
        .into_iter()
        .filter_map(|d| Some((d.id, d.never_sent?)))
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows.into_iter()
        .map(|(record, mark)| {
            let (decision, reason) = (&mark.decision, &mark.reason);
            quote! {
                crate::refusal::NeverSent { record: #record, decision: #decision, reason: #reason }
            }
        })
        .collect()
}
