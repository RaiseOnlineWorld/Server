//! The decoder and encoder of one TCP message, generated inline field by field.
//!
//! Every field gets a local `v<n>_<name>` (n is its position in the message, counted depth first),
//! so a condition refers to exactly the field the catalog means, whatever Rust's scoping would do.
//! Decoding reads fields in order. Encoding runs three passes over every field list: bind the
//! values that conditions test, compute lengths, counts, inflated lengths and pre-encoded content
//! (struct byte lengths last, see the codec rules), then write the fields in order.

mod decode;
mod derive;
mod encode;
mod items;

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{Literal, TokenStream};
use quote::quote;

use super::enums::{enum_path, int_type};
use super::tcp::{dir_tokens, field_doc, has_zlib, is_sized_by_field, message_key, nested_name};
use super::{GenError, doc, fixed, id, snake_id};
use crate::ident;
use crate::model::{
    CmpOp, Cond, ConstPolicy, Encoding, FieldConst, IntTy, LenSpec, TcpField, TcpMessage,
    TcpOpcode, TcpTy,
};
use crate::validate::min_size;

/// A field list being generated, and the index of the current field in it.
#[derive(Clone, Copy)]
struct Level<'c> {
    fields: &'c [TcpField],
    index: usize,
}

type Key = *const TcpField;

fn key(f: &TcpField) -> Key {
    std::ptr::from_ref(f)
}

/// `holds(value, op, constant)` for every comparison, joined with `&&` and `||`, with parentheses
/// only around `&&` groups of an `||`. Callers that need an operand bind it to a local first.
pub(super) fn cond_tokens(cond: &Cond, value: &dyn Fn(&str) -> TokenStream) -> TokenStream {
    let several = cond.any_of.len() > 1;
    let groups = cond.any_of.iter().map(|all| {
        let comparisons = all.iter().map(|c| {
            let v = value(&c.field);
            let op = fixed(match c.op {
                CmpOp::Eq => "Eq",
                CmpOp::Ne => "Ne",
                CmpOp::Lt => "Lt",
                CmpOp::Le => "Le",
                CmpOp::Gt => "Gt",
                CmpOp::Ge => "Ge",
                CmpOp::AnyBit => "AnyBit",
            });
            let constant = Literal::i64_unsuffixed(c.value);
            quote! { crate::wire::holds(#v, crate::wire::CmpOp::#op, #constant) }
        });
        if several && all.len() > 1 {
            quote! { (#(#comparisons)&&*) }
        } else {
            quote! { #(#comparisons)&&* }
        }
    });
    quote! { #(#groups)||* }
}

pub(super) struct MessageGen<'c> {
    opcode: &'c TcpOpcode,
    message: &'c TcpMessage,
    name: String,
    /// The local of every field.
    locals: BTreeMap<Key, proc_macro2::Ident>,
    /// Fields that a condition or `when` tests.
    referenced: BTreeSet<Key>,
    /// Fields that a condition tests.
    cond_referenced: BTreeSet<Key>,
}

impl<'c> MessageGen<'c> {
    pub(super) fn new(
        opcode: &'c TcpOpcode,
        message: &'c TcpMessage,
        name: &str,
    ) -> Result<Self, GenError> {
        let mut generator = Self {
            opcode,
            message,
            name: name.to_owned(),
            locals: BTreeMap::new(),
            referenced: BTreeSet::new(),
            cond_referenced: BTreeSet::new(),
        };
        let mut next = 0;
        generator.number(&message.fields, &mut next)?;
        generator.find_references(&message.fields, &mut Vec::new());
        generator.cond_referenced = generator.referenced.clone();
        if message.when.is_some()
            && let Some(first) = message.fields.first()
        {
            generator.referenced.insert(key(first));
        }
        Ok(generator)
    }

    /// Whether `when` tests the field.
    fn when_target(&self, f: &TcpField) -> bool {
        self.message.when.is_some()
            && self
                .message
                .fields
                .first()
                .is_some_and(|first| key(first) == key(f))
    }

    /// Gives every field its local, counted depth first.
    fn number(&mut self, fields: &'c [TcpField], next: &mut usize) -> Result<(), GenError> {
        for f in fields {
            let snake = ident::snake(&f.name).map_err(|e| GenError::Unsupported {
                what: format!("`{}` {e}", f.name),
            })?;
            self.locals.insert(key(f), id(&format!("v{next}_{snake}"))?);
            *next += 1;
            self.number(&f.fields, next)?;
        }
        Ok(())
    }

    fn find_references(&mut self, fields: &'c [TcpField], scope: &mut Vec<Level<'c>>) {
        for (i, f) in fields.iter().enumerate() {
            scope.push(Level { fields, index: i });
            for c in f.cond.iter().flat_map(Cond::comparisons) {
                if let Some(target) = resolve(scope, &c.field) {
                    self.referenced.insert(key(target));
                }
            }
            self.find_references(&f.fields, scope);
            scope.pop();
        }
    }

    /// The local of a field. `new` numbered every field of the message, so the fallback is never
    /// taken; it only keeps this lookup free of panics.
    fn local(&self, f: &TcpField) -> proc_macro2::Ident {
        self.locals
            .get(&key(f))
            .cloned()
            .unwrap_or_else(|| fixed("unnumbered_field"))
    }

    fn path(&self, path: &[&TcpField]) -> String {
        let names: Vec<&str> = path.iter().map(|f| f.name.as_str()).collect();
        if names.is_empty() {
            self.name.clone()
        } else {
            format!("{}.{}", self.name, names.join("."))
        }
    }

    /// The condition, with each field as `Option<i128>`.
    fn cond(&self, cond: &Cond, scope: &[Level<'c>]) -> TokenStream {
        cond_tokens(cond, &|name| match resolve(scope, name) {
            Some(target) => self.value_of(target),
            None => quote!(None),
        })
    }

    /// A tested field as `Option<i128>`.
    fn value_of(&self, f: &TcpField) -> TokenStream {
        let local = self.local(f);
        let is_reject = is_rejected_constant(f);
        let convert = |x: TokenStream| match (&f.ty, &f.enum_name) {
            (TcpTy::Bool8, _) => quote!(i128::from(u8::from(#x))),
            (TcpTy::Int(int), Some(_)) if !is_reject && !self.derived(f) => {
                let t = int_type(*int);
                quote!(i128::from(#t::from(#x)))
            }
            _ => quote!(i128::from(#x)),
        };
        if f.cond.is_some() {
            let body = convert(quote!(x));
            if body.to_string() == "i128 :: from (x)" {
                quote! { #local.map(i128::from) }
            } else {
                quote! { #local.map(|x| #body) }
            }
        } else {
            let body = convert(quote!(#local));
            quote! { Some(#body) }
        }
    }

    /// Whether another field of its list computes this one.
    fn derived(&self, f: &TcpField) -> bool {
        self.lists_containing(f).iter().any(|list| {
            list.iter()
                .any(|other| other.derives().any(|n| n == f.name))
        })
    }

    fn lists_containing(&self, f: &TcpField) -> Vec<&'c [TcpField]> {
        fn find<'c>(fields: &'c [TcpField], target: Key, out: &mut Vec<&'c [TcpField]>) {
            if fields.iter().any(|f| key(f) == target) {
                out.push(fields);
            }
            for f in fields {
                find(&f.fields, target, out);
            }
        }
        let mut out = Vec::new();
        find(&self.message.fields, key(f), &mut out);
        out
    }

    /// Whether the field is a member of the generated struct.
    fn is_member(&self, f: &TcpField) -> bool {
        !self.derived(f) && !is_rejected_constant(f)
    }
}

/// A byte as a hex literal, for opcodes.
fn hex_byte(v: u16) -> TokenStream {
    let lit = syn::LitInt::new(&format!("{v:#04x}"), proc_macro2::Span::call_site());
    quote!(#lit)
}

/// Whether the field has a constant that decoding enforces, so it is no member.
pub(crate) fn is_rejected_constant(f: &TcpField) -> bool {
    f.constant.is_some() && f.const_policy.unwrap_or_default() == ConstPolicy::Reject
}

/// The statements that write the constant of a field, prefix included.
fn constant_bytes(f: &TcpField) -> TokenStream {
    let bytes: Vec<u8> = match (&f.ty, &f.constant) {
        (TcpTy::Int(int), Some(FieldConst::Int(v))) => int_bytes(*int, *v),
        (TcpTy::Bool8, Some(FieldConst::Int(v))) => vec![u8::from(*v != 0)],
        (_, Some(FieldConst::Hex(bytes))) => {
            let mut out = match &f.len {
                Some(LenSpec::Prefix(int)) => {
                    int_bytes(*int, i64::try_from(bytes.len()).unwrap_or_default())
                }
                _ => Vec::new(),
            };
            out.extend_from_slice(bytes);
            out
        }
        _ => Vec::new(),
    };
    let bytes = bytes.iter().map(|b| Literal::u8_unsuffixed(*b));
    quote! { out.extend_from_slice(&[#(#bytes),*]); }
}

/// The little-endian bytes of a value of an integer type (validation checked that it fits).
fn int_bytes(int: IntTy, v: i64) -> Vec<u8> {
    let all = v.to_le_bytes();
    all.into_iter().take(usize::from(int.bits() / 8)).collect()
}

fn text_type(encoding: Option<Encoding>) -> TokenStream {
    match encoding {
        Some(Encoding::Utf8) => quote!(crate::text::Utf8String),
        Some(Encoding::Ansi) => quote!(crate::text::AnsiString),
        Some(Encoding::Unresolved) | None => quote!(crate::text::RawString),
    }
}

/// The field a condition names: the innermost earlier field with that name.
fn resolve<'c>(scope: &[Level<'c>], name: &str) -> Option<&'c TcpField> {
    scope.iter().rev().find_map(|level| {
        let earlier = level.fields.get(..level.index).unwrap_or_default();
        earlier.iter().rev().find(|f| f.name == name)
    })
}

/// A field of the current list, wherever it is in the list.
fn resolve_sibling<'c>(scope: &[Level<'c>], name: &str) -> Option<&'c TcpField> {
    scope
        .last()
        .and_then(|level| level.fields.iter().find(|f| f.name == name))
}
