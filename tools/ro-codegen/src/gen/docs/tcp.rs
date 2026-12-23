//! `tcp.md` and `enums.md`.

use std::fmt::Write as _;

use super::*;

const FIELD_COLUMNS: [&str; 11] = [
    "Field",
    "Client name",
    "Type",
    "Unit",
    "Range",
    "Meaning",
    "Value source",
    "Condition",
    "Status",
    "Provenance",
    "Note",
];

fn tcp_rows(fields: &[TcpField], parent: &str, place: &str, meta: &Meta, out: &mut String) {
    for f in fields {
        let path = if parent.is_empty() {
            f.name.clone()
        } else {
            format!("{parent}.{}", f.name)
        };
        let place = format!("{place}fields/{}", f.name);
        let (status, layer) = field_status(meta, f.status, &place);
        let mut ty = f.ty.to_string();
        if let Some(e) = &f.enum_name {
            ty.push_str(&format!(", enum {e}"));
        }
        match &f.len {
            Some(LenSpec::Fixed(n)) => ty.push_str(&format!(", len fixed {n}")),
            Some(LenSpec::Field(n)) => ty.push_str(&format!(", len field {n}")),
            Some(LenSpec::Prefix(int)) => ty.push_str(&format!(", len prefix {}", int.as_str())),
            Some(LenSpec::Rest) => ty.push_str(", len rest"),
            None => {}
        }
        if let Some(n) = &f.inflated_len {
            ty.push_str(&format!(", inflated len {n}"));
        }
        match &f.constant {
            Some(FieldConst::Int(v)) => ty.push_str(&format!(", const {v}")),
            Some(FieldConst::Hex(bytes)) if bytes.is_empty() => ty.push_str(", const empty"),
            Some(FieldConst::Hex(bytes)) => {
                let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
                ty.push_str(&format!(", const hex {hex}"));
            }
            None => {}
        }
        if f.constant.is_some() {
            let policy = match f.const_policy.unwrap_or_default() {
                ConstPolicy::Reject => "reject",
                ConstPolicy::Preserve => "preserve",
            };
            ty.push_str(&format!(" ({policy})"));
        }
        if let Some(e) = f.encoding {
            let e = match e {
                Encoding::Utf8 => "utf8",
                Encoding::Ansi => "ansi",
                Encoding::Unresolved => "encoding unresolved",
            };
            ty.push_str(&format!(", {e}"));
        }
        if f.absent {
            ty.push_str(", not in this build");
        }
        out.push_str(&row(&[
            escape(&path),
            cell(f.client_name.as_deref()),
            escape(&ty),
            cell(f.unit.as_deref()),
            cell(f.range.as_deref()),
            escape(&f.meaning),
            cell(f.value_source.as_deref()),
            cell(f.cond.as_ref().map(ToString::to_string).as_deref()),
            status,
            layer.to_owned(),
            cell(f.note.as_deref()),
        ]));
        tcp_rows(&f.fields, &path, &format!("{place}/"), meta, out);
    }
}

pub(super) fn tcp(m: &Model<'_>) -> String {
    let mut out = String::from(
        "# Zone TCP messages\n\nFields follow the opcode and sub-opcode bytes. Numbers are little-endian.\n",
    );
    for (o, opcode) in m.catalog.tcp.iter().enumerate() {
        let _ = write!(
            out,
            "\n## {:#04x} {} (group {})\n\n{}",
            opcode.id,
            escape(&opcode.name),
            escape(&opcode.group),
            provenance(&opcode.meta)
        );
        if let Some(phase) = opcode.phase {
            let _ = writeln!(out, "- Phase: {phase}");
        }
        for (i, message) in opcode.sub_opcodes.iter().enumerate() {
            let rust = m.tcp_names.get(&(o, i)).cloned().unwrap_or_default();
            let codec = if tcp_has_codec(&message.fields) {
                format!("`ro_protocol::tcp::{rust}`")
            } else {
                "none, a type is unresolved".to_owned()
            };
            let _ = write!(
                out,
                "\n### {} {}\n\n{}- Phase: {}\n- Codec: {}\n\n",
                escape(&message_key(opcode, message)),
                escape(&message.name),
                provenance(&message.meta),
                message
                    .phase
                    .or(opcode.phase)
                    .map_or("-".to_owned(), |p| p.to_string()),
                codec
            );
            if message.fields.is_empty() {
                out.push_str("No fields.\n");
                continue;
            }
            out.push_str(&header(&FIELD_COLUMNS));
            tcp_rows(&message.fields, "", "", &message.meta, &mut out);
        }
    }
    out
}

pub(super) fn enums(m: &Model<'_>) -> String {
    let mut out = String::from(
        "# Enums\n\nThe first name of a value is the Rust variant, later names are associated constants. The `_MAX` entry is not \
         generated and is no valid value.\n",
    );
    for e in &m.catalog.enums {
        let rust = ident::camel(&e.name).unwrap_or_default();
        let _ = write!(
            out,
            "\n## {} (`{}`)\n\n{}- Client name: {}\n- Underlying: {}\n\n",
            escape(&e.name),
            escape(&rust),
            provenance(&e.meta),
            cell(e.client_name.as_deref().or(Some(&e.name))),
            e.underlying.map_or("-", |u| u.as_str())
        );
        out.push_str(&header(&["Name", "Client name", "Value", "Generated as"]));
        let sentinel = e.max_sentinel().map(|v| v.name.as_str());
        let mut seen = Vec::new();
        for v in &e.values {
            let short = ident::scope_free(&v.name);
            let generated = if Some(v.name.as_str()) == sentinel {
                "not generated (`_MAX`)".to_owned()
            } else if seen.contains(&v.value) {
                format!("constant `{}`", ident::screaming(short).unwrap_or_default())
            } else {
                seen.push(v.value);
                format!("variant `{}`", ident::camel(short).unwrap_or_default())
            };
            out.push_str(&row(&[
                escape(&v.name),
                cell(v.client_name.as_deref()),
                v.value.to_string(),
                escape(&generated),
            ]));
        }
    }
    out
}
