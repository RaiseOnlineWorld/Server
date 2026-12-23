//! The build identity, `[[constant]]` records and `[[fact]]` records as Rust constants.

use proc_macro2::{Literal, TokenStream};
use quote::{ToTokens, quote};

use super::{GenError, Model, doc, fixed, screaming_id};
use crate::model::{ConstValue, Constant, Meta};

/// Provenance line of a record.
pub(crate) fn provenance(meta: &Meta) -> String {
    let mut text = format!("Source: {} ({}).", meta.source, meta.status.as_str());
    if let Some(m) = &meta.merged {
        text.push_str(&format!(
            " Build layer: {} ({}).",
            m.layer.source,
            m.layer.status.as_str()
        ));
    }
    text
}

pub(super) fn build(m: &Model<'_>) -> TokenStream {
    let build = m.catalog.build.as_str();
    quote! {
        #![doc = " The client build whose catalog layer this code was generated from (spec §18.4)."]
        /// The client build of the catalog this crate was generated from.
        pub const CLIENT_BUILD: &str = #build;
    }
}

pub(super) fn constants(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let mut items = Vec::new();
    for k in m.catalog.constants.iter().filter(|k| k.module.is_none()) {
        items.push(constant_item(k)?);
    }
    Ok(quote! {
        #![doc = " Protocol constants with provenance (`[[constant]]`, R-PROTO-9)."]
        #(#items)*
    })
}

/// `pub const NAME: type = value;` with its documentation.
pub(crate) fn constant_item(k: &Constant) -> Result<TokenStream, GenError> {
    let name = screaming_id(&k.name)?;
    let mut text = format!("`{}`.", k.name);
    if !k.meaning.is_empty() {
        text.push_str(&format!(" {}.", k.meaning.trim_end_matches('.')));
    }
    text.push_str(&format!(" {}", provenance(&k.meta)));
    let docs = doc(&text);
    let missing = || GenError::Unsupported {
        what: format!("constant `{}` has no value", k.name),
    };
    let (ty, value) = match (k.value.as_ref().ok_or_else(missing)?, k.ty) {
        (ConstValue::Int(v), None) => {
            (quote!(i64), Literal::i64_unsuffixed(*v).into_token_stream())
        }
        (ConstValue::Hex(v), None) => (quote!(u64), hex_literal(*v)),
        (ConstValue::Int(v), Some(int)) => {
            let t = fixed(int.as_str());
            (quote!(#t), Literal::i64_unsuffixed(*v).into_token_stream())
        }
        (ConstValue::Hex(v), Some(int)) => {
            let t = fixed(int.as_str());
            (quote!(#t), hex_literal(*v))
        }
        (ConstValue::Str(s), _) => (quote!(&str), quote!(#s)),
    };
    Ok(quote! { #docs pub const #name: #ty = #value; })
}

fn hex_literal(v: u64) -> TokenStream {
    let lit = syn::LitInt::new(&format!("{v:#x}"), proc_macro2::Span::call_site());
    quote!(#lit)
}

pub(super) fn facts(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let mut items = Vec::new();
    for f in &m.catalog.facts {
        let name = screaming_id(&f.key)?;
        let docs = doc(&format!("`{}`. {}", f.key, provenance(&f.meta)));
        let (ty, value) = match &f.value {
            toml::Value::Integer(v) => {
                (quote!(i64), Literal::i64_unsuffixed(*v).into_token_stream())
            }
            toml::Value::Boolean(b) => (quote!(bool), quote!(#b)),
            toml::Value::String(s) => (quote!(&str), quote!(#s)),
            toml::Value::Float(v) => (quote!(f64), Literal::f64_unsuffixed(*v).into_token_stream()),
            other => {
                return Err(GenError::Unsupported {
                    what: format!(
                        "fact `{}`: a {} has no Rust constant; facts are scalars",
                        f.key,
                        other.type_str()
                    ),
                });
            }
        };
        items.push(quote! { #docs pub const #name: #ty = #value; });
    }
    Ok(quote! {
        #![doc = " Verified protocol facts (`[[fact]]`): one constant per key, dots become `_`."]
        #(#items)*
    })
}
