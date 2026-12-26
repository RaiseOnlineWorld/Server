//! TCP messages: one struct per layout, nested structs for its structs and array elements, the
//! `TcpMessage` enum and `decode_tcp`.
//!
//! Type names are the catalog's message names in `UpperCamelCase`, made unique by opcode and
//! direction where two messages share a name (see [`crate::ident::tcp_type_names`]); nested types
//! append the field path. The messages of one opcode are in `tcp/opcode_<id>.rs`.

use std::collections::BTreeMap;

use proc_macro2::{Literal, TokenStream};
use quote::quote;

use super::constants::provenance;
use super::tcp_codec::MessageGen;
use super::{GenError, Model, doc, id};
use crate::ident;
use crate::model::{Cond, ConstValue, Dir, LenSpec, TcpField, TcpMessage, TcpOpcode, TcpTy};

/// Whether a codec can be generated for the fields: every type is resolved.
pub(crate) fn has_codec(fields: &[TcpField]) -> bool {
    fields
        .iter()
        .all(|f| !matches!(f.ty, TcpTy::Unresolved(_) | TcpTy::Unknown(_)) && has_codec(&f.fields))
}

/// Whether any field, at any depth, is a compressed message.
pub(crate) fn has_zlib(fields: &[TcpField]) -> bool {
    fields
        .iter()
        .any(|f| f.ty == TcpTy::ZlibMessage || has_zlib(&f.fields))
}

pub(crate) fn dir_tokens(dir: Dir) -> TokenStream {
    match dir {
        Dir::S2C => quote!(crate::Dir::S2C),
        Dir::C2S => quote!(crate::Dir::C2S),
    }
}

/// Catalog key of a message, as in the documents.
pub(crate) fn message_key(opcode: &TcpOpcode, m: &TcpMessage) -> String {
    let own = crate::kind::message_key(
        m.sub_id.map(i64::from),
        m.direction.as_str(),
        m.when.as_ref(),
    );
    format!("{}/{own}", crate::kind::opcode_key(i64::from(opcode.id)))
}

/// Documentation of a field.
pub(crate) fn field_doc(f: &TcpField) -> String {
    let mut parts = Vec::new();
    if !f.meaning.is_empty() {
        parts.push(f.meaning.clone());
    }
    if let Some(note) = super::redaction_note(f.secret, f.sensitive) {
        parts.push(note.to_owned());
    }
    if let Some(unit) = &f.unit {
        parts.push(format!("Unit: {unit}."));
    }
    if let Some(range) = &f.range {
        parts.push(format!("Range: {range}."));
    }
    if let Some(source) = &f.value_source {
        parts.push(format!("Value source: {source}."));
    }
    if let Some(status) = f.status {
        parts.push(format!("Status: {}.", status.as_str()));
    }
    if let Some(client) = &f.client_name {
        parts.push(format!("Client name: `{client}`."));
    }
    if f.absent {
        parts.push("Not in this client build: never sent.".to_owned());
    }
    if let Some(cond) = &f.cond {
        parts.push(format!("Present when `{cond}`."));
    }
    if parts.is_empty() {
        parts.push(format!("`{}`", f.name));
    }
    parts.join(" ")
}

pub(super) fn modules(m: &Model<'_>) -> Result<Vec<(String, TokenStream)>, GenError> {
    let c = m.catalog;
    let mut files = Vec::new();
    let mut mods = Vec::new();
    let mut variants = Vec::new();
    let mut frames = Vec::new();
    for (o, opcode) in c.tcp.iter().enumerate() {
        let mut items = Vec::new();
        for (i, message) in opcode.sub_opcodes.iter().enumerate() {
            if !has_codec(&message.fields) {
                continue;
            }
            let name = m.tcp_names.get(&(o, i)).cloned().unwrap_or_default();
            items.push(MessageGen::new(opcode, message, &name)?.items()?);
            let ty = id(&name)?;
            let docs = doc(&format!(
                "`{}` ({}).",
                message.name,
                message_key(opcode, message)
            ));
            if let Some(kind) = frame_constant(m, message)? {
                frames.push((ty.clone(), kind));
            }
            variants.push((ty, docs));
        }
        if items.is_empty() {
            continue;
        }
        let module = id(&format!("opcode_{:02x}", opcode.id))?;
        mods.push(quote! { mod #module; pub use #module::*; });
        let docs = super::inner_doc(&format!(
            "Opcode {:#04x} `{}` (group `{}`). {}",
            opcode.id,
            opcode.name,
            opcode.group,
            provenance(&opcode.meta)
        ));
        files.push((
            format!("tcp/opcode_{:02x}.rs", opcode.id),
            quote! { #docs #(#items)* },
        ));
    }
    files.push((
        "tcp/mod.rs".to_owned(),
        dispatch(m, &mods, &variants, &frames)?,
    ));
    Ok(files)
}

/// The frame kind constant (K94 P3) of an s2c message: `TCP_FRAME_TYPE_<MESSAGE>` when the catalog
/// has it as a text constant of `crate::constants`.
fn frame_constant(
    m: &Model<'_>,
    message: &TcpMessage,
) -> Result<Option<proc_macro2::Ident>, GenError> {
    if message.direction != Dir::S2C {
        return Ok(None);
    }
    let name = format!("TCP_FRAME_TYPE_{}", message.name.to_uppercase());
    let known = m.catalog.constants.iter().any(|k| {
        k.name == name && k.module.is_none() && matches!(k.value, Some(ConstValue::Str(_)))
    });
    if known {
        Ok(Some(super::screaming_id(&name)?))
    } else {
        Ok(None)
    }
}

/// The messages of one opcode and direction, by sub-opcode.
struct Route<'c> {
    has_sub: bool,
    by_sub: BTreeMap<Option<u16>, Vec<(&'c TcpMessage, Option<proc_macro2::Ident>)>>,
}

fn dispatch(
    m: &Model<'_>,
    mods: &[TokenStream],
    variants: &[(proc_macro2::Ident, TokenStream)],
    frames: &[(proc_macro2::Ident, proc_macro2::Ident)],
) -> Result<TokenStream, GenError> {
    let c = m.catalog;
    let mut routes: BTreeMap<(u8, Dir), Route<'_>> = BTreeMap::new();
    for (o, opcode) in c.tcp.iter().enumerate() {
        for (i, message) in opcode.sub_opcodes.iter().enumerate() {
            let name = has_codec(&message.fields)
                .then(|| m.tcp_names.get(&(o, i)).cloned())
                .flatten()
                .map(|n| id(&n))
                .transpose()?;
            let route = routes
                .entry((opcode.id, message.direction))
                .or_insert_with(|| Route {
                    has_sub: message.sub_id.is_some(),
                    by_sub: BTreeMap::new(),
                });
            route
                .by_sub
                .entry(message.sub_id)
                .or_default()
                .push((message, name));
        }
    }
    let any_zlib = c
        .tcp
        .iter()
        .flat_map(|o| &o.sub_opcodes)
        .any(|msg| has_codec(&msg.fields) && has_zlib(&msg.fields));
    let depth = if any_zlib {
        quote!(depth)
    } else {
        quote!(_depth)
    };
    let arms = routes.iter().map(|((opcode, dir), route)| {
        let op = Literal::u8_unsuffixed(*opcode);
        let d = dir_tokens(*dir);
        let sub = if route.has_sub { quote!(Some(sub)) } else { quote!(None) };
        let pick = |candidates: &[(&TcpMessage, Option<proc_macro2::Ident>)]| layout_choice(candidates, &sub, route.has_sub, &depth);
        let body = if route.has_sub {
            let sub_arms = route.by_sub.iter().map(|(id_, candidates)| {
                let lit = Literal::u16_unsuffixed(id_.unwrap_or_default());
                let choice = pick(candidates);
                quote! { #lit => #choice, }
            });
            quote! {
                let Some(&sub) = payload.get(1) else {
                    return Err(crate::DecodeError::Truncated { field: "sub_opcode", needed: 1, remaining: 0 });
                };
                match sub {
                    #(#sub_arms)*
                    _ => Err(crate::DecodeError::UnknownLayout { opcode, sub: Some(sub), dir }),
                }
            }
        } else {
            let candidates = route.by_sub.get(&None).map(Vec::as_slice).unwrap_or_default();
            pick(candidates)
        };
        quote! { (#op, #d) => { #body } }
    });
    let arms: Vec<_> = arms.collect();
    let select = if arms.is_empty() {
        quote! { Err(crate::DecodeError::UnknownLayout { opcode, sub: None, dir }) }
    } else {
        quote! {
            match (opcode, dir) {
                #(#arms)*
                _ => Err(crate::DecodeError::UnknownLayout { opcode, sub: None, dir }),
            }
        }
    };
    let variant_defs = variants.iter().map(|(ty, docs)| quote! { #docs #ty(#ty) });
    let encode_arms = variants
        .iter()
        .map(|(ty, _)| quote! { Self::#ty(m) => m.encode(out), });
    let encode_body = if variants.is_empty() {
        quote! { let _ = out; match *self {} }
    } else {
        quote! { match self { #(#encode_arms)* } }
    };
    let frame_arms = frames
        .iter()
        .map(|(ty, kind)| quote! { Self::#ty(_) => Some(crate::constants::#kind), });
    let frame_body = if frames.is_empty() {
        quote! { None }
    } else if frames.len() == variants.len() {
        quote! { match self { #(#frame_arms)* } }
    } else {
        quote! { match self { #(#frame_arms)* _ => None, } }
    };
    Ok(quote! {
        #![doc = " TCP messages at the payload level: opcode, sub-opcode and fields, without framing and"]
        #![doc = " cipher. See the codec rules in the catalog model (`ro_codegen::model::TcpField`)."]
        #(#mods)*

        /// Every TCP message the catalog has a codec for.
        #[derive(Debug, Clone, PartialEq)]
        #[allow(clippy::large_enum_variant, reason = "a decoded message is moved once to its handler; boxing every variant would allocate per message")]
        pub enum TcpMessage { #(#variant_defs,)* }

        impl TcpMessage {
            /// Appends the message; on error `out` is left unchanged.
            pub fn encode(&self, out: &mut Vec<u8>) -> Result<(), crate::EncodeError> { #encode_body }

            /// The catalog frame kind (K94 P3) of an s2c message: the value of its
            /// `constants::TCP_FRAME_TYPE_<MESSAGE>`; `None` for a message without one.
            pub const fn frame_type(&self) -> Option<&'static str> { #frame_body }
        }

        /// Decodes a payload (opcode first) received in direction `dir`: the layout is chosen by
        /// opcode, direction, sub-opcode and `when`.
        pub fn decode_tcp(dir: crate::Dir, payload: &[u8]) -> Result<TcpMessage, crate::DecodeError> {
            decode_tcp_at(dir, payload, 0)
        }

        /// As [`decode_tcp`], for a payload nested `depth` compressed messages deep.
        pub(crate) fn decode_tcp_at(dir: crate::Dir, payload: &[u8], #depth: usize) -> Result<TcpMessage, crate::DecodeError> {
            let Some(&opcode) = payload.first() else {
                return Err(crate::DecodeError::Truncated { field: "opcode", needed: 1, remaining: 0 });
            };
            #select
        }
    })
}

/// Chooses among the layouts of one opcode, direction and sub-opcode.
fn layout_choice(
    candidates: &[(&TcpMessage, Option<proc_macro2::Ident>)],
    sub: &TokenStream,
    has_sub: bool,
    depth: &TokenStream,
) -> TokenStream {
    let call = |name: &Option<proc_macro2::Ident>| match name {
        Some(ty) => {
            quote! { Ok(TcpMessage::#ty(#ty::decode_at(payload, #depth)?)) }
        }
        None => quote! { Err(crate::DecodeError::NoCodec { opcode, sub: #sub, dir }) },
    };
    match candidates {
        [(message, name)] if message.when.is_none() => call(name),
        _ => {
            let first_at: usize = if has_sub { 2 } else { 1 };
            let checks = candidates.iter().map(|(message, name)| {
                let test = message
                    .when
                    .as_ref()
                    .map_or_else(|| quote!(true), when_on_byte);
                let result = call(name);
                quote! { if #test { return #result; } }
            });
            let first_lit = Literal::usize_unsuffixed(first_at);
            quote! {{
                let Some(&first) = payload.get(#first_lit) else {
                    return Err(crate::DecodeError::Truncated { field: "first field", needed: 1, remaining: 0 });
                };
                let first = Some(i128::from(first));
                #(#checks)*
                Err(crate::DecodeError::UnknownLayout { opcode, sub: #sub, dir })
            }}
        }
    }
}

/// A `when` condition evaluated on the first byte, bound as `first: Option<i128>`.
fn when_on_byte(when: &Cond) -> TokenStream {
    super::tcp_codec::cond_tokens(when, &|_| quote!(first))
}

/// Whether the field is a struct whose byte length is a field of its list.
pub(crate) fn is_sized_by_field(f: &TcpField) -> bool {
    matches!(f.ty, TcpTy::Struct(_)) && matches!(f.len, Some(LenSpec::Field(_)))
}

/// The type name of a nested struct or array element.
pub(crate) fn nested_name(message_type: &str, path: &[&TcpField]) -> String {
    ident::nested_type_name(message_type, path)
}
