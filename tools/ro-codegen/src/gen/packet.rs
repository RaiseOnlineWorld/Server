//! The packet layer (`ro_protocol::packet`): the constants with `module = "packet"` and one struct
//! per `[[packet]]` record with a bit-level `encode` and `decode`. The codec rules are in
//! `model::packet`.

use proc_macro2::{Literal, TokenStream};
use quote::quote;

use super::constants::{constant_item, provenance};
use super::tcp_codec::cond_tokens;
use super::{
    GenError, Model, Shown, camel_id, debug_parts, doc, fixed, redaction_note, screaming_id,
    snake_id,
};
use crate::model::{ConstModule, Dir, IntTy, PacketField, PacketRecord, PacketTy};

/// The integer type an integer field is carried in, `None` for other types.
pub(crate) fn carrier(f: &PacketField) -> Option<IntTy> {
    match f.ty {
        PacketTy::Uint => Some(match f.bits.unwrap_or(32) {
            0..=8 => IntTy::U8,
            9..=16 => IntTy::U16,
            _ => IntTy::U32,
        }),
        PacketTy::U8 => Some(IntTy::U8),
        PacketTy::U16 => Some(IntTy::U16),
        PacketTy::U32 | PacketTy::IntPacked | PacketTy::SerializeInt => Some(IntTy::U32),
        _ => None,
    }
}

/// Whether the field may be absent: it has a condition or a direction.
fn conditional(f: &PacketField) -> bool {
    f.when.is_some() || f.direction.is_some()
}

/// A conditional field that is an `Option` in the struct (bools are `false` when absent).
fn optional(f: &PacketField) -> bool {
    conditional(f) && f.ty != PacketTy::Bool
}

fn unsupported(r: &PacketRecord, f: &PacketField, what: &str) -> GenError {
    GenError::Unsupported {
        what: format!("packet `{}` field `{}`: {what}", r.name, f.name),
    }
}

/// The type of the value of a field, without `Option`.
fn value_type(r: &PacketRecord, f: &PacketField) -> Result<TokenStream, GenError> {
    if let Some(e) = &f.enum_name {
        let e = camel_id(e)?;
        return Ok(quote!(crate::enums::#e));
    }
    Ok(match f.ty {
        PacketTy::Bool => quote!(bool),
        PacketTy::F64 => quote!(f64),
        PacketTy::Bytes => {
            let len = Literal::u32_unsuffixed(f.len.ok_or_else(|| unsupported(r, f, "no len"))?);
            quote!([u8; #len])
        }
        PacketTy::FName => quote!(crate::ue::Name),
        PacketTy::NotifyHistory => quote!(::std::vec::Vec<u32>),
        PacketTy::RestBytes => quote!(::std::vec::Vec<u8>),
        PacketTy::Unknown(_) => {
            return Err(GenError::UnsupportedType {
                ty: f.ty.to_string(),
            });
        }
        _ => {
            let int = carrier(f).ok_or_else(|| unsupported(r, f, "no integer type"))?;
            let t = fixed(int.as_str());
            quote!(#t)
        }
    })
}

/// `Option<i128>` of a field's value for conditions; `access` is the field's value or `Option`.
fn cond_value(f: &PacketField, access: &TokenStream) -> TokenStream {
    let to_int = |v: TokenStream| -> TokenStream {
        match (&f.enum_name, carrier(f)) {
            (Some(_), Some(int)) => {
                let t = fixed(int.as_str());
                quote!(i128::from(#t::from(#v)))
            }
            _ => quote!(i128::from(#v)),
        }
    };
    if optional(f) {
        let inner = to_int(quote!(*v));
        quote!(#access.as_ref().map(|v| #inner))
    } else {
        let inner = to_int(quote!(#access));
        quote!(Some(#inner))
    }
}

/// The expression that reads the value of a field (not its presence).
fn read_value(
    r: &PacketRecord,
    f: &PacketField,
    path: &str,
    locals: &dyn Fn(&str) -> Result<TokenStream, GenError>,
) -> Result<TokenStream, GenError> {
    let err = quote!(crate::bits::read_err(#path));
    let raw = match f.ty {
        PacketTy::Bool => quote! { r.read_bit().map_err(#err)? },
        PacketTy::Uint => {
            let bits = Literal::u8_unsuffixed(f.bits.ok_or_else(|| unsupported(r, f, "no bits"))?);
            let t = carrier_ident(r, f)?;
            quote! { crate::bits::read_int::<#t>(r, Some(#bits), #path)? }
        }
        PacketTy::U8 | PacketTy::U16 | PacketTy::U32 => {
            let t = carrier_ident(r, f)?;
            quote! { crate::bits::read_int::<#t>(r, None, #path)? }
        }
        PacketTy::F64 => quote! { <f64 as crate::bits::BitCodec>::read(r, #path)? },
        PacketTy::Bytes => {
            let len = Literal::u32_unsuffixed(f.len.ok_or_else(|| unsupported(r, f, "no len"))?);
            quote! {{
                let bytes = r.read_bytes(#len).map_err(#err)?;
                <[u8; #len]>::try_from(bytes.as_slice())
                    .map_err(|_| crate::DecodeError::InvalidLength { field: #path })?
            }}
        }
        PacketTy::IntPacked => quote! { crate::ue::read_packed32(r, #path)? },
        PacketTy::SerializeInt => {
            let max = Literal::u32_unsuffixed(f.max.ok_or_else(|| unsupported(r, f, "no max"))?);
            quote! { r.read_int_wrapped(#max).map_err(#err)? }
        }
        PacketTy::FName => quote! { <crate::ue::Name as crate::bits::BitCodec>::read(r, #path)? },
        PacketTy::NotifyHistory => {
            let (code, max, reset) = history_params(r, f)?;
            let code = locals(&code)?;
            quote! {{
                let words = match u32::from(#code) {
                    #reset,
                    code => usize::try_from(code).ok().filter(|c| *c < #max).map(|c| c.saturating_add(1)),
                }
                .ok_or(crate::DecodeError::NonCanonical { field: #path })?;
                let needed = words.saturating_mul(32);
                if needed > r.remaining() {
                    return Err(crate::DecodeError::Truncated { field: #path, needed, remaining: r.remaining() });
                }
                let mut history = ::std::vec::Vec::with_capacity(words);
                for _ in 0..words {
                    history.push(crate::bits::read_int::<u32>(r, None, #path)?);
                }
                history
            }}
        }
        PacketTy::RestBytes => {
            let (min, max) = rest_params(r, f)?;
            quote! {{
                let remaining = r.remaining();
                if !remaining.is_multiple_of(8) {
                    return Err(crate::DecodeError::NonCanonical { field: #path });
                }
                let len = remaining / 8;
                if !(#min..=#max).contains(&len) {
                    return Err(crate::DecodeError::InvalidLength { field: #path });
                }
                r.read_bytes(len).map_err(#err)?
            }}
        }
        PacketTy::Unknown(_) => {
            return Err(GenError::UnsupportedType {
                ty: f.ty.to_string(),
            });
        }
    };
    Ok(match &f.enum_name {
        Some(e) => {
            let e = camel_id(e)?;
            quote! {{
                let raw = #raw;
                crate::enums::#e::try_from(raw).map_err(|value| crate::DecodeError::InvalidEnum {
                    field: #path,
                    value: i128::from(value),
                })?
            }}
        }
        None => raw,
    })
}

/// Statements that write the value `v` (a reference) of a field to `s`.
fn write_value(
    r: &PacketRecord,
    f: &PacketField,
    path: &str,
    this: &dyn Fn(&str) -> Result<TokenStream, GenError>,
) -> Result<TokenStream, GenError> {
    let value = match (&f.enum_name, carrier(f)) {
        (Some(_), Some(int)) => {
            let t = fixed(int.as_str());
            quote!(#t::from(*v))
        }
        _ => quote!(*v),
    };
    Ok(match f.ty {
        PacketTy::Bool => quote! { s.write_bit(#value); },
        PacketTy::Uint => {
            let bits = Literal::u8_unsuffixed(f.bits.ok_or_else(|| unsupported(r, f, "no bits"))?);
            quote! { crate::bits::write_int(s, #value, Some(#bits), #path)?; }
        }
        PacketTy::U8 | PacketTy::U16 | PacketTy::U32 => {
            quote! { crate::bits::write_int(s, #value, None, #path)?; }
        }
        PacketTy::F64 => quote! { crate::bits::BitCodec::write(v, s, #path)?; },
        PacketTy::Bytes => quote! { s.write_bytes(v); },
        PacketTy::IntPacked => quote! { s.write_int_packed(#value); },
        PacketTy::SerializeInt => {
            let max = Literal::u32_unsuffixed(f.max.ok_or_else(|| unsupported(r, f, "no max"))?);
            quote! {
                let value = #value;
                if value >= #max {
                    return Err(crate::EncodeError::OutOfRange { field: #path });
                }
                s.write_int_wrapped(value, #max);
            }
        }
        PacketTy::FName => quote! { crate::bits::BitCodec::write(v, s, #path)?; },
        PacketTy::NotifyHistory => {
            let (code, max, reset) = history_params(r, f)?;
            let code_path = format!("{}.{code}", r.name);
            let code = this(&code)?;
            quote! {
                let expected = match u32::from(#code) {
                    #reset,
                    code => usize::try_from(code).ok().filter(|c| *c < #max).map(|c| c.saturating_add(1)),
                }
                .ok_or(crate::EncodeError::OutOfRange { field: #code_path })?;
                if v.len() != expected {
                    return Err(crate::EncodeError::WrongCount { field: #path, expected, actual: v.len() });
                }
                for word in v {
                    s.write_u32_le(*word);
                }
            }
        }
        PacketTy::RestBytes => {
            let (min, max) = rest_params(r, f)?;
            quote! {
                if !(#min..=#max).contains(&v.len()) {
                    return Err(crate::EncodeError::OutOfRange { field: #path });
                }
                s.write_bytes(v);
            }
        }
        PacketTy::Unknown(_) => {
            return Err(GenError::UnsupportedType {
                ty: f.ty.to_string(),
            });
        }
    })
}

fn carrier_ident(r: &PacketRecord, f: &PacketField) -> Result<proc_macro2::Ident, GenError> {
    let int = carrier(f).ok_or_else(|| unsupported(r, f, "no integer type"))?;
    Ok(fixed(int.as_str()))
}

/// Name of the count field, most words, and the match arm of the reset code of a
/// `notify_history` field (`<reset> => Some(<max>)`). The arm compares with the field's `reset`
/// constant (module `packet`, checked by validation) when the catalog names one.
fn history_params(
    r: &PacketRecord,
    f: &PacketField,
) -> Result<(String, Literal, TokenStream), GenError> {
    let code = f
        .count
        .clone()
        .ok_or_else(|| unsupported(r, f, "no count"))?;
    let target = r
        .fields
        .iter()
        .find(|e| e.name == code)
        .ok_or_else(|| unsupported(r, f, "count field missing"))?;
    let bits = target
        .bits
        .ok_or_else(|| unsupported(r, f, "count field has no bits"))?;
    let max = f.max.ok_or_else(|| unsupported(r, f, "no max"))?;
    let max = Literal::usize_unsuffixed(usize::try_from(max).unwrap_or(usize::MAX));
    let arm = match &f.reset {
        Some(name) => {
            // The same identifier the constant is generated under.
            let constant = screaming_id(name)?;
            quote!(reset if reset == u32::from(#constant) => Some(#max))
        }
        None => {
            let reset = Literal::u32_unsuffixed((1u32 << u32::from(bits).min(31)) - 1);
            quote!(#reset => Some(#max))
        }
    };
    Ok((code, max, arm))
}

fn rest_params(r: &PacketRecord, f: &PacketField) -> Result<(Literal, Literal), GenError> {
    let min = f.min.ok_or_else(|| unsupported(r, f, "no min"))?;
    let max = f.max.ok_or_else(|| unsupported(r, f, "no max"))?;
    let size = |n: u32| Literal::usize_unsuffixed(usize::try_from(n).unwrap_or(usize::MAX));
    Ok((size(min), size(max)))
}

/// The presence of a field as a `bool` expression, or `None` when it is always present.
fn presence(f: &PacketField, value: &dyn Fn(&str) -> TokenStream) -> Option<TokenStream> {
    let cond = f.when.as_ref().map(|c| {
        let tokens = cond_tokens(c, value);
        // `||` binds weaker than the `&&` of the direction test.
        if c.any_of.len() > 1 && f.direction.is_some() {
            quote!((#tokens))
        } else {
            tokens
        }
    });
    let dir = f.direction.map(|d| match d {
        Dir::S2C => quote!(dir == crate::Dir::S2C),
        Dir::C2S => quote!(dir == crate::Dir::C2S),
    });
    match (cond, dir) {
        (Some(c), Some(d)) => Some(quote!(#c && #d)),
        (Some(c), None) => Some(c),
        (None, Some(d)) => Some(d),
        (None, None) => None,
    }
}

fn field_doc(f: &PacketField) -> String {
    let mut text = f.meaning.clone();
    if let Some(note) = redaction_note(f.secret, f.sensitive) {
        text.push_str(&format!(" {note}"));
    }
    if let Some(name) = &f.client_name {
        text.push_str(&format!("\nEngine: `{name}`. Wire: `{}`", f.ty));
    } else {
        text.push_str(&format!("\nWire: `{}`", f.ty));
    }
    if let Some(bits) = f.bits {
        text.push_str(&format!(", {bits} bits"));
    }
    if let Some(max) = f.max {
        text.push_str(&format!(", max {max}"));
    }
    text.push('.');
    if let Some(when) = &f.when {
        text.push_str(&format!(" Present when `{when}`."));
    }
    if let Some(d) = f.direction {
        text.push_str(&format!(" Only in {} packets.", d.as_str()));
    }
    if let Some(unit) = &f.unit {
        text.push_str(&format!(" Unit: {unit}."));
    }
    if let Some(range) = &f.range {
        text.push_str(&format!(" Range: {range}."));
    }
    if let Some(status) = f.status {
        text.push_str(&format!(" Status: {}.", status.as_str()));
    }
    text
}

fn record(r: &PacketRecord) -> Result<TokenStream, GenError> {
    let ty = camel_id(&r.name)?;
    let directed = r.fields.iter().any(|f| f.direction.is_some());
    let eq = if r.fields.iter().any(|f| f.ty == PacketTy::F64) {
        quote!()
    } else {
        quote!(Eq,)
    };
    let mut members = Vec::new();
    let mut shown = Vec::new();
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    let mut names = Vec::new();
    let locals = |name: &str| -> Result<TokenStream, GenError> {
        let id = snake_id(name)?;
        Ok(quote!(#id))
    };
    let this = |name: &str| -> Result<TokenStream, GenError> {
        let id = snake_id(name)?;
        Ok(quote!(self.#id))
    };
    for f in &r.fields {
        let field = snake_id(&f.name)?;
        let path = format!("{}.{}", r.name, f.name);
        let vt = value_type(r, f)?;
        let member_ty = if optional(f) { quote!(Option<#vt>) } else { vt };
        let fdoc = doc(&field_doc(f));
        members.push(quote! { #fdoc pub #field: #member_ty, });
        shown.push((field.clone(), Shown::of(f.secret, f.sensitive)));
        names.push(field.clone());

        let decode_value = |name: &str| -> TokenStream {
            let Some(target) = r.fields.iter().find(|e| e.name == name) else {
                return quote!(None);
            };
            let access = locals(name).unwrap_or_default();
            cond_value(target, &access)
        };
        let encode_value = |name: &str| -> TokenStream {
            let Some(target) = r.fields.iter().find(|e| e.name == name) else {
                return quote!(None);
            };
            let access = this(name).unwrap_or_default();
            cond_value(target, &access)
        };

        let read = read_value(r, f, &path, &locals)?;
        let write = write_value(r, f, &path, &this)?;
        match presence(f, &decode_value) {
            None => reads.push(quote! { let #field = #read; }),
            Some(present) if f.ty == PacketTy::Bool => {
                reads.push(quote! { let #field = if #present { #read } else { false }; });
            }
            Some(present) => {
                reads.push(quote! { let #field = if #present { Some(#read) } else { None }; });
            }
        }
        match presence(f, &encode_value) {
            None => writes.push(quote! {{ let v = &self.#field; #write }}),
            Some(present) if f.ty == PacketTy::Bool => writes.push(quote! {{
                let v = &self.#field;
                if #present {
                    #write
                } else if *v {
                    return Err(crate::EncodeError::UnexpectedConditional { field: #path });
                }
            }}),
            Some(present) => writes.push(quote! {
                match (#present, &self.#field) {
                    (true, Some(v)) => { #write }
                    (true, None) => return Err(crate::EncodeError::MissingConditional { field: #path }),
                    (false, Some(_)) => return Err(crate::EncodeError::UnexpectedConditional { field: #path }),
                    (false, None) => {}
                }
            }),
        }
    }
    let docs = doc(&format!(
        "{}\n{}\ncatalog: packet `{}`",
        r.meaning,
        provenance(&r.meta),
        r.name
    ));
    let (dir_param, dir_doc) = if directed {
        (
            quote!(dir: crate::Dir,),
            " `dir` is the direction the packet travels in.",
        )
    } else {
        (quote!(), "")
    };
    let encode_doc = format!(" Appends the record to `w`; on error nothing is written.{dir_doc}");
    let decode_doc = format!(
        " Reads the record from `r`; the rest of the stream is left to the caller.{dir_doc}"
    );
    let (s_binding, r_binding) = if r.fields.is_empty() {
        (quote!(_s), quote!(_r))
    } else {
        (quote!(s), quote!(r))
    };
    let (debug, debug_impl) = debug_parts(&ty, &shown);
    Ok(quote! {
        #docs
        #[derive(#debug Clone, PartialEq, #eq)]
        pub struct #ty { #(#members)* }
        #debug_impl

        impl #ty {
            #[doc = #encode_doc]
            pub fn encode(&self, #dir_param w: &mut ::ro_bitstream::BitWriter) -> Result<(), crate::EncodeError> {
                let mut scratch = ::ro_bitstream::BitWriter::new();
                {
                    let #s_binding = &mut scratch;
                    #(#writes)*
                }
                w.append(&scratch);
                Ok(())
            }

            #[doc = #decode_doc]
            pub fn decode(#dir_param #r_binding: &mut ::ro_bitstream::BitReader<'_>) -> Result<Self, crate::DecodeError> {
                #(#reads)*
                Ok(Self { #(#names),* })
            }
        }
    })
}

pub(super) fn module(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let c = m.catalog;
    let mut items = Vec::new();
    let in_module = c
        .constants
        .iter()
        .filter(|k| k.module == Some(ConstModule::Packet));
    for k in in_module {
        items.push(constant_item(k)?);
    }
    for r in &c.packets {
        items.push(record(r)?);
    }
    Ok(quote! {
        #![doc = " The zone UDP packet layer below the channels: stateless handshake, packet notify header,"]
        #![doc = " packet info and bunch header, with their constants. A datagram is a `StatelessHeader`, then"]
        #![doc = " a `HandshakePacket`, or a `PacketHeader` and bunches (`BunchHeader` and payload bits), then"]
        #![doc = " the termination bit."]
        #(#items)*
    })
}
