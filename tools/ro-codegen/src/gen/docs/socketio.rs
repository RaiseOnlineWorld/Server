//! `socketio.md`: the Socket.IO services and events.

use std::fmt::Write as _;

use super::{cell, escape, field_status, header, provenance, row};
use crate::generate::Model;

pub(super) fn socketio(m: &Model<'_>) -> String {
    let mut out = String::from(
        "# Socket.IO side services\n\nJSON payloads of the Socket.IO services (`ro_protocol::socketio`).\n",
    );
    for s in &m.catalog.socketio_services {
        let _ = write!(
            out,
            "\n## Service {}\n\n{}\n{}\n",
            escape(s.name.as_str()),
            escape(&s.meaning),
            provenance(&s.meta)
        );
        out.push_str("\nHandshake query keys:\n\n");
        out.push_str(&header(&[
            "Key",
            "Optional",
            "Meaning",
            "Ignored because",
            "Status",
        ]));
        for q in &s.handshake_query {
            let (status, _) =
                field_status(&s.meta, q.status, &format!("handshake_query/{}", q.name));
            out.push_str(&row(&[
                escape(&q.name),
                q.optional.to_string(),
                escape(&q.meaning),
                cell(q.ignored_reason.as_deref()),
                status,
            ]));
        }
        let _ = write!(
            out,
            "\nClient events: {}\n\nServer events: {}\n",
            escape(&s.client_events.join(", ")),
            escape(&s.server_events.join(", "))
        );
    }
    for e in &m.catalog.socketio_events {
        let _ = write!(
            out,
            "\n## {} {} {} (`{}`)\n\n{}\n{}\n",
            escape(e.service.as_str()),
            e.direction.as_str(),
            escape(&e.name),
            escape(&e.event),
            escape(&e.meaning),
            provenance(&e.meta)
        );
        if let Some(name) = &e.binds_session {
            let _ = writeln!(out, "- Binds the socket to the session of `{name}`.");
        }
        if let Some(name) = &e.echoes_request_of {
            let _ = writeln!(out, "- Copies the content of `{name}` into the reply.");
        }
        if e.raw_object {
            out.push_str("- Payload kept as a JSON object.\n");
        }
        if e.params.is_empty() {
            out.push_str("No payload keys.\n");
            continue;
        }
        out.push_str(&header(&[
            "Name",
            "JSON key",
            "Type",
            "Presence",
            "Meaning",
            "Ignored because",
            "Status",
        ]));
        for p in &e.params {
            let (status, _) = field_status(&e.meta, p.status, &format!("params/{}", p.name));
            let mut presence = match (&p.fixed, p.optional, p.nullable) {
                (Some(f), _, _) => format!("always `{f}`"),
                (None, true, _) => "optional".to_owned(),
                (None, _, true) => "nullable".to_owned(),
                _ => "required".to_owned(),
            };
            if p.secret {
                presence.push_str(", secret");
            }
            if p.sensitive {
                presence.push_str(", sensitive");
            }
            out.push_str(&row(&[
                escape(&p.name),
                escape(&p.json_name),
                escape(&p.ty.to_string()),
                escape(&presence),
                escape(&p.meaning),
                cell(p.ignored_reason.as_deref()),
                status,
            ]));
            // The keys of an object, named under it.
            for f in &p.fields {
                let place = format!("params/{}/fields/{}", p.name, f.name);
                let (status, _) = field_status(&e.meta, f.status.or(p.status), &place);
                let presence = match (f.optional, f.nullable) {
                    (true, _) => "optional",
                    (_, true) => "nullable",
                    _ => "required",
                };
                out.push_str(&row(&[
                    escape(&format!("{}.{}", p.name, f.name)),
                    escape(&format!("{}.{}", p.json_name, f.json_name)),
                    escape(&f.ty.to_string()),
                    presence.to_owned(),
                    escape(&f.meaning),
                    cell(f.ignored_reason.as_deref()),
                    status,
                ]));
            }
            for v in &p.values {
                let _ = writeln!(
                    out,
                    "\nValue {} = {}: {}",
                    escape(&v.name),
                    v.value,
                    escape(&v.meaning)
                );
            }
        }
    }
    out
}
