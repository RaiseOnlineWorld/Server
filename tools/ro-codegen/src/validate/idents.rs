//! Names that become Rust identifiers in the generated code: each must convert, and no two names of
//! one namespace may convert to the same identifier. The conversion is in [`crate::ident`].

use std::collections::BTreeMap;

use super::tcp::MESSAGE;
use super::{Checker, ValidationError};
use crate::ident::{self, IdentError, TCP_DISPATCH_TYPE, scope_free};
use crate::kind::{event_key, message_key, opcode_key, rpc_key};
use crate::model::{TcpField, TcpTy};

/// The identifiers of one namespace and the names they come from.
pub(super) struct Namespace {
    kind: &'static str,
    pub(super) entries: BTreeMap<String, Vec<(String, String, String)>>,
}

impl Namespace {
    pub(super) fn new(kind: &'static str) -> Self {
        Self {
            kind,
            entries: BTreeMap::new(),
        }
    }
}

impl Checker<'_> {
    pub(super) fn identifiers(&mut self) {
        let c = self.catalog;
        let mut enums = Namespace::new("enum");
        for e in &c.enums {
            self.add(&mut enums, &e.name, "", &e.name, ident::camel(&e.name));
            let mut values = Namespace::new("enum");
            let mut seen = Vec::new();
            for v in e.wire_values() {
                // The first name of a value is a variant, later names are associated constants.
                let converted = if seen.contains(&v.value) {
                    ident::screaming(scope_free(&v.name))
                } else {
                    seen.push(v.value);
                    ident::camel(scope_free(&v.name))
                };
                self.add(&mut values, &e.name, &v.name, &v.name, converted);
            }
            self.report(values);
        }
        self.report(enums);

        let mut structs = Namespace::new("struct");
        for s in &c.structs {
            self.add(&mut structs, &s.name, "", &s.name, ident::camel(&s.name));
            let mut members = Namespace::new("struct");
            for f in &s.fields {
                self.add(
                    &mut members,
                    &s.name,
                    &f.name,
                    &f.name,
                    ident::snake(&f.name),
                );
            }
            self.report(members);
        }
        self.report(structs);

        let mut classes = Namespace::new("udp_class");
        for class in &c.udp_classes {
            self.add(
                &mut classes,
                &class.name,
                "",
                &class.name,
                ident::screaming(&class.name),
            );
            let mut fields = Namespace::new("udp_class");
            for f in &class.fields {
                self.add(
                    &mut fields,
                    &class.name,
                    &f.name,
                    &f.name,
                    ident::snake(&f.name),
                );
            }
            self.report(fields);
        }
        self.report(classes);

        let mut rpc_classes = Namespace::new("rpc");
        let mut rpcs: BTreeMap<&str, Namespace> = BTreeMap::new();
        for rpc in &c.rpcs {
            let key = rpc_key(&rpc.class, &rpc.name);
            self.add(
                &mut rpc_classes,
                &key,
                "",
                &rpc.class,
                ident::snake(&rpc.class),
            );
            let space = rpcs
                .entry(&rpc.class)
                .or_insert_with(|| Namespace::new("rpc"));
            self.add(space, &key, "", &rpc.name, ident::camel(&rpc.name));
            let mut params = Namespace::new("rpc");
            for p in &rpc.params {
                self.add(&mut params, &key, &p.name, &p.name, ident::snake(&p.name));
            }
            self.report(params);
        }
        // A class module is shared by all RPCs of the class: only different classes collide.
        for entries in rpc_classes.entries.values_mut() {
            entries.sort_by(|a, b| a.2.cmp(&b.2));
            entries.dedup_by(|a, b| a.2 == b.2);
        }
        self.report(rpc_classes);
        rpcs.into_values().for_each(|space| self.report(space));

        let mut nmt = Namespace::new("nmt");
        for n in &c.nmt {
            self.add(&mut nmt, &n.name, "", &n.name, ident::camel(&n.name));
            let mut params = Namespace::new("nmt");
            for p in &n.params {
                self.add(
                    &mut params,
                    &n.name,
                    &p.name,
                    &p.name,
                    ident::snake(&p.name),
                );
            }
            self.report(params);
        }
        self.report(nmt);

        let mut events = Namespace::new("socketio_event");
        for e in &c.socketio_events {
            let key = event_key(e.service.as_str(), e.direction.as_str(), &e.name);
            self.add(&mut events, &key, "", &e.name, ident::camel(&e.name));
            let mut params = Namespace::new("socketio_event");
            for p in &e.params {
                self.add(&mut params, &key, &p.name, &p.name, ident::snake(&p.name));
                if p.fields.is_empty() {
                    continue;
                }
                // The struct of an object key stands beside the event types.
                let object = format!("{}_{}", e.name, p.name);
                self.add(&mut events, &key, &p.name, &object, ident::camel(&object));
                let mut fields = Namespace::new("socketio_event");
                for f in &p.fields {
                    let place = format!("{}.{}", p.name, f.name);
                    self.add(&mut fields, &key, &place, &f.name, ident::snake(&f.name));
                }
                self.report(fields);
            }
            self.report(params);
        }
        self.report(events);
        let mut packets = Namespace::new("packet");
        for r in &c.packets {
            self.add(&mut packets, &r.name, "", &r.name, ident::camel(&r.name));
            let mut fields = Namespace::new("packet");
            for f in &r.fields {
                self.add(
                    &mut fields,
                    &r.name,
                    &f.name,
                    &f.name,
                    ident::snake(&f.name),
                );
            }
            self.report(fields);
        }
        self.report(packets);

        let mut constants = Namespace::new("constant");
        for k in &c.constants {
            self.add(
                &mut constants,
                &k.name,
                "",
                &k.name,
                ident::screaming(&k.name),
            );
        }
        self.report(constants);
        let mut facts = Namespace::new("fact");
        for f in &c.facts {
            self.add(&mut facts, &f.key, "", &f.key, ident::screaming(&f.key));
        }
        self.report(facts);

        self.tcp_identifiers();
        self.http_identifiers();
    }

    fn tcp_identifiers(&mut self) {
        let c = self.catalog;
        let names = ident::tcp_type_names(c);
        let mut types = Namespace::new(MESSAGE);
        let reserved = (String::new(), String::new(), TCP_DISPATCH_TYPE.to_owned());
        types
            .entries
            .entry(TCP_DISPATCH_TYPE.to_owned())
            .or_default()
            .push(reserved);
        for (o, opcode) in c.tcp.iter().enumerate() {
            for (m, message) in opcode.sub_opcodes.iter().enumerate() {
                let own = message_key(
                    message.sub_id.map(i64::from),
                    message.direction.as_str(),
                    message.when.as_ref(),
                );
                let key = format!("{}/{own}", opcode_key(i64::from(opcode.id)));
                let Some(Ok(type_name)) = names.get(&(o, m)) else {
                    if let Some(Err(e)) = names.get(&(o, m)) {
                        self.invalid_identifier(MESSAGE, &key, "", &message.name, e);
                    }
                    continue;
                };
                let entry = (key.clone(), String::new(), message.name.clone());
                types
                    .entries
                    .entry(type_name.clone())
                    .or_default()
                    .push(entry);
                self.tcp_list(
                    &key,
                    type_name,
                    &message.fields,
                    &mut Vec::new(),
                    &mut types,
                );
            }
        }
        self.report(types);
    }

    /// The fields of one list, and the types of its structs and arrays.
    fn tcp_list<'f>(
        &mut self,
        key: &str,
        message_type: &str,
        fields: &'f [TcpField],
        path: &mut Vec<&'f TcpField>,
        types: &mut Namespace,
    ) {
        let mut space = Namespace::new(MESSAGE);
        for f in fields {
            path.push(f);
            let dotted: Vec<&str> = path.iter().map(|f| f.name.as_str()).collect();
            let dotted = dotted.join(".");
            self.add(&mut space, key, &dotted, &f.name, ident::snake(&f.name));
            if matches!(f.ty, TcpTy::Struct(_) | TcpTy::Array(_)) {
                let nested = ident::nested_type_name(message_type, path);
                let entry = (key.to_owned(), dotted.clone(), dotted);
                types.entries.entry(nested).or_default().push(entry);
                self.tcp_list(key, message_type, &f.fields, path, types);
            }
            path.pop();
        }
        self.report(space);
    }

    pub(super) fn add(
        &mut self,
        space: &mut Namespace,
        key: &str,
        field: &str,
        name: &str,
        converted: Result<String, IdentError>,
    ) {
        match converted {
            Ok(id) => {
                let entry = (key.to_owned(), field.to_owned(), name.to_owned());
                space.entries.entry(id).or_default().push(entry);
            }
            Err(e) => self.invalid_identifier(space.kind, key, field, name, &e),
        }
    }

    fn invalid_identifier(
        &mut self,
        kind: &'static str,
        key: &str,
        field: &str,
        name: &str,
        e: &IdentError,
    ) {
        self.findings.push(ValidationError::InvalidIdentifier {
            kind,
            key: key.to_owned(),
            field: field.to_owned(),
            reason: format!("`{name}` {e}"),
        });
    }

    /// One finding per identifier that more than one name becomes.
    pub(super) fn report(&mut self, space: Namespace) {
        for (id, entries) in space.entries {
            let [(key, field, _), _, ..] = &entries[..] else {
                continue;
            };
            let names: Vec<String> = entries.iter().map(|e| format!("`{}`", e.2)).collect();
            self.findings.push(ValidationError::InvalidIdentifier {
                kind: space.kind,
                key: key.clone(),
                field: field.clone(),
                reason: format!("{} all become `{id}`", names.join(", ")),
            });
        }
    }
}
