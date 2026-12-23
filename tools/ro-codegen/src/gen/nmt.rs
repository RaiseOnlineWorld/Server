//! Control channel messages: one struct per message, the `NmtMessage` enum that encodes and decodes
//! every message whatever its direction, and the table of all messages.
//!
//! A message is its index byte followed by its parameters (`FNetControlMessage::Send`). A message
//! with an unresolved parameter type has a table entry but no struct and no variant, so encoding it
//! is impossible and decoding it returns `DecodeError::NmtNoCodec`.

use proc_macro2::{Literal, TokenStream};
use quote::quote;

use super::constants::provenance;
use super::{GenError, Model, Shown, camel_id, debug_parts, doc, redaction_note, snake_id};
use crate::model::{NmtDir, NmtMessage, NmtTy};

fn has_codec(n: &NmtMessage) -> bool {
    n.params
        .iter()
        .all(|p| !matches!(p.ty, NmtTy::Unresolved(_) | NmtTy::Unknown(_)))
}

fn direction(dir: Option<NmtDir>) -> TokenStream {
    match dir {
        Some(NmtDir::S2C) => quote!(Some(crate::tables::NmtDirection::S2C)),
        Some(NmtDir::C2S) => quote!(Some(crate::tables::NmtDirection::C2S)),
        Some(NmtDir::Both) => quote!(Some(crate::tables::NmtDirection::Both)),
        None => quote!(None),
    }
}

/// Rust type, read expression and write statements of a parameter.
fn codec(ty: &NmtTy, p: &str) -> Result<(TokenStream, TokenStream, TokenStream), GenError> {
    let int = |t: TokenStream| {
        (
            t.clone(),
            quote! { crate::bits::read_int::<#t>(r, None, #p)? },
            quote! { crate::bits::write_int(w, *x, None, #p)?; },
        )
    };
    let native = |t: TokenStream| {
        (
            t.clone(),
            quote! { <#t as crate::bits::BitCodec>::read(r, #p)? },
            quote! { crate::bits::BitCodec::write(x, w, #p)?; },
        )
    };
    Ok(match ty {
        NmtTy::U8 => int(quote!(u8)),
        NmtTy::U16 => int(quote!(u16)),
        NmtTy::U32 => int(quote!(u32)),
        NmtTy::I32 => int(quote!(i32)),
        NmtTy::FString => native(quote!(crate::FString)),
        NmtTy::Guid => native(quote!(crate::ue::Guid)),
        NmtTy::NetGuid => native(quote!(crate::ue::NetGuid)),
        NmtTy::UniqueNetId => native(quote!(crate::ue::UniqueNetId)),
        NmtTy::Unresolved(_) | NmtTy::Unknown(_) => {
            return Err(GenError::UnsupportedType { ty: ty.to_string() });
        }
    })
}

pub(super) fn module(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let c = m.catalog;
    let mut items = Vec::new();
    let mut variants = Vec::new();
    let mut table = Vec::new();
    let mut no_codec = Vec::new();
    for n in &c.nmt {
        let index = Literal::u8_unsuffixed(n.id);
        let name = &n.name;
        let codec_ok = has_codec(n);
        let dir = direction(n.direction);
        table.push(quote! {
            crate::tables::NmtInfo { index: #index, name: #name, direction: #dir, has_codec: #codec_ok }
        });
        if !codec_ok {
            no_codec.push(index);
            continue;
        }
        let ty = camel_id(&n.name)?;
        let mut members = Vec::new();
        let mut shown = Vec::new();
        let mut reads = Vec::new();
        let mut writes = Vec::new();
        for p in &n.params {
            let field = snake_id(&p.name)?;
            shown.push((field.clone(), Shown::of(p.secret, p.sensitive)));
            let path = format!("{}.{}", n.name, p.name);
            let (t, read, write) = codec(&p.ty, &path)?;
            let mut text = if p.meaning.is_empty() {
                format!("`{}`", p.name)
            } else {
                p.meaning.clone()
            };
            if let Some(unit) = &p.unit {
                text.push_str(&format!(" Unit: {unit}."));
            }
            if let Some(note) = redaction_note(p.secret, p.sensitive) {
                text.push_str(&format!(" {note}"));
            }
            let pdoc = doc(&text);
            members.push(quote! { #pdoc pub #field: #t, });
            reads.push(quote! { #field: #read, });
            writes.push(quote! {{ let x = &self.#field; #write }});
        }
        let docs = doc(&format!(
            "`NMT_{}` (index {}). {}\ncatalog: nmt `{}`",
            n.name,
            n.id,
            provenance(&n.meta),
            n.name
        ));
        let (r, w) = if n.params.is_empty() {
            (quote!(_r), quote!(_w))
        } else {
            (quote!(r), quote!(w))
        };
        let (debug, debug_impl) = debug_parts(&ty, &shown);
        items.push(quote! {
            #docs
            #[derive(#debug Clone, PartialEq, Eq)]
            pub struct #ty { #(#members)* }
            #debug_impl

            impl #ty {
                /// The index byte.
                pub const INDEX: u8 = #index;
                /// Who sends it, if the catalog says.
                pub const DIRECTION: Option<crate::tables::NmtDirection> = #dir;
            }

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
        let vdoc = doc(&format!("`NMT_{}`.", n.name));
        variants.push((ty, vdoc));
    }
    let defs = variants.iter().map(|(ty, d)| quote! { #d #ty(#ty) });
    let index_arms = variants
        .iter()
        .map(|(ty, _)| quote! { Self::#ty(_) => #ty::INDEX, });
    let dir_arms = variants
        .iter()
        .map(|(ty, _)| quote! { Self::#ty(_) => #ty::DIRECTION, });
    let write_arms = variants
        .iter()
        .map(|(ty, _)| quote! { Self::#ty(m) => crate::bits::BitCodec::write(m, &mut scratch, "NmtMessage")?, });
    let read_arms = variants.iter().map(|(ty, _)| {
        quote! { #ty::INDEX => Ok(Self::#ty(<#ty as crate::bits::BitCodec>::read(r, "NmtMessage")?)), }
    });
    let no_codec_arm = if no_codec.is_empty() {
        quote!()
    } else {
        quote! { #(#no_codec)|* => Err(crate::DecodeError::NmtNoCodec { index }), }
    };
    let decode_body = if c.nmt.is_empty() {
        quote! { Err(crate::DecodeError::UnknownNmt { index }) }
    } else {
        quote! {
            match index {
                #(#read_arms)*
                #no_codec_arm
                _ => Err(crate::DecodeError::UnknownNmt { index }),
            }
        }
    };
    let (index_body, dir_body, encode_body) = if variants.is_empty() {
        (
            quote! { match *self {} },
            quote! { match *self {} },
            quote! { let _ = out; match *self {} },
        )
    } else {
        (
            quote! { match self { #(#index_arms)* } },
            quote! { match self { #(#dir_arms)* } },
            quote! {
                let mut scratch = ::ro_bitstream::BitWriter::new();
                scratch.write_bits(u64::from(self.index()), 8);
                match self { #(#write_arms)* }
                out.append(&scratch);
                Ok(())
            },
        )
    };
    Ok(quote! {
        #![doc = " Control channel messages: the index byte, then the parameters."]
        #(#items)*

        /// Every control channel message the catalog has a codec for, both directions.
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub enum NmtMessage { #(#defs,)* }

        impl NmtMessage {
            /// The index byte.
            pub fn index(&self) -> u8 { #index_body }

            /// Who sends it, if the catalog says.
            pub fn direction(&self) -> Option<crate::tables::NmtDirection> { #dir_body }

            /// Appends the index byte and the parameters; on error nothing is written.
            pub fn encode(&self, out: &mut ::ro_bitstream::BitWriter) -> Result<(), crate::EncodeError> {
                #encode_body
            }

            /// Reads the index byte and the parameters of one message; the rest of the stream is left
            /// to the caller.
            pub fn decode(r: &mut ::ro_bitstream::BitReader<'_>) -> Result<Self, crate::DecodeError> {
                let index = crate::bits::read_int::<u8>(r, None, "NmtMessage")?;
                #decode_body
            }
        }

        /// Every control channel message of the catalog, also those without a codec.
        pub const MESSAGES: &[crate::tables::NmtInfo] = &[#(#table),*];
    })
}
