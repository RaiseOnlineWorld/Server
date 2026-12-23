//! Encoding, pass 2: lengths, counts, inflated lengths and pre-encoded content.

use super::*;

impl<'c> MessageGen<'c> {
    /// Computes what a content field determines: its length or count, the bytes of a sized struct,
    /// the inflated and compressed bytes of a compressed message.
    pub(super) fn derive(
        &self,
        f: &'c TcpField,
        src: &TokenStream,
        scope: &mut Vec<Level<'c>>,
        path: &mut Vec<&'c TcpField>,
    ) -> Result<TokenStream, GenError> {
        let p = self.path(path);
        let name = snake_id(&f.name)?;
        let local = self.local(f);
        let optional = |body: TokenStream| {
            if f.cond.is_some() {
                quote! { match &#src.#name { Some(x) => Some({ #body }), None => None } }
            } else {
                quote! {{ let x = &#src.#name; #body }}
            }
        };
        Ok(match (&f.ty, &f.len) {
            (TcpTy::ZlibMessage, len) => {
                let inner = id(&format!("{local}_inflated"))?;
                let packed = id(&format!("{local}_packed"))?;
                let compute = optional(quote! {
                    let mut inner = Vec::new();
                    x.encode(&mut inner)?;
                    let packed = ::ro_zlib::compress_level6(&inner)
                        .map_err(|source| crate::EncodeError::Zlib { field: #p, source })?;
                    (inner, packed)
                });
                let (unpack, as_option) = if f.cond.is_some() {
                    (
                        quote! {
                            let #inner = pair.as_ref().map(|(inner, _)| inner.len());
                            let #packed = pair.map(|(_, packed)| packed);
                        },
                        true,
                    )
                } else {
                    (
                        quote! {
                            let #inner = pair.0.len();
                            let #packed = pair.1;
                        },
                        false,
                    )
                };
                let inflated = f.inflated_len.as_deref().unwrap_or_default();
                let set_inflated =
                    self.set_length(scope, inflated, &quote!(#inner), &p, f.cond.is_some());
                let set_len = match len {
                    Some(LenSpec::Field(target)) => {
                        let lens = if as_option {
                            quote!(#packed.as_ref().map(Vec::len))
                        } else {
                            quote!(#packed.len())
                        };
                        self.set_length(scope, target, &lens, &p, f.cond.is_some())
                    }
                    _ => quote!(),
                };
                quote! { let pair = #compute; #unpack #set_inflated #set_len }
            }
            (TcpTy::Struct(_), Some(LenSpec::Field(target))) => {
                let bytes = id(&format!("{local}_bytes"))?;
                let inner_src = quote!(x);
                let body = self.encode_list(&f.fields, &inner_src, scope, path, false)?;
                let compute = optional(quote! { let mut out: Vec<u8> = Vec::new(); #body out });
                let lens = if f.cond.is_some() {
                    quote!(#bytes.as_ref().map(Vec::len))
                } else {
                    quote!(#bytes.len())
                };
                let set = self.set_length(scope, target, &lens, &p, f.cond.is_some());
                quote! { let #bytes = #compute; #set }
            }
            (TcpTy::String | TcpTy::Bytes | TcpTy::Array(_), Some(LenSpec::Field(target))) => {
                let len_of_x = match (&f.ty, &f.constant, is_rejected_constant(f)) {
                    (_, Some(FieldConst::Hex(bytes)), true) => {
                        let n = Literal::usize_unsuffixed(bytes.len());
                        quote!(#n)
                    }
                    (TcpTy::String, _, _) => quote!(crate::text::WireText::wire_bytes(x).len()),
                    _ => quote!(x.len()),
                };
                if is_rejected_constant(f) {
                    let lens = match &f.cond {
                        Some(cond) => {
                            let present = self.cond(cond, scope);
                            quote!({ let present = #present; present.then_some(#len_of_x) })
                        }
                        None => len_of_x,
                    };
                    self.set_length(scope, target, &lens, &p, f.cond.is_some())
                } else {
                    let lens = if f.cond.is_some() {
                        quote! { #src.#name.as_ref().map(|x| #len_of_x) }
                    } else {
                        quote! {{ let x = &#src.#name; #len_of_x }}
                    };
                    self.set_length(scope, target, &lens, &p, f.cond.is_some())
                }
            }
            _ => quote!(),
        })
    }

    /// Binds the local of a length field: from an `Option<usize>` as `Option<T>` when the field is
    /// conditional, from a `usize` as `T` otherwise.
    pub(super) fn set_length(
        &self,
        scope: &[Level<'c>],
        target: &str,
        lens: &TokenStream,
        p: &str,
        conditional: bool,
    ) -> TokenStream {
        let Some(t) = resolve_sibling(scope, target) else {
            return quote!();
        };
        let TcpTy::Int(int) = t.ty else {
            return quote!();
        };
        let local = self.local(t);
        let ty = int_type(int);
        if conditional {
            quote! { let #local: Option<#ty> = #lens.map(|len| crate::wire::length_as::<#ty>(len, #p)).transpose()?; }
        } else {
            quote! {
                let #local: #ty = crate::wire::length_as::<#ty>(#lens, #p)?;
            }
        }
    }
}
