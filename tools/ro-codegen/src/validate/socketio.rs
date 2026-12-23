//! Checks of the Socket.IO services and events.

use std::collections::BTreeSet;

use super::{Checker, FieldView, TyState, ValidationError};
use crate::ident;
use crate::kind::event_key;
use crate::model::{Dir, SioEvent, SioParam, SioQueryKey, SioTy};

impl Checker<'_> {
    pub(super) fn socketio(&mut self) {
        let c = self.catalog;
        let mut seen = BTreeSet::new();
        for s in &c.socketio_services {
            let key = s.name.as_str();
            let query: Vec<FieldView<'_>> = s
                .handshake_query
                .iter()
                .map(|q| FieldView {
                    path: q.name.clone(),
                    place: format!("handshake_query/{}", q.name),
                    name: &q.name,
                    meaning: &q.meaning,
                    status: q.status,
                    ty: TyState::Known,
                    // Socket.IO records have no phase and no `unit`/`range` fields.
                    quantity: None,
                })
                .collect();
            self.record("socketio_service", key, &s.meta, false, &query);
            for q in &s.handshake_query {
                self.query_key(key, q);
            }
            for name in s.client_events.iter().chain(&s.server_events) {
                if name.trim().is_empty() {
                    self.invalid("socketio_service", key, "", "an event name is empty");
                }
            }
            seen.insert(s.name);
        }
        for e in &c.socketio_events {
            self.event(e, &seen);
        }
    }

    fn query_key(&mut self, service: &str, q: &SioQueryKey) {
        let reason = ignore_problem(&q.meaning, q.ignored, q.ignored_reason.as_deref());
        if let Some(reason) = reason {
            self.invalid("socketio_service", service, &q.name, reason);
        }
    }

    fn event(&mut self, e: &SioEvent, services: &BTreeSet<crate::model::SioServiceName>) {
        let key = event_key(e.service.as_str(), e.direction.as_str(), &e.name);
        let fields: Vec<FieldView<'_>> = e
            .params
            .iter()
            .map(|p| FieldView {
                path: p.name.clone(),
                place: format!("params/{}", p.name),
                name: &p.name,
                meaning: &p.meaning,
                status: p.status,
                ty: match &p.ty {
                    SioTy::Unresolved(_) => TyState::Unresolved(p.ty.to_string()),
                    SioTy::Unknown(ty) => TyState::Unknown(ty.clone()),
                    _ => TyState::Known,
                },
                quantity: None,
            })
            .collect();
        self.record("socketio_event", &key, &e.meta, false, &fields);
        let service = self
            .catalog
            .socketio_services
            .iter()
            .find(|s| s.name == e.service);
        if !services.contains(&e.service) {
            self.unknown_reference(
                "socketio_event",
                &key,
                "service",
                format!("service `{}`", e.service.as_str()),
            );
        }
        if let Some(s) = service {
            let vocabulary = match e.direction {
                Dir::C2S => &s.client_events,
                Dir::S2C => &s.server_events,
            };
            if !vocabulary.contains(&e.event) {
                self.findings.push(ValidationError::UnknownEventName {
                    key: key.clone(),
                    service: e.service.as_str(),
                    direction: e.direction.as_str(),
                    event: e.event.clone(),
                });
            }
        }
        if e.meaning.trim().is_empty() {
            self.invalid("socketio_event", &key, "", "the event has no meaning");
        }
        if e.raw_object && !e.params.is_empty() {
            self.invalid(
                "socketio_event",
                &key,
                "",
                "`raw_object` needs empty `params`",
            );
        }
        self.session_and_echo(e, &key);
        let mut json_names = BTreeSet::new();
        for p in &e.params {
            if !json_names.insert(p.json_name.as_str()) {
                let reason = format!("`json_name` `{}` is used twice", p.json_name);
                self.invalid("socketio_event", &key, &p.name, reason);
            }
            self.param(e, &key, p);
        }
    }

    fn session_and_echo(&mut self, e: &SioEvent, key: &str) {
        if let Some(name) = &e.binds_session {
            if e.direction != Dir::C2S {
                self.invalid(
                    "socketio_event",
                    key,
                    "binds_session",
                    "only a c2s event binds",
                );
            } else if !e.params.iter().any(|p| &p.name == name) {
                let target = format!("param `{name}`");
                self.unknown_reference("socketio_event", key, "binds_session", target);
            }
        }
        if let Some(target) = &e.echoes_request_of {
            let request =
                self.catalog.socketio_events.iter().find(|r| {
                    r.service == e.service && r.direction == Dir::C2S && &r.name == target
                });
            match request {
                _ if e.direction != Dir::S2C => {
                    self.invalid(
                        "socketio_event",
                        key,
                        "echoes_request_of",
                        "only an s2c event echoes",
                    );
                }
                None => {
                    let target = format!("c2s event `{target}`");
                    self.unknown_reference("socketio_event", key, "echoes_request_of", target);
                }
                Some(r) if !r.raw_object => {
                    let reason =
                        format!("`{target}` is not a `raw_object`, so its content is lost");
                    self.invalid("socketio_event", key, "echoes_request_of", reason);
                }
                Some(_) => {}
            }
        }
    }

    fn param(&mut self, e: &SioEvent, key: &str, p: &SioParam) {
        let field = &p.name;
        if let Some(reason) = ignore_problem(&p.meaning, p.ignored, p.ignored_reason.as_deref()) {
            self.invalid("socketio_event", key, field, reason);
        }
        if p.ignored && e.direction == Dir::S2C {
            let reason =
                "an s2c key is written by the server, so its meaning must be known (R-PROTO-2)";
            self.invalid("socketio_event", key, field, reason);
        }
        if p.optional && p.nullable {
            self.invalid(
                "socketio_event",
                key,
                field,
                "`optional` and `nullable` exclude each other",
            );
        }
        if p.fixed.is_some() && (p.secret || p.sensitive) {
            let reason =
                "a `fixed` text is in the catalog and the code: it is not `secret` or `sensitive`";
            self.invalid("socketio_event", key, field, reason);
        }
        if p.fixed.is_some() {
            if e.direction != Dir::S2C || p.ty != SioTy::String {
                let reason = "`fixed` is for string keys of an s2c event";
                self.invalid("socketio_event", key, field, reason);
            } else if p.optional || p.nullable {
                self.invalid(
                    "socketio_event",
                    key,
                    field,
                    "a fixed key is always written",
                );
            }
        }
        if !p.values.is_empty() {
            self.values(key, p);
        }
        if let Some(name) = &p.enum_name {
            self.enum_link(key, p, name);
        }
    }

    /// A key linked to a catalog enum: an integer type, an enum that exists, and every named value
    /// one of the enum's values under the same name (snake case) and number.
    fn enum_link(&mut self, key: &str, p: &SioParam, name: &str) {
        if !p.ty.is_int() {
            self.invalid(
                "socketio_event",
                key,
                &p.name,
                "`enum` needs an integer type",
            );
        }
        let Some(def) = self.enums.get(name).copied() else {
            self.unknown_reference("socketio_event", key, &p.name, format!("enum {name}"));
            return;
        };
        for v in &p.values {
            let same_name = def.values.iter().find(|e| {
                ident::snake(ident::scope_free(&e.name)).is_ok_and(|snake| snake == v.name)
            });
            let reason = match same_name {
                None => format!("value `{}` names no value of enum {name}", v.name),
                Some(e) if e.value != v.value => format!(
                    "value `{}` is {} but {} is {} in enum {name}",
                    v.name, v.value, e.name, e.value
                ),
                Some(_) => continue,
            };
            self.invalid("socketio_event", key, &p.name, reason);
        }
    }

    fn values(&mut self, key: &str, p: &SioParam) {
        if !p.ty.is_int() {
            self.invalid(
                "socketio_event",
                key,
                &p.name,
                "`values` need an integer type",
            );
        }
        if matches!(p.ty, SioTy::I32 | SioTy::IntegralNumber) {
            for v in p.values.iter().filter(|v| i32::try_from(v.value).is_err()) {
                let reason = format!("value `{}` does not fit into i32", v.name);
                self.invalid("socketio_event", key, &p.name, reason);
            }
        }
        let mut names = BTreeSet::new();
        let mut numbers = BTreeSet::new();
        for v in &p.values {
            let constant = match ident::screaming(&v.name) {
                Ok(c) => c,
                Err(e) => {
                    let reason = format!("value `{}` {e}", v.name);
                    self.invalid("socketio_event", key, &p.name, reason);
                    continue;
                }
            };
            if !names.insert(constant) || !numbers.insert(v.value) {
                let reason = format!("value `{}` repeats a name or a number", v.name);
                self.invalid("socketio_event", key, &p.name, reason);
            }
            if v.meaning.trim().is_empty() {
                let reason = format!("value `{}` has no meaning", v.name);
                self.invalid("socketio_event", key, &p.name, reason);
            }
        }
    }
}

/// What is wrong with the meaning of a key that may be left unread, if anything (R-PROTO-1).
fn ignore_problem(meaning: &str, ignored: bool, reason: Option<&str>) -> Option<&'static str> {
    let has_reason = reason.is_some_and(|r| !r.trim().is_empty());
    match (meaning.trim().is_empty(), ignored) {
        (true, false) => Some("no meaning and not `ignored` (R-PROTO-1)"),
        (_, true) if !has_reason => Some("`ignored` needs an `ignored_reason`"),
        (_, false) if has_reason => Some("`ignored_reason` without `ignored`"),
        _ => None,
    }
}
