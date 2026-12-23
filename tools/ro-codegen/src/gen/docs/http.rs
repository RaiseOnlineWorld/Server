//! `http.md`: the login HTTP API.

use std::fmt::Write as _;

use super::*;

pub(super) fn http(m: &Model<'_>) -> String {
    let c = m.catalog;
    let mut out = String::from("# Login HTTP API\n\n## Endpoints\n\n");
    out.push_str(&header(&[
        "Endpoint", "Methods", "Path", "Request", "Response", "Refusal", "Source", "Status",
    ]));
    for e in &c.endpoints {
        let methods: Vec<_> = e.method.iter().map(|m| m.as_str()).collect();
        out.push_str(&row(&[
            escape(&e.name),
            escape(&methods.join(", ")),
            escape(&e.path),
            cell(e.request.as_deref()),
            escape(&e.response),
            cell(e.error.as_deref()),
            escape(&e.meta.source),
            e.meta.status.as_str().to_owned(),
        ]));
    }
    for e in c.endpoints.iter().filter(|e| e.note.is_some()) {
        let _ = writeln!(
            out,
            "\n- `{}`: {}",
            e.name,
            escape(e.note.as_deref().unwrap_or_default())
        );
    }
    out.push_str("\n## Objects\n");
    for o in &c.http_objects {
        let _ = write!(
            out,
            "\n### {}\n\n- Direction: {}\n{}",
            escape(&o.name),
            o.direction.as_str(),
            provenance(&o.meta)
        );
        if let Some(note) = &o.note {
            let _ = writeln!(out, "- Note: {}", escape(note));
        }
        out.push('\n');
        out.push_str(&header(&[
            "Field",
            "Wire key",
            "Type",
            "Max length",
            "Unit",
            "Range",
            "Meaning",
            "Value source",
            "Status",
            "Note",
        ]));
        for f in &o.fields {
            let (status, _) = field_status(&o.meta, f.status, &format!("fields/{}", f.name));
            out.push_str(&row(&[
                escape(&f.name),
                escape(&f.wire),
                escape(&f.ty.to_string()),
                f.max_len.map_or_else(String::new, |n| n.to_string()),
                cell(f.unit.as_deref()),
                cell(f.range.as_deref()),
                escape(&f.meaning),
                cell(f.value_source.as_deref()),
                status,
                cell(f.note.as_deref()),
            ]));
        }
    }
    out
}
