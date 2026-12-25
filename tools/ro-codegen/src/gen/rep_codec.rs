//! Bit-level codecs of replicated types, shared by structs, RPC parameters and class fields, and
//! the property tape codecs of class fields. Every unresolved type has no codec, and neither has a
//! struct or array that contains one.
//!
//! In a property tape (`FRepLayout::SendProperties_r`, UE 5.8.2 `Engine/Private/RepLayout.cpp:2767`)
//! a field is its handle and its value. A struct without its own net serializer is flattened into
//! one command per member, so the catalog lists its members as dotted fields and a class field of
//! type `struct:` has no tape codec. A dynamic array is one handle, a `u16` count and a nested tape
//! whose element handles count the flattened members of the element type (`NextHandle`,
//! `RepLayout.cpp:2318-2362`); an array inside an array element has no tape codec here.

use proc_macro2::{Literal, TokenStream};
use quote::quote;

use super::enums::{enum_path, int_type};
use super::{GenError, camel_id, fixed};
use crate::model::{Catalog, RepField, RepTy, RotatorQuantization, UdpClass};
use crate::validate::min_bits;

/// Structs nest at most this deep; deeper means recursion, which validation rejects.
const MAX_DEPTH: usize = 32;

/// Whether a codec exists for the type.
pub(crate) fn has_codec(c: &Catalog, ty: &RepTy) -> bool {
    has_codec_at(c, ty, 0)
}

fn has_codec_at(c: &Catalog, ty: &RepTy, depth: usize) -> bool {
    match ty {
        RepTy::Unresolved(_) | RepTy::Unknown(_) => false,
        RepTy::Array(element) => has_codec_at(c, element, depth),
        RepTy::Struct(name) => {
            depth < MAX_DEPTH
                && c.structs
                    .iter()
                    .find(|s| s.name == *name)
                    .is_some_and(|s| s.fields.iter().all(|f| has_codec_at(c, &f.ty, depth + 1)))
        }
        _ => true,
    }
}

/// The Rust type of a value.
pub(crate) fn rust_type(ty: &RepTy) -> Result<TokenStream, GenError> {
    Ok(match ty {
        RepTy::Int(int) => int_type(*int),
        RepTy::Enum(name) => enum_path(name)?,
        RepTy::Struct(name) => {
            let ty = camel_id(name)?;
            quote!(crate::generated::structs::#ty)
        }
        RepTy::Array(element) => {
            let element = rust_type(element)?;
            quote!(Vec<#element>)
        }
        RepTy::Bool => quote!(bool),
        RepTy::F32 => quote!(f32),
        RepTy::F64 => quote!(f64),
        RepTy::FString => quote!(crate::FString),
        other => native(other).ok_or_else(|| GenError::UnsupportedType {
            ty: other.to_string(),
        })?,
    })
}

/// The `ue` type of a type with its own net serializer.
fn native(ty: &RepTy) -> Option<TokenStream> {
    let name = match ty {
        RepTy::FName => "Name",
        RepTy::Object => "ObjectRef",
        RepTy::Vector => "Vector",
        RepTy::Vector2d => "Vector2d",
        RepTy::VectorQ => "VectorNetQuantize",
        RepTy::VectorQ10 => "VectorNetQuantize10",
        RepTy::VectorQ100 => "VectorNetQuantize100",
        RepTy::VectorQNormal => "VectorNetQuantizeNormal",
        RepTy::Rotator => "Rotator",
        RepTy::Quat => "Quat",
        RepTy::DateTime => "DateTime",
        RepTy::UniqueNetId => "UniqueNetId",
        RepTy::RepMovement => "RepMovement",
        RepTy::RootMotionSourceGroup => "RootMotionSourceGroup",
        RepTy::ServerMovePackedBits | RepTy::MoveResponsePackedBits => "PackedBits",
        RepTy::LevelVisibilityTransactionId => "LevelVisibilityTransactionId",
        RepTy::LevelVisibilityInfo => "LevelVisibilityInfo",
        RepTy::FTextEmpty => "EmptyText",
        RepTy::FTextSource => "SourceText",
        RepTy::SoftObjectPath => "SoftObjectPath",
        _ => return None,
    };
    let name = fixed(name);
    Some(quote!(crate::ue::#name))
}

fn bits_tokens(bits: Option<u8>) -> TokenStream {
    match bits {
        Some(b) => {
            let b = Literal::u32_unsuffixed(u32::from(b));
            quote!(Some(#b))
        }
        None => quote!(None),
    }
}

/// An expression that reads a value from `r: &mut BitReader`.
pub(crate) fn read_expr(
    c: &Catalog,
    ty: &RepTy,
    bits: Option<u8>,
    p: &str,
) -> Result<TokenStream, GenError> {
    Ok(match ty {
        RepTy::Int(int) => {
            let t = int_type(*int);
            let b = bits_tokens(bits);
            quote! { crate::bits::read_int::<#t>(r, #b, #p)? }
        }
        RepTy::Enum(name) => {
            let e = enum_path(name)?;
            let b = bits_tokens(bits);
            quote! {{
                let raw = crate::bits::read_int::<u64>(r, #b, #p)?;
                #e::try_from(raw).map_err(|value| crate::DecodeError::InvalidEnum {
                    field: #p,
                    value: i128::from(value),
                })?
            }}
        }
        RepTy::Array(element) => {
            let min = usize::try_from(min_bits(c, element, 0).max(1)).unwrap_or(1);
            let min = Literal::usize_unsuffixed(min);
            let read = read_expr(c, element, bits, p)?;
            quote! {{
                let count = crate::bits::read_array_len(r, #min, #p)?;
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    items.push(#read);
                }
                items
            }}
        }
        other => {
            let t = rust_type(other)?;
            quote! { <#t as crate::bits::BitCodec>::read(r, #p)? }
        }
    })
}

/// Statements that write the value `x` (a reference) to `w: &mut BitWriter`.
pub(crate) fn write_stmts(ty: &RepTy, bits: Option<u8>, x: &TokenStream, p: &str) -> TokenStream {
    match ty {
        RepTy::Int(_) => {
            let b = bits_tokens(bits);
            quote! { crate::bits::write_int(w, *#x, #b, #p)?; }
        }
        RepTy::Enum(_) => {
            let b = bits_tokens(bits);
            quote! { crate::bits::write_int(w, u64::from(*#x), #b, #p)?; }
        }
        RepTy::Array(element) => {
            let write = write_stmts(element, bits, &quote!(item), p);
            quote! {
                crate::bits::write_array_len(w, #x.len(), #p)?;
                for item in #x { #write }
            }
        }
        _ => quote! { crate::bits::BitCodec::write(#x, w, #p)?; },
    }
}

/// Most fields of a class: the size of `ro_protocol::rep::FieldMask`.
pub(crate) const MAX_CLASS_FIELDS: usize = 256;

/// One member of an array element in a property tape: its accessor path in the element value, its
/// catalog path, type and width. The position in the list is its handle within the element minus 1.
pub(crate) struct Leaf<'c> {
    /// Rust field names from the element down to the member; empty for a non-struct element.
    pub(crate) access: Vec<proc_macro2::Ident>,
    /// Catalog path below the element, for example `Ruin.Slot1.SlotType`; empty for a non-struct
    /// element.
    pub(crate) path: String,
    /// The type.
    pub(crate) ty: &'c RepTy,
    /// The width on the wire.
    pub(crate) bits: Option<u8>,
}

/// The members of an array element type in handle order, or `None` when the element has no tape
/// codec (an unresolved member or a nested array).
pub(crate) fn element_leaves<'c>(
    c: &'c Catalog,
    element: &'c RepTy,
    bits: Option<u8>,
) -> Option<Vec<Leaf<'c>>> {
    let mut out = Vec::new();
    push_leaves(c, element, bits, &mut Vec::new(), "", 0, &mut out)?;
    Some(out)
}

fn push_leaves<'c>(
    c: &'c Catalog,
    ty: &'c RepTy,
    bits: Option<u8>,
    access: &mut Vec<proc_macro2::Ident>,
    path: &str,
    depth: usize,
    out: &mut Vec<Leaf<'c>>,
) -> Option<()> {
    match ty {
        RepTy::Array(_) => None,
        RepTy::Struct(name) => {
            let s = c.structs.iter().find(|s| s.name == *name)?;
            if depth >= MAX_DEPTH {
                return None;
            }
            for f in &s.fields {
                access.push(super::snake_id(&f.name).ok()?);
                let below = if path.is_empty() {
                    f.name.clone()
                } else {
                    format!("{path}.{}", f.name)
                };
                push_leaves(c, &f.ty, f.bits, access, &below, depth + 1, out)?;
                access.pop();
            }
            Some(())
        }
        other if has_codec(c, other) => {
            out.push(Leaf {
                access: access.clone(),
                path: path.to_owned(),
                ty: other,
                bits,
            });
            Some(())
        }
        _ => None,
    }
}

/// Whether a value of the type can be a class field of a property tape.
pub(crate) fn tape_has_codec(c: &Catalog, ty: &RepTy) -> bool {
    match ty {
        RepTy::Array(element) => element_leaves(c, element, None).is_some(),
        RepTy::Struct(_) => false,
        other => has_codec(c, other),
    }
}

/// Whether a class field has a property codec: a tape codec for its type and a handle. A
/// `rep_movement` field also needs its quantization levels with the `ByteComponents` rotation, the
/// form of `ue::RepMovement`.
pub(crate) fn field_has_codec(c: &Catalog, f: &RepField) -> bool {
    let movement_form = f.ty != RepTy::RepMovement
        || f.quantization
            .is_some_and(|q| q.rotation == RotatorQuantization::ByteComponents);
    (f.handle.is_some() || f.absent) && movement_form && tape_has_codec(c, &f.ty)
}

/// Whether the generator writes a `<Class>Rep` with property codecs for the class.
pub(crate) fn class_has_codec(c: &Catalog, class: &UdpClass) -> bool {
    class.fields.len() <= MAX_CLASS_FIELDS && class.fields.iter().all(|f| field_has_codec(c, f))
}

/// Whether reading or writing a value of the type passes object references to the context.
pub(crate) fn has_object(c: &Catalog, ty: &RepTy) -> bool {
    match ty {
        RepTy::Object => true,
        RepTy::Array(element) => element_leaves(c, element, None)
            .is_some_and(|leaves| leaves.iter().any(|l| *l.ty == RepTy::Object)),
        _ => false,
    }
}

fn u32_lit(value: usize) -> Result<Literal, GenError> {
    let value = u32::try_from(value).map_err(|_| GenError::Unsupported {
        what: format!("handle {value} does not fit 32 bits"),
    })?;
    Ok(Literal::u32_unsuffixed(value))
}

/// An expression that reads the value of a class field (after its handle) from `r`; object
/// references are passed to `ctx`.
pub(crate) fn tape_read_expr(
    c: &Catalog,
    ty: &RepTy,
    bits: Option<u8>,
    p: &str,
) -> Result<TokenStream, GenError> {
    let RepTy::Array(element) = ty else {
        let read = read_expr(c, ty, bits, p)?;
        return Ok(if *ty == RepTy::Object {
            quote! {{ let v = #read; ctx.object_read(&v, #p)?; v }}
        } else {
            read
        });
    };
    let leaves = element_leaves(c, element, bits)
        .ok_or_else(|| GenError::UnsupportedType { ty: ty.to_string() })?;
    let per = u32_lit(leaves.len())?;
    let min: u64 = leaves
        .iter()
        .map(|l| 8 + l.bits.map_or_else(|| min_bits(c, l.ty, 0), u64::from))
        .sum();
    let min = Literal::usize_unsuffixed(usize::try_from(min.max(1)).unwrap_or(1));
    let mut next = leaves.iter().enumerate();
    let item = element_read(c, element, bits, p, &per, &mut next, 0)?;
    Ok(quote! {{
        let count = crate::bits::read_array_len(r, #min, #p)?;
        let mut items = Vec::with_capacity(count);
        for index in 0..count {
            items.push(#item);
        }
        crate::rep::expect_handle(r, 0, #p)?;
        items
    }})
}

/// The read expression of one element value (or a struct inside it), consuming the leaves in order.
fn element_read<'l, 'c: 'l>(
    c: &Catalog,
    ty: &RepTy,
    bits: Option<u8>,
    p: &str,
    per: &Literal,
    next: &mut impl Iterator<Item = (usize, &'l Leaf<'c>)>,
    depth: usize,
) -> Result<TokenStream, GenError> {
    if let RepTy::Struct(name) = ty {
        let s = c
            .structs
            .iter()
            .find(|s| s.name == *name)
            .filter(|_| depth < MAX_DEPTH)
            .ok_or_else(|| GenError::UnsupportedType { ty: ty.to_string() })?;
        let path = rust_type(ty)?;
        let mut members = Vec::new();
        for f in &s.fields {
            let name = super::snake_id(&f.name)?;
            let value = element_read(c, &f.ty, f.bits, p, per, next, depth + 1)?;
            members.push(quote! { #name: #value, });
        }
        return Ok(quote! { #path { #(#members)* } });
    }
    let (position, leaf) = next
        .next()
        .ok_or_else(|| GenError::UnsupportedType { ty: ty.to_string() })?;
    let relative = u32_lit(position + 1)?;
    let leaf_p = leaf_path(p, &leaf.path);
    let read = read_expr(c, ty, bits, &leaf_p)?;
    let value = if *ty == RepTy::Object {
        quote! {{ let v = #read; ctx.object_read(&v, #leaf_p)?; v }}
    } else {
        read
    };
    Ok(quote! {{
        let expected = crate::rep::expected_element_handle(index, #per, #relative, #leaf_p)?;
        crate::rep::expect_handle(r, expected, #leaf_p)?;
        #value
    }})
}

fn leaf_path(p: &str, path: &str) -> String {
    if path.is_empty() {
        format!("{p}[]")
    } else {
        format!("{p}[].{path}")
    }
}

/// Statements that write the value `x` (a reference) of a class field (after its handle) to `w`;
/// object references are passed to `ctx` first.
pub(crate) fn tape_write_stmts(
    c: &Catalog,
    ty: &RepTy,
    bits: Option<u8>,
    x: &TokenStream,
    p: &str,
) -> Result<TokenStream, GenError> {
    let RepTy::Array(element) = ty else {
        let write = write_stmts(ty, bits, x, p);
        return Ok(if *ty == RepTy::Object {
            quote! { ctx.object_written(#x, #p)?; #write }
        } else {
            write
        });
    };
    let leaves = element_leaves(c, element, bits)
        .ok_or_else(|| GenError::UnsupportedType { ty: ty.to_string() })?;
    let per = u32_lit(leaves.len())?;
    let mut members = Vec::new();
    for (position, leaf) in leaves.iter().enumerate() {
        let relative = u32_lit(position + 1)?;
        let access = &leaf.access;
        let leaf_p = leaf_path(p, &leaf.path);
        let value = quote!(value);
        let write = write_stmts(leaf.ty, leaf.bits, &value, &leaf_p);
        let hook = if *leaf.ty == RepTy::Object {
            quote! { ctx.object_written(value, #leaf_p)?; }
        } else {
            quote! {}
        };
        let bind = if access.is_empty() {
            quote! { let value = item; }
        } else {
            quote! { let value = &item #(.#access)*; }
        };
        members.push(quote! {{
            #bind
            crate::rep::write_handle(w, crate::rep::element_handle(index, #per, #relative, #leaf_p)?);
            #hook
            #write
        }});
    }
    Ok(quote! {
        crate::bits::write_array_len(w, #x.len(), #p)?;
        for (index, item) in #x.iter().enumerate() {
            #(#members)*
        }
        crate::rep::write_handle(w, 0);
    })
}
