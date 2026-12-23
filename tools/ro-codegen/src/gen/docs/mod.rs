//! The protocol documents in `docs/protocol/`: tables of every record with name, client name, type,
//! unit, range, meaning, value source, status and provenance. Generated, never edited by hand.

mod http;
mod socketio;
mod tcp;
mod udp;

use std::fmt::Write as _;

use super::rep_codec::{class_has_codec, field_has_codec};
use super::rpcs::rpc_has_codec;
use super::tcp::{has_codec as tcp_has_codec, message_key};
use super::udp::{cond_name, rep_type_name};
use super::{GenError, Model};
use crate::ident;
use crate::kind::rpc_key;
use crate::model::{ConstPolicy, Encoding, FieldConst, LenSpec, Meta, RpcParam, Status, TcpField};

/// Escapes text for a Markdown table cell: characters with a meaning in Markdown get a backslash,
/// line breaks become spaces.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '~' | '#' | '&' => {
                out.push('\\');
                out.push(c);
            }
            '\r' => {}
            '\n' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn cell(text: Option<&str>) -> String {
    text.map_or_else(String::new, escape)
}

fn row(cells: &[String]) -> String {
    format!("| {} |\n", cells.join(" | "))
}

fn header(names: &[&str]) -> String {
    let mut out = row(&names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>());
    out.push_str(&row(&names
        .iter()
        .map(|_| "---".to_owned())
        .collect::<Vec<_>>()));
    out
}

/// The provenance lines of a record: base, and build layer with what it changed.
pub(crate) fn provenance(meta: &Meta) -> String {
    let mut out = format!(
        "- Source: {} (status `{}`)\n",
        escape(&meta.source),
        meta.status.as_str()
    );
    if let Some(m) = &meta.merged {
        let _ = writeln!(
            out,
            "- Build layer: {} (status `{}`), changes: {}",
            escape(&m.layer.source),
            m.layer.status.as_str(),
            if m.changes.is_empty() {
                "none".to_owned()
            } else {
                escape(&m.changes.join(", "))
            }
        );
    }
    out
}

/// Which layer the status of a field comes from, and the status.
fn field_status(meta: &Meta, own: Option<Status>, place: &str) -> (String, &'static str) {
    let from_layer = meta.merged.as_deref().is_some_and(|m| {
        m.changes
            .iter()
            .any(|c| c == place || c.starts_with(&format!("{place}/")))
    });
    let status = own.unwrap_or(meta.status);
    let layer = if from_layer {
        "base + build layer"
    } else {
        "base"
    };
    (status.as_str().to_owned(), layer)
}

pub(super) fn documents(m: &Model<'_>) -> Result<Vec<(String, String)>, GenError> {
    Ok(vec![
        ("index.md".to_owned(), index(m)),
        ("tcp.md".to_owned(), tcp::tcp(m)),
        ("enums.md".to_owned(), tcp::enums(m)),
        ("udp.md".to_owned(), udp::udp(m)),
        ("rpcs.md".to_owned(), udp::rpcs(m)),
        ("nmt.md".to_owned(), udp::nmt(m)),
        ("packet.md".to_owned(), packet(m)),
        ("socketio.md".to_owned(), socketio::socketio(m)),
        ("constants.md".to_owned(), constants(m)),
        ("http.md".to_owned(), http::http(m)),
    ])
}

fn index(m: &Model<'_>) -> String {
    let mut out = format!(
        "# Protocol catalog of client build {}\n\nGenerated from `catalog/` by `ro-codegen generate`; `ro-codegen check` proves that it \
         is current. Do not edit.\n\n",
        m.catalog.build
    );
    for (file, what) in [
        ("tcp.md", "zone TCP opcodes and their message layouts"),
        ("enums.md", "enums"),
        ("udp.md", "replicated classes and structs"),
        ("rpcs.md", "RPCs and their parameters"),
        ("nmt.md", "control channel messages"),
        (
            "packet.md",
            "UDP packet layer: stateless handshake, packet header, bunch header",
        ),
        (
            "socketio.md",
            "Socket.IO side services and their JSON events",
        ),
        ("constants.md", "constants and facts"),
        ("http.md", "login HTTP API endpoints and body objects"),
        (
            "coverage.md",
            "coverage: status counts and what phase 1 still misses",
        ),
    ] {
        let _ = writeln!(out, "- [{file}]({file}): {what}");
    }
    if m.catalog.matrix.is_some() {
        let file = super::MATRIX_DOC;
        let _ = writeln!(
            out,
            "- [{file}]({file}): implementation matrix (K112): owning phase, implementation state and tests of every message"
        );
    }
    out.push_str("\nRecords:\n\n");
    out.push_str(&header(&["Kind", "Count"]));
    for (kind, n) in m.catalog.record_counts() {
        out.push_str(&row(&[escape(kind), n.to_string()]));
    }
    out
}

fn constants(m: &Model<'_>) -> String {
    let mut out = String::from("# Constants and facts\n\n## Constants\n\n");
    out.push_str(&header(&["Name", "Rust", "Value", "Source", "Status"]));
    for k in &m.catalog.constants {
        // Constants of another module are listed with their path (`packet::NAME`).
        let rust = ident::screaming(&k.name).unwrap_or_default();
        let rust = match k.module {
            Some(crate::model::ConstModule::Packet) => format!("packet::{rust}"),
            None => rust,
        };
        out.push_str(&row(&[
            escape(&k.name),
            escape(&rust),
            escape(&serde_json::to_string(&k.value).unwrap_or_default()),
            escape(&k.meta.source),
            k.meta.status.as_str().to_owned(),
        ]));
    }
    out.push_str("\n## Facts\n\n");
    out.push_str(&header(&["Key", "Rust", "Value", "Source", "Status"]));
    for f in &m.catalog.facts {
        out.push_str(&row(&[
            escape(&f.key),
            escape(&ident::screaming(&f.key).unwrap_or_default()),
            escape(&f.value.to_string()),
            escape(&f.meta.source),
            f.meta.status.as_str().to_owned(),
        ]));
    }
    out
}

fn packet(m: &Model<'_>) -> String {
    let c = m.catalog;
    let mut out = String::from(
        "# UDP packet layer\n\nThe records below the channels, in wire order, bits LSB first (`ro_protocol::packet`). Codec rules: `tools/ro-codegen/src/model/packet.rs`.\n\n## Constants\n\n",
    );
    out.push_str(&header(&["Name", "Value", "Meaning", "Source", "Status"]));
    let constants = c
        .constants
        .iter()
        .filter(|k| k.module == Some(crate::model::ConstModule::Packet));
    for k in constants {
        let value = match &k.value {
            Some(crate::model::ConstValue::Int(v)) => v.to_string(),
            Some(crate::model::ConstValue::Hex(v)) => format!("{v:#x}"),
            Some(crate::model::ConstValue::Str(s)) => s.clone(),
            None => String::new(),
        };
        let source = match k.meta.merged.as_deref() {
            Some(merged) => format!("{}; build layer: {}", k.meta.source, merged.layer.source),
            None => k.meta.source.clone(),
        };
        out.push_str(&row(&[
            escape(&k.name),
            escape(&value),
            escape(&k.meaning),
            escape(&source),
            k.meta.status.as_str().to_owned(),
        ]));
    }
    for r in &c.packets {
        let _ = write!(
            out,
            "\n## {}\n\n{}\n\n",
            escape(&r.name),
            escape(&r.meaning)
        );
        out.push_str(&provenance(&r.meta));
        out.push('\n');
        out.push_str(&header(&[
            "Field",
            "Engine",
            "Type",
            "Present when",
            "Meaning",
            "Unit",
            "Range",
            "Status",
        ]));
        for f in &r.fields {
            let mut ty = f.ty.to_string();
            for (key, value) in [
                ("bits", f.bits.map(u32::from)),
                ("len", f.len),
                ("min", f.min),
                ("max", f.max),
            ] {
                if let Some(v) = value {
                    let _ = write!(ty, " {key} {v}");
                }
            }
            if let Some(count) = &f.count {
                let _ = write!(ty, " count {count}");
            }
            if let Some(e) = &f.enum_name {
                let _ = write!(ty, " enum {e}");
            }
            let mut when = f.when.as_ref().map(ToString::to_string).unwrap_or_default();
            if let Some(d) = f.direction {
                if !when.is_empty() {
                    when.push_str(", ");
                }
                let _ = write!(when, "{} only", d.as_str());
            }
            let (status, _) = field_status(&r.meta, f.status, &format!("fields/{}", f.name));
            out.push_str(&row(&[
                escape(&f.name),
                cell(f.client_name.as_deref()),
                escape(&ty),
                escape(&when),
                escape(&f.meaning),
                cell(f.unit.as_deref()),
                cell(f.range.as_deref()),
                status,
            ]));
        }
    }
    out
}
