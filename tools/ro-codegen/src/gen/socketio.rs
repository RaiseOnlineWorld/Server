//! Socket.IO services and events: the `Service` enum, the handshake query keys, and one `serde`
//! payload type per event record.

use proc_macro2::{Literal, TokenStream};
use quote::{format_ident, quote};

use super::constants::provenance;
use super::{
    GenError, Model, Shown, camel_id, debug_parts, doc, redaction_note, screaming_id, snake_id,
};
use crate::model::{Dir, SioEvent, SioParam, SioService, SioServiceName, SioTy};

/// The most arguments clippy's `too_many_arguments` lets a function have (its default threshold).
const CLIPPY_ARGUMENTS_MAX: usize = 7;

fn variant_name(s: SioServiceName) -> &'static str {
    match s {
        SioServiceName::Clan => "Clan",
        SioServiceName::ChatAuction => "ChatAuction",
        SioServiceName::Subevent => "Subevent",
        SioServiceName::GameEvents => "GameEvents",
    }
}

fn service_variant(s: SioServiceName) -> TokenStream {
    let ident = format_ident!("{}", variant_name(s));
    quote!(Service::#ident)
}

fn direction(d: Dir) -> TokenStream {
    match d {
        Dir::C2S => quote!(EventDirection::C2S),
        Dir::S2C => quote!(EventDirection::S2C),
    }
}

/// The Rust type of a payload key without `Option`.
fn base_type(ty: &SioTy) -> Result<TokenStream, GenError> {
    Ok(match ty {
        SioTy::String => quote!(String),
        SioTy::Bool => quote!(bool),
        SioTy::I32 => quote!(i32),
        SioTy::I64 => quote!(i64),
        SioTy::StringOrNumber => quote!(crate::sio::StringOrNumber),
        SioTy::IntegralNumber => quote!(crate::sio::IntegralNumber),
        SioTy::StringList => quote!(Vec<String>),
        SioTy::Json => quote!(::serde_json::Value),
        SioTy::JsonList => quote!(Vec<::serde_json::Value>),
        // An object is typed by the struct of its event and key (`object_ident`), never here.
        SioTy::Object | SioTy::Unresolved(_) | SioTy::Unknown(_) => {
            return Err(GenError::UnsupportedType { ty: ty.to_string() });
        }
    })
}

/// The struct of the `object` key `p` of the event `event`: `handshake_login` and `character` give
/// `HandshakeLoginCharacter`.
fn object_ident(event: &str, p: &SioParam) -> Result<proc_macro2::Ident, GenError> {
    camel_id(&format!("{event}_{}", p.name))
}

fn is_list(ty: &SioTy) -> bool {
    matches!(ty, SioTy::StringList | SioTy::JsonList)
}

fn query_constants(s: &SioService) -> TokenStream {
    let keys = s.handshake_query.iter().map(|q| {
        let (name, optional, ignored) = (&q.name, q.optional, q.ignored);
        let (secret, sensitive) = (q.secret, q.sensitive);
        quote! {
            QueryKey { name: #name, optional: #optional, ignored: #ignored, secret: #secret, sensitive: #sensitive }
        }
    });
    quote! { &[#(#keys),*] }
}

fn name_list(names: &[String]) -> TokenStream {
    quote! { &[#(#names),*] }
}

fn services(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let c = m.catalog;
    let all = SioServiceName::ALL;
    let variants = all.iter().map(|s| {
        let ident = format_ident!("{}", variant_name(*s));
        let text = doc(&format!("The `{}` service.", s.as_str()));
        quote! { #text #ident }
    });
    let count = Literal::usize_unsuffixed(all.len());
    let alls = all.iter().map(|s| service_variant(*s));
    let names = all.iter().map(|s| {
        let v = service_variant(*s);
        let n = s.as_str();
        quote! { #v => #n }
    });
    let mut consts = Vec::new();
    let mut query_arms = Vec::new();
    let mut client_arms = Vec::new();
    let mut server_arms = Vec::new();
    for s in all {
        let record = c.socketio_services.iter().find(|r| r.name == s);
        let prefix = s.as_str();
        let q = screaming_id(&format!("{prefix}_handshake_query"))?;
        let ce = screaming_id(&format!("{prefix}_client_events"))?;
        let se = screaming_id(&format!("{prefix}_server_events"))?;
        let (query, client, server) = match record {
            Some(r) => (
                query_constants(r),
                name_list(&r.client_events),
                name_list(&r.server_events),
            ),
            None => (quote!(&[]), quote!(&[]), quote!(&[])),
        };
        let note = record.map_or_else(
            || "Not in the catalog.".to_owned(),
            |r| format!("{} {}", r.meaning, provenance(&r.meta)),
        );
        let d1 = doc(&format!("Handshake query keys of `{prefix}`. {note}"));
        let d2 = doc(&format!("Event names the client sends to `{prefix}`."));
        let d3 = doc(&format!("Event names the server sends on `{prefix}`."));
        consts.push(quote! {
            #d1 pub const #q: &[QueryKey] = #query;
            #d2 pub const #ce: &[&str] = #client;
            #d3 pub const #se: &[&str] = #server;
        });
        let v = service_variant(s);
        query_arms.push(quote! { #v => #q });
        client_arms.push(quote! { #v => #ce });
        server_arms.push(quote! { #v => #se });
    }
    Ok(quote! {
        /// The Socket.IO services of the server.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Service { #(#variants,)* }

        impl Service {
            /// Every service.
            pub const ALL: [Service; #count] = [#(#alls),*];

            /// The name used in the catalog.
            pub const fn name(self) -> &'static str { match self { #(#names,)* } }

            /// The keys of the handshake query string of the service.
            pub const fn handshake_query(self) -> &'static [QueryKey] {
                match self { #(#query_arms,)* }
            }

            /// The event names the client sends to the service.
            pub const fn client_events(self) -> &'static [&'static str] {
                match self { #(#client_arms,)* }
            }

            /// The event names the server sends on the service.
            pub const fn server_events(self) -> &'static [&'static str] {
                match self { #(#server_arms,)* }
            }
        }

        /// A key of the handshake query string.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct QueryKey {
            /// The key as the client writes it.
            pub name: &'static str,
            /// The client does not always send it.
            pub optional: bool,
            /// The server never reads the value; its meaning is unknown.
            pub ignored: bool,
            /// The value is a credential: never log it (R-SEC-1).
            pub secret: bool,
            /// The value is personal data: never log it (R-SEC-1).
            pub sensitive: bool,
        }

        /// Who emits an event.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum EventDirection {
            /// The client emits it.
            C2S,
            /// The server emits it.
            S2C,
        }

        /// A modeled event.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct EventInfo {
            /// The service.
            pub service: Service,
            /// Who emits it.
            pub direction: EventDirection,
            /// The catalog name, `snake_case`.
            pub name: &'static str,
            /// The Socket.IO event name on the wire.
            pub event: &'static str,
        }

        #(#consts)*
    })
}

struct Field {
    ident: proc_macro2::Ident,
    ty: TokenStream,
    attrs: TokenStream,
    docs: TokenStream,
    param: SioParam,
}

/// A struct member of the key `p` of the event `event` (an object key's struct is named after both).
fn field(event: &str, p: &SioParam) -> Result<Field, GenError> {
    let ident = snake_id(&p.name)?;
    let base = match p.ty {
        SioTy::Object => {
            let object = object_ident(event, p)?;
            quote!(#object)
        }
        _ => base_type(&p.ty)?,
    };
    let json = &p.json_name;
    let rename = if ident == json.as_str() {
        quote!()
    } else {
        quote!(rename = #json,)
    };
    // A key the server never reads must not make decoding fail when the client leaves it out.
    let optional = p.optional || p.ignored;
    let (ty, extra) = if (optional || p.nullable) && is_list(&p.ty) {
        let skip = if optional {
            quote!(skip_serializing_if = "Vec::is_empty",)
        } else {
            quote!()
        };
        (base, quote!(default, #skip))
    } else if optional {
        (
            quote!(Option<#base>),
            quote!(default, skip_serializing_if = "Option::is_none",),
        )
    } else if p.nullable {
        (quote!(Option<#base>), quote!(default,))
    } else {
        (base, quote!())
    };
    let attrs = if rename.is_empty() && extra.is_empty() {
        quote!()
    } else {
        quote! { #[serde(#rename #extra)] }
    };
    let mut text = if p.meaning.is_empty() {
        format!(
            "`{json}`: not read by the server ({}).",
            p.ignored_reason.clone().unwrap_or_default()
        )
    } else {
        format!("`{json}`: {}", p.meaning)
    };
    if let Some(note) = redaction_note(p.secret, p.sensitive) {
        text.push_str(&format!(" {note}"));
    }
    if let Some(f) = &p.fixed {
        text.push_str(&format!(" Always `{f}`."));
    }
    if let Some(note) = &p.note {
        text.push_str(&format!(" {note}"));
    }
    if let Some(status) = p.status {
        text.push_str(&format!(" Status: {}.", status.as_str()));
    }
    Ok(Field {
        ident,
        ty,
        attrs,
        docs: doc(&text),
        param: p.clone(),
    })
}

/// The `Deserialize` of a client payload with keys: a JSON object only, read by serde's derived
/// form of the same keys (`Repr`); a JSON array or any other value is an error (R-PROTO-7).
fn object_only_deserialize(ty: &proc_macro2::Ident, fields: &[Field]) -> TokenStream {
    let members = fields.iter().map(|f| {
        let (a, i, t) = (&f.attrs, &f.ident, &f.ty);
        quote! { #a #i: #t, }
    });
    let moves = fields.iter().map(|f| {
        let i = &f.ident;
        quote! { #i: repr.#i }
    });
    let expected = format!("expected a JSON object for `{ty}`");
    quote! {
        /// Reads a JSON object only: serde's derived form would also read a JSON array of the
        /// values in field order, which is not a form of the event (R-PROTO-7).
        impl<'de> ::serde::Deserialize<'de> for #ty {
            fn deserialize<D: ::serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                #[derive(::serde::Deserialize)]
                struct Repr { #(#members)* }
                let map = match <::serde_json::Value as ::serde::Deserialize>::deserialize(d)? {
                    ::serde_json::Value::Object(map) => map,
                    _ => return Err(<D::Error as ::serde::de::Error>::custom(#expected)),
                };
                let repr: Repr = ::serde_json::from_value(::serde_json::Value::Object(map))
                    .map_err(<D::Error as ::serde::de::Error>::custom)?;
                Ok(Self { #(#moves,)* })
            }
        }
    }
}

/// The struct of an `object` key of a server event: one member per key of `fields`, written and read
/// with the same keys. Its keys are one level deep, so a member is never an object itself.
fn object(e: &SioEvent, p: &SioParam) -> Result<TokenStream, GenError> {
    let ty = object_ident(&e.name, p)?;
    let mut members = Vec::new();
    for f in &p.fields {
        if f.ty == SioTy::Object {
            return Err(GenError::UnsupportedType {
                ty: format!("object inside the object `{}`", p.json_name),
            });
        }
        let f = field(&e.name, f)?;
        let (d, a, i, t) = (&f.docs, &f.attrs, &f.ident, &f.ty);
        members.push(quote! { #d #a pub #i: #t, });
    }
    let docs = doc(&format!(
        "The `{}` object of `{}` ({}, service `{}`): {}\ncatalog: socketio_event `{}`, key `{}`",
        p.json_name,
        e.event,
        e.direction.as_str(),
        e.service.as_str(),
        p.meaning,
        e.name,
        p.json_name
    ));
    Ok(quote! {
        #docs
        #[derive(Debug, Clone, PartialEq, Eq, ::serde::Serialize, ::serde::Deserialize)]
        pub struct #ty { #(#members)* }
    })
}

fn event(e: &SioEvent) -> Result<TokenStream, GenError> {
    let ty = camel_id(&e.name)?;
    let fields = e
        .params
        .iter()
        .map(|p| field(&e.name, p))
        .collect::<Result<Vec<_>, _>>()?;
    let objects = e
        .params
        .iter()
        .filter(|p| p.ty == SioTy::Object)
        .map(|p| object(e, p))
        .collect::<Result<Vec<_>, _>>()?;
    let service = service_variant(e.service);
    let dir = direction(e.direction);
    let wire = &e.event;
    let binds = e.binds_session.is_some();
    let mut docs = format!(
        "`{wire}` ({}, service `{}`). {}\n{}",
        e.direction.as_str(),
        e.service.as_str(),
        e.meaning,
        provenance(&e.meta)
    );
    if let Some(name) = &e.binds_session {
        docs.push_str(&format!(
            "\nThe server binds the socket to the session of `{name}`."
        ));
    }
    if let Some(target) = &e.echoes_request_of {
        docs.push_str(&format!(
            "\nThe server copies the content of `{target}` into the reply (see `to_json`)."
        ));
    }
    if let Some(note) = &e.note {
        docs.push_str(&format!("\n{note}"));
    }
    docs.push_str(&format!("\ncatalog: socketio_event `{}`", e.name));
    let docs = doc(&docs);
    let mut value_consts = Vec::new();
    for f in fields.iter().filter(|f| !f.param.values.is_empty()) {
        // The constants of an `integral_number` are plain `i32` (the type's `get()`).
        let int = match f.param.ty {
            SioTy::IntegralNumber => quote!(i32),
            _ => base_type(&f.param.ty)?,
        };
        for v in &f.param.values {
            let name = screaming_id(&format!("{}_{}", f.param.name, v.name))?;
            let lit = Literal::i64_unsuffixed(v.value);
            let d = doc(&format!(
                "`{}` = {}: {}",
                f.param.json_name, v.value, v.meaning
            ));
            value_consts.push(quote! { #d pub const #name: #int = #lit; });
        }
    }
    let consts = quote! {
        /// The service of the event.
        pub const SERVICE: Service = #service;
        /// Who emits the event.
        pub const DIRECTION: EventDirection = #dir;
        /// The Socket.IO event name on the wire.
        pub const EVENT: &str = #wire;
        /// Whether the event carries the session key the socket is bound to.
        pub const BINDS_SESSION: bool = #binds;
        #(#value_consts)*
    };
    let derives = quote!(#[derive(Debug, Clone, PartialEq, Eq)]);
    let ty_name = ty.to_string();
    let (def, body) = if e.raw_object {
        (
            quote! {
                #[derive(Clone, PartialEq, Eq)]
                pub struct #ty(pub ::serde_json::Map<String, ::serde_json::Value>);

                /// Prints the keys of the object only: the content is client data whose meaning
                /// is not known, so it is never logged (R-SEC-1).
                impl ::std::fmt::Debug for #ty {
                    fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                        f.debug_tuple(#ty_name).field(&self.0.keys().collect::<::std::vec::Vec<_>>()).finish()
                    }
                }

                impl<'de> ::serde::Deserialize<'de> for #ty {
                    fn deserialize<D: ::serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                        Ok(Self(match <::serde_json::Value as ::serde::Deserialize>::deserialize(d)? {
                            ::serde_json::Value::Object(map) => map,
                            _ => ::serde_json::Map::new(),
                        }))
                    }
                }

                impl ::serde::Serialize for #ty {
                    fn serialize<S: ::serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                        ::serde::Serialize::serialize(&self.0, s)
                    }
                }
            },
            quote!(),
        )
    } else if fields.is_empty() && e.echoes_request_of.is_none() {
        (
            quote! {
                #derives
                pub struct #ty;

                impl<'de> ::serde::Deserialize<'de> for #ty {
                    fn deserialize<D: ::serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                        ::serde::de::IgnoredAny::deserialize(d)?;
                        Ok(Self)
                    }
                }

                impl ::serde::Serialize for #ty {
                    fn serialize<S: ::serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                        ::serde::ser::SerializeMap::end(::serde::Serializer::serialize_map(s, Some(0))?)
                    }
                }
            },
            quote!(),
        )
    } else {
        let members = fields.iter().map(|f| {
            let (d, a, i, t) = (&f.docs, &f.attrs, &f.ident, &f.ty);
            quote! { #d #a pub #i: #t, }
        });
        let echo = e.echoes_request_of.as_ref().map(|target| {
            let d = doc(&format!(
                "The content of the request `{target}`, copied into the reply by `to_json`."
            ));
            quote! { #d #[serde(skip)] pub echoed_request: ::serde_json::Map<String, ::serde_json::Value>, }
        });
        let to_json = e.echoes_request_of.as_ref().map(|_| {
            quote! {
                /// The reply as JSON: the own keys first, then every key of the request, which
                /// replaces an own key of the same name.
                pub fn to_json(&self) -> Result<::serde_json::Value, ::serde_json::Error> {
                    let mut value = ::serde_json::to_value(self)?;
                    if let ::serde_json::Value::Object(map) = &mut value {
                        for (key, echoed) in &self.echoed_request {
                            map.insert(key.clone(), echoed.clone());
                        }
                    }
                    Ok(value)
                }
            }
        });
        let new = e.direction == Dir::S2C;
        let ctor = if new {
            let args = fields.iter().filter(|f| f.param.fixed.is_none()).map(|f| {
                let (i, t) = (&f.ident, &f.ty);
                quote! { #i: #t }
            });
            let args: Vec<_> = args
                .chain(e.echoes_request_of.as_ref().map(
                    |_| quote! { echoed_request: ::serde_json::Map<String, ::serde_json::Value> },
                ))
                .collect();
            let inits = fields.iter().map(|f| {
                let i = &f.ident;
                match &f.param.fixed {
                    Some(text) => quote! { #i: #text.to_owned() },
                    None => quote! { #i },
                }
            });
            let echo_init = e
                .echoes_request_of
                .as_ref()
                .map(|_| quote!(echoed_request,));
            let no_args = args.is_empty();
            let default = no_args.then(|| {
                quote! { impl Default for #ty { fn default() -> Self { Self::new() } } }
            });
            // A reply has as many keys as the client reads; one argument each.
            let many = (args.len() > CLIPPY_ARGUMENTS_MAX).then(|| {
                quote! { #[allow(clippy::too_many_arguments, reason = "one argument per key the client reads")] }
            });
            (
                quote! {
                    /// A reply with the fixed keys set.
                    #many
                    pub fn new(#(#args),*) -> Self { Self { #(#inits,)* #echo_init } }
                },
                default,
            )
        } else {
            (quote!(), None)
        };
        let (ctor_tokens, default) = ctor;
        let mut shown: Vec<_> = fields
            .iter()
            .map(|f| {
                (
                    f.ident.clone(),
                    Shown::of(f.param.secret, f.param.sensitive),
                )
            })
            .collect();
        // The copied request is client data of unknown meaning: its keys only.
        if e.echoes_request_of.is_some() {
            shown.push((format_ident!("echoed_request"), Shown::Keys));
        }
        let (debug, debug_impl) = debug_parts(&ty, &shown);
        let derives = quote!(#[derive(#debug Clone, PartialEq, Eq)]);
        // What the client sends is read from a JSON object only (R-PROTO-7): serde's derived
        // `Deserialize` would also read a JSON array of the values in field order.
        let (serde_derives, object_only) =
            if e.direction == Dir::C2S && e.echoes_request_of.is_none() {
                (
                    quote!(#[derive(::serde::Serialize)]),
                    Some(object_only_deserialize(&ty, &fields)),
                )
            } else {
                (
                    quote!(#[derive(::serde::Serialize, ::serde::Deserialize)]),
                    None,
                )
            };
        (
            quote! {
                #derives
                #serde_derives
                pub struct #ty { #(#members)* #echo }
                #debug_impl
                #object_only
                #default
            },
            quote! { #ctor_tokens #to_json },
        )
    };
    Ok(quote! {
        #(#objects)*
        #docs
        #def

        impl #ty {
            #consts
            #body
        }
    })
}

pub(super) fn module(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let services = services(m)?;
    let events = m
        .catalog
        .socketio_events
        .iter()
        .map(event)
        .collect::<Result<Vec<_>, _>>()?;
    let infos = m.catalog.socketio_events.iter().map(|e| {
        let (service, dir) = (service_variant(e.service), direction(e.direction));
        let (name, wire) = (&e.name, &e.event);
        quote! { EventInfo { service: #service, direction: #dir, name: #name, event: #wire } }
    });
    Ok(quote! {
        #![doc = " Socket.IO side services: the services, their handshake query keys and one payload type per modeled event (JSON, `serde`)."]
        #services
        #(#events)*

        /// Every modeled event of the catalog.
        pub const EVENTS: &[EventInfo] = &[#(#infos),*];
    })
}
