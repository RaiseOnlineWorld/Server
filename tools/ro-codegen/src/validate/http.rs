//! Checks of the login HTTP API records: routes, references between objects, directions, lengths.

use std::collections::{BTreeMap, BTreeSet};

use super::idents::Namespace;
use super::{Checker, FieldView, Quantity, TyState, ValidationError};
use crate::ident;
use crate::model::{Dir, HttpObject, HttpTy};

/// Type names the generated `http` module defines itself; no object may take them.
pub(crate) const HTTP_RESERVED_TYPES: [&str; 5] = [
    "Method",
    "Endpoint",
    "HttpBody",
    "StringOrNumber",
    "HttpDecodeError",
];

const ENDPOINT: &str = "endpoint";
const OBJECT: &str = "http_object";

impl Checker<'_> {
    pub(super) fn http(&mut self) {
        let c = self.catalog;
        let objects: BTreeMap<&str, &HttpObject> =
            c.http_objects.iter().map(|o| (&*o.name, o)).collect();

        let mut routes: BTreeMap<(&'static str, &str), BTreeSet<_>> = BTreeMap::new();
        let mut counts: BTreeMap<(&'static str, &str), usize> = BTreeMap::new();
        for e in &c.endpoints {
            self.record(ENDPOINT, &e.name, &e.meta, false, &[]);
            if !e.path.starts_with('/') {
                self.invalid(ENDPOINT, &e.name, "path", "a path starts with `/`");
            }
            if e.method.is_empty() {
                self.invalid(ENDPOINT, &e.name, "method", "no method");
            }
            for m in &e.method {
                let key = (m.as_str(), e.path.as_str());
                *counts.entry(key).or_default() += 1;
                routes
                    .entry(key)
                    .or_default()
                    .extend(self.places(ENDPOINT, &e.name));
            }
            let bodies = [
                ("request", e.request.as_deref(), Dir::C2S),
                ("response", Some(e.response.as_str()), Dir::S2C),
                ("error", e.error.as_deref(), Dir::S2C),
            ];
            for (field, name, want) in bodies {
                let Some(name) = name else { continue };
                match objects.get(name) {
                    None => {
                        self.unknown_reference(
                            ENDPOINT,
                            &e.name,
                            field,
                            format!("{OBJECT} {name}"),
                        );
                    }
                    Some(o) if o.direction != want => {
                        let reason = format!("`{name}` is a {} object", o.direction.as_str());
                        self.invalid(ENDPOINT, &e.name, field, reason);
                    }
                    Some(_) => {}
                }
            }
        }
        for ((method, path), n) in counts {
            if n > 1 {
                let locations = routes.remove(&(method, path)).unwrap_or_default();
                self.findings.push(ValidationError::DuplicateRoute {
                    method,
                    path: path.to_owned(),
                    locations: locations.into_iter().collect(),
                });
            }
        }

        for o in &c.http_objects {
            let mut wires: BTreeSet<&str> = BTreeSet::new();
            for f in &o.fields {
                if !wires.insert(&f.wire) {
                    self.invalid(
                        OBJECT,
                        &o.name,
                        &f.name,
                        format!("wire key `{}` twice", f.wire),
                    );
                }
                if let Some(target) = f.ty.object() {
                    match objects.get(target) {
                        None => {
                            let target = format!("{OBJECT} {target}");
                            self.unknown_reference(OBJECT, &o.name, &f.name, target);
                        }
                        Some(t) if t.direction != o.direction => {
                            let reason = format!(
                                "`{target}` is a {} object inside a {} object",
                                t.direction.as_str(),
                                o.direction.as_str()
                            );
                            self.invalid(OBJECT, &o.name, &f.name, reason);
                        }
                        Some(_) => {}
                    }
                }
                if (f.secret || f.sensitive) && f.ty.object().is_some() {
                    let reason = "a nested object is not `secret` or `sensitive`; mark its keys";
                    self.invalid(OBJECT, &o.name, &f.name, reason);
                }
                let bounded = matches!(f.ty, HttpTy::String | HttpTy::StringOrNumber);
                if f.max_len.is_some() && !bounded {
                    let reason = "`max_len` applies to strings only";
                    self.invalid(OBJECT, &o.name, &f.name, reason);
                }
                if bounded && o.direction == Dir::C2S && f.max_len.is_none() {
                    let reason = "a string sent by the client needs `max_len` (R-PROTO-7)";
                    self.invalid(OBJECT, &o.name, &f.name, reason);
                }
            }
            let fields: Vec<_> = o
                .fields
                .iter()
                .map(|f| FieldView {
                    path: f.name.clone(),
                    place: format!("fields/{}", f.name),
                    name: &f.name,
                    meaning: &f.meaning,
                    status: f.status,
                    ty: match &f.ty {
                        HttpTy::Unresolved(_) => TyState::Unresolved(f.ty.to_string()),
                        HttpTy::Unknown(ty) => TyState::Unknown(ty.clone()),
                        _ => TyState::Known,
                    },
                    quantity: is_quantity(&f.ty)
                        .then(|| Quantity::of(f.unit.as_deref(), f.range.as_deref())),
                })
                .collect();
            // Every login HTTP API object is needed in phase 1 (the login flow).
            self.record(OBJECT, &o.name, &o.meta, true, &fields);
        }
    }

    pub(super) fn http_identifiers(&mut self) {
        let c = self.catalog;
        let mut endpoints = Namespace::new(ENDPOINT);
        for e in &c.endpoints {
            self.add(&mut endpoints, &e.name, "", &e.name, ident::camel(&e.name));
        }
        self.report(endpoints);

        let mut types = Namespace::new(OBJECT);
        for reserved in HTTP_RESERVED_TYPES {
            let entry = (String::new(), String::new(), reserved.to_owned());
            types
                .entries
                .entry(reserved.to_owned())
                .or_default()
                .push(entry);
        }
        for o in &c.http_objects {
            self.add(&mut types, &o.name, "", &o.name, ident::camel(&o.name));
            let mut fields = Namespace::new(OBJECT);
            for f in &o.fields {
                self.add(
                    &mut fields,
                    &o.name,
                    &f.name,
                    &f.name,
                    ident::snake(&f.name),
                );
            }
            self.report(fields);
        }
        self.report(types);
    }
}

/// Whether a key holds a number and so needs a unit and a range (R-PROTO-1). A
/// `string_or_number` counts: it is a number the client may also send as a decimal string
/// (`StringOrNumber::as_i64`), so its unit and range are those of the number.
fn is_quantity(ty: &HttpTy) -> bool {
    matches!(
        ty,
        HttpTy::I32 | HttpTy::I64 | HttpTy::F64 | HttpTy::StringOrNumber
    )
}
