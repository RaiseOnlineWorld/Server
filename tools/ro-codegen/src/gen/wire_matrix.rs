//! `matrix.rs`: the implementation matrix (K112) as lookup tables for the development wire log
//! (plan Task 41), and the parameter views of every RPC with a codec.
//!
//! - `RECORDS`: every message record, sorted by record id, with its `impl`, `phase` and whether a
//!   field is marked `secret` or `sensitive` (`MatrixRecord::redacted`). Empty for a catalog
//!   without matrix settings.
//! - `RPC_RECORDS`: `(class, client function name, record id)`, sorted by class and name: the RPC
//!   name on the wire is the client's, the record id uses the catalog name.
//! - `SOCKETIO_RECORDS`: `(service, direction, wire event name, record id)`, sorted.
//! - `TCP_RECORDS`: `(opcode, direction, sub-opcode, record id)` of every TCP layout, sorted: the
//!   records a payload that does not decode may be, from its first bytes (G-Q-63).
//! - `tcp_record`: the record id of a decoded TCP message.
//! - `socketio_record_of`: the record id of a Socket.IO payload type.
//! - `rpc_view`: decodes the parameters of an RPC by class and client function name into a
//!   `ParamsView`: a member marked `secret` or `sensitive` is `Redacted`, a `u8` array is its
//!   bytes, any other array its element label and count, every other value its `Debug` text (a
//!   struct's redacting `Debug`, Task 39c).
//!
//! The runtime types live in the hand-written `ro_protocol::matrix`.

use proc_macro2::{Literal, TokenStream};
use quote::quote;

use super::rpcs::rpc_has_codec;
use super::tcp::{dir_tokens, has_codec as tcp_has_codec};
use super::{GenError, Model, camel_id, id, snake_id};
use crate::ident;
use crate::kind::{event_key, rpc_key};
use crate::matrix::records;
use crate::model::{ImplState, IntTy, RepTy};

pub(super) fn module(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let records = record_table(m)?;
    let rpc_records = rpc_table(m)?;
    let socketio_records = socketio_table(m)?;
    let tcp_records = tcp_table(m)?;
    let tcp = tcp_record(m)?;
    let view = rpc_view(m)?;
    let socketio_types = socketio_type_record(m)?;
    Ok(quote! {
        #![doc = " The implementation matrix (K112) as lookup tables for the development wire log (plan"]
        #![doc = " Task 41), and the parameter views of every RPC with a codec. The types and the lookups are"]
        #![doc = " in `crate::matrix`."]
        /// Every message record, sorted by record id.
        pub const RECORDS: &[crate::matrix::MatrixEntry] = &[#(#records),*];

        /// `(class, client function name, record id)` of every RPC, sorted by class and name.
        pub const RPC_RECORDS: &[(&str, &str, &str)] = &[#(#rpc_records),*];

        /// `(service, direction, wire event name, record id)` of every Socket.IO event, sorted.
        pub const SOCKETIO_RECORDS: &[(&str, &str, &str, &str)] = &[#(#socketio_records),*];

        /// `(opcode, direction, sub-opcode, record id)` of every TCP message layout, sorted. Layouts
        /// that share opcode, direction and sub-opcode are told apart by `when`.
        pub const TCP_RECORDS: &[(u8, crate::Dir, Option<u8>, &str)] = &[#(#tcp_records),*];

        #tcp

        #socketio_types

        #view
    })
}

fn record_table(m: &Model<'_>) -> Result<Vec<TokenStream>, GenError> {
    let c = m.catalog;
    if c.matrix.is_none() {
        return Ok(Vec::new());
    }
    let mut all = records(c);
    all.sort_by(|a, b| a.id.cmp(&b.id));
    let mut out = Vec::with_capacity(all.len());
    for r in all {
        let (Some(phase), Some(state)) = (r.phase, r.impl_state) else {
            return Err(GenError::Unsupported {
                what: format!("matrix record `{}` has no `phase` or `impl`", r.id),
            });
        };
        let state = match state {
            ImplState::None => quote!(crate::matrix::Impl::None),
            ImplState::Stub => quote!(crate::matrix::Impl::Stub),
            ImplState::Implemented => quote!(crate::matrix::Impl::Implemented),
        };
        let record = r.id;
        let phase = Literal::u8_unsuffixed(phase);
        let (redacted, unvetted, others) = (r.redacted, r.unvetted, r.others);
        out.push(quote! {
            crate::matrix::MatrixEntry {
                id: #record,
                impl_state: #state,
                phase: #phase,
                redacted: #redacted,
                unvetted: #unvetted,
                others: #others,
            }
        });
    }
    Ok(out)
}

fn rpc_table(m: &Model<'_>) -> Result<Vec<TokenStream>, GenError> {
    let mut rows: Vec<(&str, &str, String)> = m
        .catalog
        .rpcs
        .iter()
        .map(|r| {
            let wire = r.client_name.as_deref().unwrap_or(&r.name);
            (
                r.class.as_str(),
                wire,
                format!("rpc:{}", rpc_key(&r.class, &r.name)),
            )
        })
        .collect();
    rows.sort();
    // The lookup binary-searches the key: one key with two records could find the wrong one, and
    // so the wrong redaction (fail open). Refused (Task 41 fix round 1, M2).
    if let Some(pair) = rows
        .windows(2)
        .find(|w| w[0].0 == w[1].0 && w[0].1 == w[1].1)
    {
        return Err(GenError::Unsupported {
            what: format!(
                "two RPC records share the wire-log key ({}, {}): {} and {}",
                pair[0].0, pair[0].1, pair[0].2, pair[1].2
            ),
        });
    }
    Ok(rows
        .into_iter()
        .map(|(class, name, record)| quote! { (#class, #name, #record) })
        .collect())
}

fn socketio_table(m: &Model<'_>) -> Result<Vec<TokenStream>, GenError> {
    let mut rows: Vec<(&str, &str, &str, String)> = m
        .catalog
        .socketio_events
        .iter()
        .map(|e| {
            let service = e.service.as_str();
            let dir = e.direction.as_str();
            (
                service,
                dir,
                e.event.as_str(),
                format!("socketio:{}", event_key(service, dir, &e.name)),
            )
        })
        .collect();
    rows.sort();
    // The c2s lookup goes by wire event name: two c2s records of one service and event could find
    // the wrong record (M2). The server's replies share names (`message`) and are found by their
    // payload type instead (`socketio_record_of`).
    if let Some(pair) = rows
        .windows(2)
        .find(|w| w[0].1 == "c2s" && w[0].0 == w[1].0 && w[0].1 == w[1].1 && w[0].2 == w[1].2)
    {
        return Err(GenError::Unsupported {
            what: format!(
                "two c2s Socket.IO records share the wire-log key ({}, {}): {} and {}",
                pair[0].0, pair[0].2, pair[0].3, pair[1].3
            ),
        });
    }
    Ok(rows
        .into_iter()
        .map(|(service, dir, event, record)| quote! { (#service, #dir, #event, #record) })
        .collect())
}

/// `TCP_RECORDS`: every TCP layout, with or without a codec, by its key. The wire log looks up a c2s
/// payload that does not decode here (G-Q-63): it names the record when one layout has the key, and
/// writes no bytes when any of them has a `secret` field.
fn tcp_table(m: &Model<'_>) -> Result<Vec<TokenStream>, GenError> {
    let mut rows = Vec::new();
    for opcode in &m.catalog.tcp {
        for message in &opcode.sub_opcodes {
            let record = format!("tcp:{:#04x}:{}", opcode.id, message.name);
            let sub = match message.sub_id {
                None => None,
                Some(sub) => Some(u8::try_from(sub).map_err(|_| GenError::Unsupported {
                    what: format!("TCP record `{record}` has a sub-opcode above one byte"),
                })?),
            };
            rows.push((opcode.id, message.direction, sub, record));
        }
    }
    rows.sort();
    Ok(rows
        .into_iter()
        .map(|(opcode, dir, sub, record)| {
            let opcode = Literal::u8_unsuffixed(opcode);
            let dir = dir_tokens(dir);
            let sub = match sub {
                Some(sub) => {
                    let sub = Literal::u8_unsuffixed(sub);
                    quote!(Some(#sub))
                }
                None => quote!(None),
            };
            quote! { (#opcode, #dir, #sub, #record) }
        })
        .collect())
}

fn tcp_record(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let c = m.catalog;
    let mut arms = Vec::new();
    for (o, opcode) in c.tcp.iter().enumerate() {
        for (i, message) in opcode.sub_opcodes.iter().enumerate() {
            if !tcp_has_codec(&message.fields) {
                continue;
            }
            let Some(name) = m.tcp_names.get(&(o, i)) else {
                continue;
            };
            let ty = id(name)?;
            let record = format!("tcp:{:#04x}:{}", opcode.id, message.name);
            arms.push(quote! { crate::TcpMessage::#ty(_) => #record, });
        }
    }
    let body = if arms.is_empty() {
        quote! { match *msg {} }
    } else {
        quote! { match msg { #(#arms)* } }
    };
    Ok(quote! {
        /// The record id of a decoded TCP message.
        pub fn tcp_record(msg: &crate::TcpMessage) -> &'static str { #body }
    })
}

/// `socketio_record_of::<T>()`: the record id of a Socket.IO payload type. Several events share
/// one wire name (the clan replies are all `message`), so a sent payload is known by its type.
fn socketio_type_record(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let mut arms = Vec::new();
    for e in &m.catalog.socketio_events {
        let ty = camel_id(&e.name)?;
        let record = format!(
            "socketio:{}",
            event_key(e.service.as_str(), e.direction.as_str(), &e.name)
        );
        arms.push(quote! {
            if t == ::std::any::TypeId::of::<crate::socketio::#ty>() {
                return Some(#record);
            }
        });
    }
    Ok(quote! {
        /// The record id of the Socket.IO payload type `T`; `None` for any other type.
        pub fn socketio_record_of<T: 'static>() -> Option<&'static str> {
            let t = ::std::any::TypeId::of::<T>();
            #(#arms)*
            let _ = t;
            None
        }
    })
}

/// The label of an array element in a parameter view, derived from the catalog type (not read
/// from the wire): the Unreal property class the type stands for. An enum is `EnumProperty`.
fn element_label(ty: &RepTy) -> &'static str {
    match ty {
        RepTy::Int(IntTy::U8) => "ByteProperty",
        RepTy::Int(IntTy::I8) => "Int8Property",
        RepTy::Int(IntTy::U16) => "UInt16Property",
        RepTy::Int(IntTy::I16) => "Int16Property",
        RepTy::Int(IntTy::U32) => "UInt32Property",
        RepTy::Int(IntTy::I32) => "IntProperty",
        RepTy::Int(IntTy::U64) => "UInt64Property",
        RepTy::Int(IntTy::I64) => "Int64Property",
        RepTy::Enum(_) => "EnumProperty",
        RepTy::Array(_) => "ArrayProperty",
        RepTy::Bool => "BoolProperty",
        RepTy::F32 => "FloatProperty",
        RepTy::F64 => "DoubleProperty",
        RepTy::FString => "StrProperty",
        RepTy::FName => "NameProperty",
        RepTy::Object => "ObjectProperty",
        RepTy::FTextEmpty | RepTy::FTextSource => "TextProperty",
        RepTy::SoftObjectPath => "SoftObjectProperty",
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
        | RepTy::LevelVisibilityInfo => "StructProperty",
        RepTy::Unresolved(_) | RepTy::Unknown(_) => "UnknownProperty",
    }
}

fn rpc_view(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let c = m.catalog;
    let mut arms = Vec::new();
    for rpc in &c.rpcs {
        if !rpc_has_codec(m, rpc) {
            continue;
        }
        let module = snake_id(&rpc.class)?;
        let camel = ident::camel(&rpc.name).map_err(|e| GenError::Unsupported {
            what: format!("`{}` {e}", rpc.name),
        })?;
        let ty = id(&format!("{camel}Params"))?;
        let class = &rpc.class;
        let wire = rpc.client_name.as_ref().unwrap_or(&rpc.name);
        let mut pushes = Vec::new();
        for p in &rpc.params {
            let member = snake_id(&p.name)?;
            let label = p.client_name.as_ref().unwrap_or(&p.name);
            let push = if p.secret || p.sensitive {
                quote! { crate::matrix::ParamView::redacted(#label) }
            } else {
                match (&p.ty, p.ty == RepTy::Bool) {
                    (_, true) => quote! { crate::matrix::ParamView::value(#label, &p.#member) },
                    (RepTy::Array(element), _) if **element == RepTy::Int(IntTy::U8) => {
                        quote! { crate::matrix::ParamView::bytes(#label, p.#member.as_deref()) }
                    }
                    (RepTy::Array(element), _) => {
                        let elem = element_label(element);
                        quote! { crate::matrix::ParamView::array(#label, #elem, p.#member.as_ref().map(Vec::len)) }
                    }
                    _ => quote! { crate::matrix::ParamView::value(#label, &p.#member) },
                }
            };
            pushes.push(push);
        }
        let reads_value = rpc.params.iter().any(|p| !(p.secret || p.sensitive));
        let bind = if reads_value { quote!(p) } else { quote!(_p) };
        let build = if rpc.params.is_empty() {
            quote!(crate::matrix::ParamsView::new(Vec::new()))
        } else {
            quote!(crate::matrix::ParamsView::new(vec![#(#pushes),*]))
        };
        arms.push(quote! {
            (#class, #wire) => Some(crate::rpcs::#module::#ty::decode(r).map(|#bind| #build)),
        });
    }
    let body = if arms.is_empty() {
        quote! { let _ = (class, name, r); None }
    } else {
        quote! { match (class, name) { #(#arms)* _ => None } }
    };
    Ok(quote! {
        /// Decodes the parameters of the RPC `class.name` (the client's function name) into its
        /// view; `None` for an RPC without a parameter codec. The rest of the stream is left to
        /// the caller.
        pub fn rpc_view(
            class: &str,
            name: &str,
            r: &mut ::ro_bitstream::BitReader<'_>,
        ) -> Option<Result<crate::matrix::ParamsView, crate::DecodeError>> {
            #body
        }
    })
}
