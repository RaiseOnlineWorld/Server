//! `[[struct]]` records and RPC parameter structs with their bit-level codecs, and the RPC table.
//!
//! RPC parameters follow `FRepLayout::SendPropertiesForRPC` (`RepLayout.cpp`): every parameter
//! that is not a `bool` has a bit that says whether it is sent; a parameter that is not sent has its
//! default (zero) value, and the engine sends one only when it differs from the default. So such a
//! parameter is an `Option`, and `None` is the clear bit. A `bool` parameter is just its bit.
//! Struct members have no such bits.
//!
//! Every parameter struct also implements `ro_protocol::rpcs::Rpc` (the trait lives in the
//! hand-written `rep` runtime): `INFO` is its row of the RPC table, and `write_params` /
//! `read_params` are the writer and reader the replication layer uses, with the engine's send rules
//! and the object reference hooks of `RepContext`.

use std::collections::BTreeMap;

use proc_macro2::{Literal, TokenStream};
use quote::quote;

use super::constants::provenance;
use super::rep_codec::{has_codec, read_expr, rust_type, write_stmts};

use super::{GenError, Model, Shown, camel_id, debug_parts, doc, id, redaction_note, snake_id};
use crate::ident;
use crate::model::{Catalog, Dir, RepTy, Rpc, RpcKind, RpcParam};

fn param_doc(p: &RpcParam) -> String {
    let mut parts = Vec::new();
    if !p.meaning.is_empty() {
        parts.push(p.meaning.clone());
    }
    parts.push(format!(
        "Client name: `{}`, type `{}`.",
        p.client_name.as_ref().unwrap_or(&p.name),
        p.ty
    ));
    if let Some(note) = redaction_note(p.secret, p.sensitive) {
        parts.push(note.to_owned());
    }
    if let Some(unit) = &p.unit {
        parts.push(format!("Unit: {unit}."));
    }
    if let Some(range) = &p.range {
        parts.push(format!("Range: {range}."));
    }
    if let Some(source) = &p.value_source {
        parts.push(format!("Value source: {source}."));
    }
    if let Some(status) = p.status {
        parts.push(format!("Status: {}.", status.as_str()));
    }
    parts.join(" ")
}

pub(super) fn structs(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let c = m.catalog;
    let mut items = Vec::new();
    for s in &c.structs {
        if !s.fields.iter().all(|f| has_codec(c, &f.ty)) {
            continue;
        }
        let ty = camel_id(&s.name)?;
        let docs = doc(&format!("Struct `{}`. {}", s.name, provenance(&s.meta)));
        let mut members = Vec::new();
        let mut shown = Vec::new();
        let mut reads = Vec::new();
        let mut writes = Vec::new();
        for f in &s.fields {
            let name = snake_id(&f.name)?;
            shown.push((name.clone(), Shown::of(f.secret, f.sensitive)));
            let t = rust_type(&f.ty)?;
            let fdoc = doc(&param_doc(f));
            let p = format!("{}.{}", s.name, f.name);
            members.push(quote! { #fdoc pub #name: #t, });
            let read = read_expr(c, &f.ty, f.bits, &p)?;
            reads.push(quote! { #name: #read, });
            let write = write_stmts(&f.ty, f.bits, &quote!(x), &p);
            writes.push(quote! {{ let x = &self.#name; #write }});
        }
        let (r, w) = if s.fields.is_empty() {
            (quote!(_r), quote!(_w))
        } else {
            (quote!(r), quote!(w))
        };
        let (debug, debug_impl) = debug_parts(&ty, &shown);
        items.push(quote! {
            #docs
            #[derive(#debug Clone, PartialEq)]
            pub struct #ty { #(#members)* }
            #debug_impl

            impl crate::bits::BitCodec for #ty {
                fn read(#r: &mut ::ro_bitstream::BitReader<'_>, _field: &'static str) -> Result<Self, crate::DecodeError> {
                    Ok(Self { #(#reads)* })
                }
                fn write(&self, #w: &mut ::ro_bitstream::BitWriter, _field: &'static str) -> Result<(), crate::EncodeError> {
                    #(#writes)*
                    Ok(())
                }
            }
        });
    }
    Ok(quote! {
        #![doc = " Structs of replicated fields and RPC parameters (`[[struct]]`), member by member."]
        #![doc = " A struct with a member type that has no codec is not generated."]
        #(#items)*
    })
}

/// Whether every parameter of the RPC has a codec.
pub(crate) fn rpc_has_codec(m: &Model<'_>, rpc: &Rpc) -> bool {
    rpc.params.iter().all(|p| has_codec(m.catalog, &p.ty))
}

pub(super) fn rpcs(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let c = m.catalog;
    let mut classes: BTreeMap<&str, Vec<TokenStream>> = BTreeMap::new();
    let mut table = Vec::new();
    for rpc in &c.rpcs {
        let codec = rpc_has_codec(m, rpc);
        table.push(info(rpc, codec));
        if codec {
            classes.entry(&rpc.class).or_default().push(params(m, rpc)?);
        }
    }
    let mut modules = Vec::new();
    for (class, items) in classes {
        let module = snake_id(class)?;
        let docs = super::inner_doc(&format!("RPC parameters of `{class}`."));
        modules.push(quote! { pub mod #module { #docs #(#items)* } });
    }
    Ok(quote! {
        #![doc = " RPC parameter structs, one module per class, and the table of all RPCs. A parameter that"]
        #![doc = " is not a `bool` is an `Option`: `None` is not sent and means the default value."]
        pub use crate::rep::Rpc;

        #(#modules)*

        /// Every RPC of the catalog, also those without a parameter codec.
        pub const RPCS: &[crate::tables::RpcInfo] = &[#(#table),*];
    })
}

fn info(rpc: &Rpc, codec: bool) -> TokenStream {
    let class = &rpc.class;
    let name = rpc.client_name.as_ref().unwrap_or(&rpc.name);
    let index = match rpc.index {
        Some(i) => {
            let i = Literal::u16_unsuffixed(i);
            quote!(Some(#i))
        }
        None => quote!(None),
    };
    let direction = match rpc.direction {
        Dir::S2C => quote!(crate::Dir::S2C),
        Dir::C2S => quote!(crate::Dir::C2S),
    };
    let kind = match rpc.kind {
        Some(RpcKind::Server) => quote!(Some(crate::tables::RpcKind::Server)),
        Some(RpcKind::Client) => quote!(Some(crate::tables::RpcKind::Client)),
        Some(RpcKind::Multicast) => quote!(Some(crate::tables::RpcKind::Multicast)),
        None => quote!(None),
    };
    let reliable = match rpc.reliable {
        Some(b) => quote!(Some(#b)),
        None => quote!(None),
    };
    quote! {
        crate::tables::RpcInfo {
            class: #class,
            name: #name,
            index: #index,
            direction: #direction,
            kind: #kind,
            reliable: #reliable,
            has_codec: #codec,
        }
    }
}

/// Whether a value of the type is a `UScriptStruct` in the engine. `FStructProperty::Identical`
/// against the null comparand of `FRepLayout::SendPropertiesForRPC` is always false
/// (`UScriptStruct::CompareScriptStruct`, UE 5.8.2 `CoreUObject/Private/UObject/Class.cpp:3663-3669`),
/// so such a parameter is always sent.
fn is_engine_struct(ty: &RepTy) -> bool {
    match ty {
        RepTy::Struct(_)
        | RepTy::Vector
        | RepTy::Vector2d
        | RepTy::VectorQ
        | RepTy::VectorQ10
        | RepTy::VectorQ100
        | RepTy::VectorQNormal
        | RepTy::Rotator
        | RepTy::Quat
        | RepTy::DateTime
        | RepTy::UniqueNetId
        | RepTy::RepMovement
        | RepTy::RootMotionSourceGroup
        | RepTy::ServerMovePackedBits
        | RepTy::MoveResponsePackedBits
        | RepTy::LevelVisibilityTransactionId
        | RepTy::LevelVisibilityInfo => true,
        RepTy::Int(_)
        | RepTy::Enum(_)
        | RepTy::Array(_)
        | RepTy::Bool
        | RepTy::F32
        | RepTy::F64
        | RepTy::FString
        | RepTy::FName
        | RepTy::Object
        | RepTy::FTextSource
        | RepTy::SoftObjectPath
        | RepTy::Unresolved(_)
        | RepTy::Unknown(_) => false,
    }
}

/// An expression that is true when the value `x` (a reference) equals the zero value the engine
/// compares an RPC parameter with (`Identical_InContainer(Data, nullptr)`): 0, `0.0` (also `-0.0`),
/// the empty string, `NAME_None`, the null object, the empty array. `None` for a type that is always
/// sent.
fn zero_check(ty: &RepTy) -> Option<TokenStream> {
    Some(match ty {
        RepTy::Int(_) => quote!(*x == 0),
        RepTy::Enum(_) => quote!(u64::from(*x) == 0),
        RepTy::F32 => quote!(crate::rep::float_is_zero(f64::from(*x))),
        RepTy::F64 => quote!(crate::rep::float_is_zero(*x)),
        RepTy::FString => quote!(x.is_empty()),
        RepTy::FName => quote!(*x == crate::ue::Name::Hardcoded(0)),
        RepTy::Object => quote!(x.net_guid == 0),
        RepTy::Array(_) | RepTy::FTextSource => quote!(x.is_empty()),
        _ => return None,
    })
}

/// Statements that pass every object reference inside the value `x` (a reference of type `ty`)
/// to `ctx.<hook>(reference, p)?`; `None` when the type holds no object reference.
fn object_hooks(
    c: &Catalog,
    ty: &RepTy,
    hook: &TokenStream,
    p: &str,
    depth: usize,
) -> Result<Option<TokenStream>, GenError> {
    if depth > 32 {
        return Err(GenError::Unsupported {
            what: format!("`{p}`: structs nested too deep"),
        });
    }
    Ok(match ty {
        RepTy::Object => Some(quote! { ctx.#hook(x, #p)?; }),
        RepTy::Array(element) => object_hooks(c, element, hook, p, depth + 1)?
            .map(|inner| quote! { for x in x.iter() { #inner } }),
        RepTy::Struct(name) => {
            let Some(s) = c.structs.iter().find(|s| s.name == *name) else {
                return Err(GenError::Unsupported {
                    what: format!("`{p}`: struct `{name}` is not in the catalog"),
                });
            };
            let mut members = Vec::new();
            for f in &s.fields {
                let path = format!("{p}.{}", f.name);
                if let Some(inner) = object_hooks(c, &f.ty, hook, &path, depth + 1)? {
                    let member = snake_id(&f.name)?;
                    members.push(quote! {{ let x = &x.#member; #inner }});
                }
            }
            (!members.is_empty()).then(|| quote! { #(#members)* })
        }
        _ => None,
    })
}

/// The `Rpc` implementation of a parameter struct: its table row, the writer with the engine's
/// send rules (`FRepLayout::SendPropertiesForRPC`, UE 5.8.2 `Engine/Private/RepLayout.cpp:7046-7076`)
/// and the reader, both with the object reference hooks.
fn rpc_impl(m: &Model<'_>, rpc: &Rpc, ty: &proc_macro2::Ident) -> Result<TokenStream, GenError> {
    let c = m.catalog;
    // The same row as in `RPCS`, written out: a const index into the table would trip the crate's
    // indexing lint.
    let row = info(rpc, true);
    let written = quote!(object_written);
    let read = quote!(object_read);
    let mut unset_checks = Vec::new();
    let mut write_hooks = Vec::new();
    let mut read_hooks = Vec::new();
    let mut writes = Vec::new();
    for p in &rpc.params {
        let name = snake_id(&p.name)?;
        let path = format!("{}.{}", rpc.name, p.name);
        let write = write_stmts(&p.ty, p.bits, &quote!(x), &path);
        if p.ty == RepTy::Bool {
            writes.push(quote! { w.write_bit(self.#name); });
            continue;
        }
        if let Some(hooks) = object_hooks(c, &p.ty, &written, &path, 0)? {
            write_hooks.push(quote! { if let Some(x) = &self.#name { #hooks } });
        }
        if let Some(hooks) = object_hooks(c, &p.ty, &read, &path, 0)? {
            read_hooks.push(quote! { if let Some(x) = &value.#name { #hooks } });
        }
        if is_engine_struct(&p.ty) {
            unset_checks.push(quote! {
                if self.#name.is_none() {
                    return Err(crate::EncodeError::Unset { field: #path });
                }
            });
            writes.push(quote! {{
                let x = self.#name.as_ref().ok_or(crate::EncodeError::Unset { field: #path })?;
                w.write_bit(true);
                #write
            }});
        } else {
            let zero = zero_check(&p.ty).ok_or_else(|| GenError::UnsupportedType {
                ty: p.ty.to_string(),
            })?;
            writes.push(quote! {
                match &self.#name {
                    Some(x) if #zero => w.write_bit(false),
                    Some(x) => {
                        w.write_bit(true);
                        #write
                    }
                    None => w.write_bit(false),
                }
            });
        }
    }
    let ctx_w = if write_hooks.is_empty() {
        quote!(_ctx)
    } else {
        quote!(ctx)
    };
    let ctx_r = if read_hooks.is_empty() {
        quote!(_ctx)
    } else {
        quote!(ctx)
    };
    let w = if writes.is_empty() {
        quote!(_w)
    } else {
        quote!(w)
    };
    Ok(quote! {
        impl crate::rep::Rpc for #ty {
            const INFO: &'static crate::tables::RpcInfo = &#row;

            fn write_params(
                &self,
                out: &mut ::ro_bitstream::BitWriter,
                #ctx_w: &mut dyn crate::rep::RepContext,
            ) -> Result<(), crate::EncodeError> {
                #(#unset_checks)*
                #(#write_hooks)*
                let mut scratch = ::ro_bitstream::BitWriter::new();
                {
                    let #w = &mut scratch;
                    #(#writes)*
                }
                out.append(&scratch);
                Ok(())
            }

            fn read_params(
                r: &mut ::ro_bitstream::BitReader<'_>,
                #ctx_r: &mut dyn crate::rep::RepContext,
            ) -> Result<Self, crate::DecodeError> {
                let value = Self::decode(r)?;
                #(#read_hooks)*
                Ok(value)
            }
        }
    })
}

fn params(m: &Model<'_>, rpc: &Rpc) -> Result<TokenStream, GenError> {
    let c = m.catalog;
    let camel = ident::camel(&rpc.name).map_err(|e| GenError::Unsupported {
        what: format!("`{}` {e}", rpc.name),
    })?;
    let ty = id(&format!("{camel}Params"))?;
    let docs = doc(&format!(
        "Parameters of `{}.{}` ({}). {}\ncatalog: rpc `{}.{}`",
        rpc.class,
        rpc.name,
        rpc.direction.as_str(),
        provenance(&rpc.meta),
        rpc.class,
        rpc.name
    ));
    let mut members = Vec::new();
    let mut shown = Vec::new();
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    for p in &rpc.params {
        let name = snake_id(&p.name)?;
        shown.push((name.clone(), Shown::of(p.secret, p.sensitive)));
        let t = rust_type(&p.ty)?;
        let pdoc = doc(&param_doc(p));
        let path = format!("{}.{}", rpc.name, p.name);
        let read = read_expr(c, &p.ty, p.bits, &path)?;
        let write = write_stmts(&p.ty, p.bits, &quote!(x), &path);
        if p.ty == RepTy::Bool {
            members.push(quote! { #pdoc pub #name: bool, });
            reads.push(quote! { #name: #read, });
            writes.push(quote! { w.write_bit(self.#name); });
        } else {
            members.push(quote! { #pdoc pub #name: Option<#t>, });
            reads.push(quote! {
                #name: if crate::bits::read_present(r, #path)? { Some(#read) } else { None },
            });
            writes.push(quote! {
                w.write_bit(self.#name.is_some());
                if let Some(x) = &self.#name { #write }
            });
        }
    }
    let class = &rpc.class;
    // The client's function name; `name` may be a catalog rename for a unique identifier.
    let rpc_name = rpc.client_name.as_ref().unwrap_or(&rpc.name);
    let (r, w) = if rpc.params.is_empty() {
        (quote!(_r), quote!(_w))
    } else {
        (quote!(r), quote!(w))
    };
    let rpc_impl = rpc_impl(m, rpc, &ty)?;
    let (debug, debug_impl) = debug_parts(&ty, &shown);
    // Every member is a `bool` or an `Option`, so the empty call is the default: a test can write the call of a
    // parameter one client build has and another lacks (`Server_CraftingStart` since 17.0.1) for both.
    Ok(quote! {
        #docs
        #[derive(#debug Clone, Default, PartialEq)]
        pub struct #ty { #(#members)* }
        #debug_impl

        impl #ty {
            /// The class the RPC is called on.
            pub const CLASS: &'static str = #class;
            /// The function name.
            pub const NAME: &'static str = #rpc_name;

            /// Reads the parameters; the rest of the stream is left to the caller.
            pub fn decode(#r: &mut ::ro_bitstream::BitReader<'_>) -> Result<Self, crate::DecodeError> {
                Ok(Self { #(#reads)* })
            }

            /// Appends the parameters in their raw form: the send bit is `is_some()`. A server writes
            /// RPCs with `Rpc::write_params`, which applies the engine's send rules (a zero
            /// parameter is not sent, a struct always is); the two differ for `Some(zero)` and for an
            /// unset struct. On error nothing is written.
            pub fn encode(&self, out: &mut ::ro_bitstream::BitWriter) -> Result<(), crate::EncodeError> {
                let mut scratch = ::ro_bitstream::BitWriter::new();
                self.write(&mut scratch)?;
                out.append(&scratch);
                Ok(())
            }

            fn write(&self, #w: &mut ::ro_bitstream::BitWriter) -> Result<(), crate::EncodeError> {
                #(#writes)*
                Ok(())
            }
        }

        #rpc_impl
    })
}
