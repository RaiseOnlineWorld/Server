//! `udp.md`, `rpcs.md` and `nmt.md`.

use std::fmt::Write as _;

use super::*;

const PARAM_COLUMNS: [&str; 10] = [
    "Name",
    "Client name",
    "Type",
    "Bits",
    "Unit",
    "Range",
    "Meaning",
    "Value source",
    "Status",
    "Provenance",
];

fn param_rows(params: &[RpcParam], list: &str, meta: &Meta, out: &mut String) {
    for p in params {
        let (status, layer) = field_status(meta, p.status, &format!("{list}/{}", p.name));
        out.push_str(&row(&[
            escape(&p.name),
            cell(p.client_name.as_deref()),
            escape(&p.ty.to_string()),
            p.bits.map_or_else(String::new, |b| b.to_string()),
            cell(p.unit.as_deref()),
            cell(p.range.as_deref()),
            escape(&p.meaning),
            cell(p.value_source.as_deref()),
            status,
            layer.to_owned(),
        ]));
    }
}

pub(super) fn udp(m: &Model<'_>) -> String {
    let c = m.catalog;
    let mut out = String::from("# Replicated classes and structs\n");
    for class in &c.udp_classes {
        let _ = write!(
            out,
            "\n## {}\n\n- Path: {}\n- Checksum: {}\n- Net field count: {}\n{}",
            escape(&class.name),
            escape(&class.path),
            class
                .checksum
                .map_or("-".to_owned(), |v| format!("{v:#010x}")),
            class
                .net_field_count
                .map_or("-".to_owned(), |v| v.to_string()),
            provenance(&class.meta)
        );
        if let Some(phase) = class.phase {
            let _ = writeln!(out, "- Phase: {phase}");
        }
        let codec = if class_has_codec(c, class) {
            format!("`ro_protocol::udp::{}`", rep_type_name(&class.name))
        } else {
            "none, a field has no type codec or no handle".to_owned()
        };
        let _ = writeln!(out, "- Codec: {codec}");
        out.push('\n');
        out.push_str(&header(&[
            "Field",
            "Client name",
            "Handle",
            "Type",
            "Bits",
            "Condition",
            "Unit",
            "Range",
            "Meaning",
            "Value source",
            "Status",
            "Provenance",
            "Codec",
        ]));
        for f in &class.fields {
            let (status, layer) =
                field_status(&class.meta, f.status, &format!("fields/{}", f.name));
            out.push_str(&row(&[
                escape(&f.name),
                cell(f.client_name.as_deref()),
                match f.handle {
                    Some(h) => h.to_string(),
                    None if f.absent => "not in this build".to_owned(),
                    None => "-".to_owned(),
                },
                escape(&f.ty.to_string()),
                f.bits.map_or_else(String::new, |b| b.to_string()),
                f.cond.map(cond_name).unwrap_or_default(),
                cell(f.unit.as_deref()),
                cell(f.range.as_deref()),
                escape(&f.meaning),
                cell(f.value_source.as_deref()),
                status,
                layer.to_owned(),
                if field_has_codec(c, f) { "yes" } else { "no" }.to_owned(),
            ]));
        }
    }
    out.push_str("\n# Structs\n");
    for s in &c.structs {
        let _ = write!(out, "\n## {}\n\n{}\n", escape(&s.name), provenance(&s.meta));
        out.push_str(&header(&PARAM_COLUMNS));
        param_rows(&s.fields, "fields", &s.meta, &mut out);
    }
    out
}

pub(super) fn rpcs(m: &Model<'_>) -> String {
    let mut out = String::from(
        "# RPCs\n\nA parameter that is not a `bool` is preceded by one bit that says whether it is sent.\n",
    );
    for rpc in &m.catalog.rpcs {
        let codec = if rpc_has_codec(m, rpc) {
            format!(
                "`ro_protocol::rpcs::{}::{}Params`",
                ident::snake(&rpc.class).unwrap_or_default(),
                ident::camel(&rpc.name).unwrap_or_default()
            )
        } else {
            "none, a parameter type has no codec".to_owned()
        };
        let _ = write!(
            out,
            "\n## {}\n\n- Direction: {}\n- Kind: {}\n- Reliable: {}\n- Index: {}\n- Implemented in Node: {}\n- Phase: {}\n- Codec: {}\n{}\n",
            escape(&rpc_key(&rpc.class, &rpc.name)),
            rpc.direction.as_str(),
            rpc.kind
                .map_or("-".to_owned(), |k| serde_json::to_string(&k)
                    .unwrap_or_default()
                    .replace('"', "")),
            rpc.reliable.map_or("-".to_owned(), |r| r.to_string()),
            rpc.index.map_or("-".to_owned(), |i| i.to_string()),
            rpc.implemented_in_node,
            rpc.phase.map_or("-".to_owned(), |p| p.to_string()),
            codec,
            provenance(&rpc.meta)
        );
        if rpc.params.is_empty() {
            out.push_str("No parameters.\n");
            continue;
        }
        out.push_str(&header(&PARAM_COLUMNS));
        param_rows(&rpc.params, "params", &rpc.meta, &mut out);
    }
    out
}

pub(super) fn nmt(m: &Model<'_>) -> String {
    let mut out = String::from(
        "# Control channel messages\n\nEach message is its index byte, then the parameters.\n",
    );
    for n in &m.catalog.nmt {
        let _ = write!(
            out,
            "\n## {} NMT\\_{}\n\n- Direction: {}\n- Phase: {}\n{}\n",
            n.id,
            escape(&n.name),
            n.direction
                .map_or("-".to_owned(), |d| serde_json::to_string(&d)
                    .unwrap_or_default()
                    .replace('"', "")),
            n.phase.map_or("-".to_owned(), |p| p.to_string()),
            provenance(&n.meta)
        );
        if n.params.is_empty() {
            out.push_str("No parameters.\n");
            continue;
        }
        out.push_str(&header(&[
            "Name",
            "Client name",
            "Type",
            "Unit",
            "Range",
            "Meaning",
            "Value source",
            "Status",
            "Provenance",
        ]));
        for p in &n.params {
            let (status, layer) = field_status(&n.meta, p.status, &format!("params/{}", p.name));
            out.push_str(&row(&[
                escape(&p.name),
                cell(p.client_name.as_deref()),
                escape(&p.ty.to_string()),
                cell(p.unit.as_deref()),
                cell(p.range.as_deref()),
                escape(&p.meaning),
                cell(p.value_source.as_deref()),
                status,
                layer.to_owned(),
            ]));
        }
    }
    out
}
