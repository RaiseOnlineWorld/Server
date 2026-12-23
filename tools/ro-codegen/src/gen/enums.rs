//! One Rust enum per catalog enum, with conversions from and to every integer type it is used with
//! on the wire.
//!
//! - The first name of a value is the variant, later names with the same value are associated
//!   constants; the `_MAX` entry is not generated (see `EnumDef::values`).
//! - The representation is `underlying`, or else the smallest integer type that holds every value.
//! - `TryFrom<W>` (the error is the rejected value) and `From<Enum> for W` exist for the
//!   representation and for every wire type the enum is used with: the integer type of a TCP field,
//!   `u64` for replicated fields and parameters.
//! - The enums are spread over [`GROUPS`] files by a hash of their name, so that adding an enum
//!   changes one file and no file grows without bound.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{Literal, TokenStream};
use quote::quote;

use super::constants::provenance;
use super::{GenError, Model, camel_id, doc, fixed, id, screaming_id};
use crate::ident::scope_free;
use crate::model::{Catalog, EnumDef, IntTy, RepTy, TcpField};

/// Number of files the enums are spread over.
pub(crate) const GROUPS: u64 = 16;

/// The file group of an enum: FNV-1a of its name, so the result is stable across platforms and
/// toolchains.
fn group(name: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash % GROUPS
}

/// The integer types each enum is used with on the wire, by enum name.
pub(crate) fn wire_types(c: &Catalog) -> BTreeMap<&str, BTreeSet<IntTy>> {
    fn tcp<'c>(fields: &'c [TcpField], out: &mut BTreeMap<&'c str, BTreeSet<IntTy>>) {
        for f in fields {
            if let (Some(e), crate::model::TcpTy::Int(int)) = (&f.enum_name, &f.ty) {
                out.entry(e).or_default().insert(*int);
            }
            tcp(&f.fields, out);
        }
    }
    let mut out: BTreeMap<&str, BTreeSet<IntTy>> = BTreeMap::new();
    for m in c.tcp.iter().flat_map(|o| &o.sub_opcodes) {
        tcp(&m.fields, &mut out);
    }
    let rep = c
        .udp_classes
        .iter()
        .flat_map(|k| k.fields.iter().map(|f| &f.ty));
    let params = c.rpcs.iter().flat_map(|r| r.params.iter().map(|p| &p.ty));
    let members = c
        .structs
        .iter()
        .flat_map(|s| s.fields.iter().map(|f| &f.ty));
    for ty in rep.chain(params).chain(members) {
        if let RepTy::Enum(e) = ty.element() {
            out.entry(e).or_default().insert(IntTy::U64);
        }
    }
    for f in c.packets.iter().flat_map(|r| &r.fields) {
        if let (Some(e), Some(int)) = (&f.enum_name, super::packet::carrier(f)) {
            out.entry(e).or_default().insert(int);
        }
    }
    out
}

/// The representation of an enum.
pub(crate) fn repr(e: &EnumDef) -> IntTy {
    if let Some(int) = e.underlying {
        return int;
    }
    let values = e.wire_values();
    let candidates = [
        IntTy::U8,
        IntTy::U16,
        IntTy::U32,
        IntTy::U64,
        IntTy::I8,
        IntTy::I16,
        IntTy::I32,
        IntTy::I64,
    ];
    candidates
        .into_iter()
        .find(|int| values.iter().all(|v| int.contains(v.value)))
        .unwrap_or(IntTy::I64)
}

/// The Rust type of an integer type.
pub(crate) fn int_type(int: IntTy) -> TokenStream {
    let name = fixed(int.as_str());
    quote!(#name)
}

/// The Rust path of a catalog enum.
pub(crate) fn enum_path(name: &str) -> Result<TokenStream, GenError> {
    let ty = camel_id(name)?;
    Ok(quote!(crate::generated::enums::#ty))
}

pub(super) fn modules(m: &Model<'_>) -> Result<Vec<(String, TokenStream)>, GenError> {
    let used = wire_types(m.catalog);
    let mut groups: BTreeMap<u64, Vec<TokenStream>> = BTreeMap::new();
    for e in &m.catalog.enums {
        let types = used.get(e.name.as_str()).cloned().unwrap_or_default();
        groups
            .entry(group(&e.name))
            .or_default()
            .push(enum_item(e, &types)?);
    }
    let mut files = Vec::new();
    let mut mods = Vec::new();
    for (g, items) in groups {
        let module = id(&format!("group_{g:02}"))?;
        mods.push(quote! { mod #module; pub use #module::*; });
        files.push((
            format!("enums/group_{g:02}.rs"),
            quote! {
                #![doc = " Enums of the catalog, part of the `enums` module."]
                #(#items)*
            },
        ));
    }
    files.push((
        "enums/mod.rs".to_owned(),
        quote! {
            #![doc = " The enums of the catalog. The first name of a value is the variant, later names with"]
            #![doc = " the same value are associated constants; the `_MAX` entry is not generated."]
            #(#mods)*
        },
    ));
    Ok(files)
}

fn enum_item(e: &EnumDef, used: &BTreeSet<IntTy>) -> Result<TokenStream, GenError> {
    let name = camel_id(&e.name)?;
    let repr = repr(e);
    let mut variants: Vec<(proc_macro2::Ident, i64, &str)> = Vec::new();
    let mut aliases = Vec::new();
    for v in e.wire_values() {
        let short = scope_free(&v.name);
        match variants.iter().find(|(_, value, _)| *value == v.value) {
            Some((target, _, _)) => {
                let alias = screaming_id(short)?;
                let docs = doc(&format!("`{}`: the same value as `{target}`.", v.name));
                aliases.push(quote! { #docs pub const #alias: Self = Self::#target; });
            }
            None => variants.push((camel_id(short)?, v.value, &v.name)),
        }
    }
    let mut docs_text = format!("`{}`", e.name);
    if let Some(client) = &e.client_name {
        docs_text.push_str(&format!(" (client: `{client}`)"));
    }
    docs_text.push_str(&format!(". {}", provenance(&e.meta)));
    let docs = doc(&docs_text);
    let defs = variants.iter().map(|(v, value, original)| {
        let value = Literal::i64_unsuffixed(*value);
        let docs = doc(&format!("`{original}`"));
        quote! { #docs #v = #value }
    });
    let repr_attr = if variants.is_empty() {
        quote!()
    } else {
        let r = int_type(repr);
        quote!(#[repr(#r)])
    };
    let mut types = used.clone();
    types.insert(repr);
    let conversions = types.iter().map(|int| {
        let w = int_type(*int);
        let from_arms = variants.iter().map(|(v, value, _)| {
            let value = Literal::i64_unsuffixed(*value);
            quote! { #value => Ok(Self::#v), }
        });
        let to_arms = variants.iter().map(|(v, value, _)| {
            let value = Literal::i64_unsuffixed(*value);
            quote! { #name::#v => #value, }
        });
        let try_body = if variants.is_empty() {
            quote! { Err(value) }
        } else {
            quote! { match value { #(#from_arms)* other => Err(other), } }
        };
        quote! {
            impl TryFrom<#w> for #name {
                type Error = #w;
                fn try_from(value: #w) -> Result<Self, #w> { #try_body }
            }
            impl From<#name> for #w {
                fn from(value: #name) -> Self { match value { #(#to_arms)* } }
            }
        }
    });
    let alias_impl = if aliases.is_empty() {
        quote!()
    } else {
        quote! { impl #name { #(#aliases)* } }
    };
    let defs: Vec<_> = defs.collect();
    Ok(quote! {
        #docs
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #repr_attr
        pub enum #name { #(#defs,)* }
        #alias_impl
        #(#conversions)*
    })
}
