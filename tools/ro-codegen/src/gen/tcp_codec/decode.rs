//! Decoding: fields are read in order into their locals.

use super::*;

impl<'c> MessageGen<'c> {
    /// Statements that decode a field list into locals, and the member list of its struct.
    pub(super) fn decode_list(
        &self,
        fields: &'c [TcpField],
        scope: &mut Vec<Level<'c>>,
        path: &mut Vec<&'c TcpField>,
        top: bool,
    ) -> Result<(TokenStream, TokenStream), GenError> {
        let mut stmts = Vec::new();
        let mut construct = Vec::new();
        scope.push(Level { fields, index: 0 });
        for (i, f) in fields.iter().enumerate() {
            if let Some(level) = scope.last_mut() {
                level.index = i;
            }
            path.push(f);
            let p = self.path(path);
            let value = if f.absent {
                quote! { Default::default() }
            } else {
                self.decode_value(f, scope, path, &p)?
            };
            let value = match &f.cond {
                Some(cond) => {
                    let cond = self.cond(cond, scope);
                    quote! { if #cond { Some(#value) } else { None } }
                }
                None => value,
            };
            let bind = self.is_member(f) || self.derived(f) || self.referenced.contains(&key(f));
            let local = if bind {
                self.local(f)
            } else {
                id(&format!("_{}", self.local(f)))?
            };
            stmts.push(quote! { let #local = #value; });
            if top
                && i == 0
                && let Some(when) = &self.message.when
            {
                let name = &self.name;
                let mut visible = scope.clone();
                if let Some(level) = visible.last_mut() {
                    level.index = 1;
                }
                let test = self.cond(when, &visible);
                stmts.push(quote! {
                    let selected = #test;
                    if !selected {
                        return Err(crate::DecodeError::NotThisMessage { message: #name });
                    }
                });
            }
            if self.is_member(f) {
                let name = snake_id(&f.name)?;
                construct.push(quote! { #name: #local, });
            }
            path.pop();
        }
        scope.pop();
        Ok((quote! { #(#stmts)* }, quote! { #(#construct)* }))
    }

    /// The value of a derived length field, as `usize`, in the decoder.
    pub(super) fn decoded_length(
        &self,
        f: &TcpField,
        name: &str,
        scope: &[Level<'c>],
        p: &str,
    ) -> TokenStream {
        let target = resolve_sibling(scope, name);
        let local = target.map(|t| self.local(t));
        let conditional = target.is_some_and(|t| t.cond.is_some());
        let _ = f;
        match (local, conditional) {
            (Some(local), true) => quote! {
                crate::wire::length(#local.ok_or(crate::DecodeError::InvalidLength { field: #p })?, #p)?
            },
            (Some(local), false) => quote! { crate::wire::length(#local, #p)? },
            (None, _) => quote! { 0usize },
        }
    }

    /// The bytes of a `string`, `bytes` or `zlib_message`, as `&[u8]`.
    pub(super) fn decode_take(&self, f: &TcpField, scope: &[Level<'c>], p: &str) -> TokenStream {
        match &f.len {
            Some(LenSpec::Fixed(n)) => {
                let n = Literal::usize_unsuffixed(usize::try_from(*n).unwrap_or_default());
                quote! { reader.take(#n, #p)? }
            }
            Some(LenSpec::Field(name)) => {
                let len = self.decoded_length(f, name, scope, p);
                quote! {{ let len = #len; reader.take(len, #p)? }}
            }
            Some(LenSpec::Prefix(int)) => {
                let read = fixed(int.as_str());
                quote! {{ let len = crate::wire::length(reader.#read(#p)?, #p)?; reader.take(len, #p)? }}
            }
            Some(LenSpec::Rest) | None => quote! { reader.rest() },
        }
    }

    pub(super) fn decode_value(
        &self,
        f: &'c TcpField,
        scope: &mut Vec<Level<'c>>,
        path: &mut Vec<&'c TcpField>,
        p: &str,
    ) -> Result<TokenStream, GenError> {
        let reject = is_rejected_constant(f);
        Ok(match &f.ty {
            TcpTy::Int(int) => {
                let read = fixed(int.as_str());
                let check = match (&f.constant, reject) {
                    (Some(FieldConst::Int(c)), true) => {
                        let c = Literal::i64_unsuffixed(*c);
                        quote! {
                            if raw != #c {
                                return Err(crate::DecodeError::ConstantMismatch { field: #p });
                            }
                        }
                    }
                    _ => quote!(),
                };
                let convert = match &f.enum_name {
                    Some(e) if !reject && !self.derived(f) => {
                        let e = enum_path(e)?;
                        quote! {
                            #e::try_from(raw).map_err(|value| crate::DecodeError::InvalidEnum {
                                field: #p,
                                value: i128::from(value),
                            })?
                        }
                    }
                    _ => quote!(raw),
                };
                if check.is_empty() && convert.to_string() == "raw" {
                    quote! { reader.#read(#p)? }
                } else {
                    quote! {{ let raw = reader.#read(#p)?; #check #convert }}
                }
            }
            TcpTy::Bool8 => match (&f.constant, reject) {
                (Some(FieldConst::Int(c)), true) => {
                    let test = if *c == 0 { quote!(raw) } else { quote!(!raw) };
                    quote! {{
                        let raw = reader.bool8(#p)?;
                        if #test {
                            return Err(crate::DecodeError::ConstantMismatch { field: #p });
                        }
                        raw
                    }}
                }
                _ => quote! { reader.bool8(#p)? },
            },
            TcpTy::F32 => quote! { reader.f32(#p)? },
            TcpTy::F64 => quote! { reader.f64(#p)? },
            TcpTy::FString => quote! { crate::FString::decode(&mut reader, #p)? },
            TcpTy::String | TcpTy::Bytes => {
                let take = self.decode_take(f, scope, p);
                match (&f.constant, reject) {
                    (Some(FieldConst::Hex(bytes)), true) => {
                        // An empty constant is written `is_empty`, which clippy asks for.
                        let mismatch = if bytes.is_empty() {
                            quote! { !bytes.is_empty() }
                        } else {
                            let bytes = bytes.iter().map(|b| Literal::u8_unsuffixed(*b));
                            quote! { bytes != [#(#bytes),*] }
                        };
                        quote! {{
                            let bytes = #take;
                            if #mismatch {
                                return Err(crate::DecodeError::ConstantMismatch { field: #p });
                            }
                            bytes
                        }}
                    }
                    _ if f.ty == TcpTy::String => {
                        let ty = text_type(f.encoding);
                        quote! { <#ty as crate::text::WireText>::from_wire(#take.to_vec()) }
                    }
                    _ => match &f.len {
                        Some(LenSpec::Fixed(_)) => quote! { reader.array(#p)? },
                        _ => quote! { #take.to_vec() },
                    },
                }
            }
            TcpTy::Struct(_) => {
                let ty = id(&nested_name(&self.name, path))?;
                let (stmts, construct) = self.decode_list(&f.fields, scope, path, false)?;
                match &f.len {
                    Some(LenSpec::Field(name)) => {
                        let len = self.decoded_length(f, name, scope, p);
                        quote! {{
                            let len = #len;
                            let mut reader = crate::wire::Reader::new(reader.take(len, #p)?);
                            #stmts
                            reader.finish(#p)?;
                            #ty { #construct }
                        }}
                    }
                    Some(LenSpec::Prefix(int)) => {
                        let read = fixed(int.as_str());
                        quote! {{
                            let len = crate::wire::length(reader.#read(#p)?, #p)?;
                            let mut reader = crate::wire::Reader::new(reader.take(len, #p)?);
                            #stmts
                            reader.finish(#p)?;
                            #ty { #construct }
                        }}
                    }
                    _ => quote! {{ #stmts #ty { #construct } }},
                }
            }
            TcpTy::Array(_) => {
                let ty = id(&nested_name(&self.name, path))?;
                let (stmts, construct) = self.decode_list(&f.fields, scope, path, false)?;
                let min = usize::try_from(f.fields.iter().map(min_size).sum::<u64>()).unwrap_or(1);
                let min = Literal::usize_unsuffixed(min);
                let count = match &f.len {
                    Some(LenSpec::Fixed(n)) => {
                        let n = Literal::usize_unsuffixed(usize::try_from(*n).unwrap_or_default());
                        Some(quote!(#n))
                    }
                    Some(LenSpec::Field(name)) => Some(self.decoded_length(f, name, scope, p)),
                    Some(LenSpec::Prefix(int)) => {
                        let read = fixed(int.as_str());
                        Some(quote! { crate::wire::length(reader.#read(#p)?, #p)? })
                    }
                    Some(LenSpec::Rest) | None => None,
                };
                match count {
                    Some(count) => quote! {{
                        let count = #count;
                        let count = reader.count(count, #min, #p)?;
                        let mut items = Vec::with_capacity(count);
                        for _ in 0..count {
                            items.push({ #stmts #ty { #construct } });
                        }
                        items
                    }},
                    None => quote! {{
                        let mut items = Vec::new();
                        while reader.remaining() > 0 {
                            items.push({ #stmts #ty { #construct } });
                        }
                        items
                    }},
                }
            }
            TcpTy::ZlibMessage => {
                let take = self.decode_take(f, scope, p);
                let inflated = f.inflated_len.as_deref().unwrap_or_default();
                let expected = self.decoded_length(f, inflated, scope, p);
                let limit = resolve_sibling(scope, inflated)
                    .and_then(|t| match t.ty {
                        TcpTy::Int(int) => Some(int),
                        _ => None,
                    })
                    .map_or_else(
                        || quote!(usize::MAX),
                        |int| {
                            let t = int_type(int);
                            if matches!(int, IntTy::U8 | IntTy::U16) {
                                quote! { usize::from(#t::MAX) }
                            } else {
                                quote! { usize::try_from(#t::MAX).unwrap_or(usize::MAX) }
                            }
                        },
                    );
                let dir = dir_tokens(self.message.direction);
                quote! {{
                    if depth >= crate::wire::MAX_ZLIB_NESTING {
                        return Err(crate::DecodeError::NestingTooDeep { field: #p });
                    }
                    let expected = #expected;
                    let stream = #take;
                    let inner = ::ro_zlib::decompress_with_limit(stream, expected, #limit)
                        .map_err(|source| crate::DecodeError::Zlib { field: #p, source })?;
                    Box::new(crate::generated::tcp::decode_tcp_at(#dir, &inner, depth + 1)?)
                }}
            }
            TcpTy::Unresolved(_) | TcpTy::Unknown(_) => {
                return Err(GenError::UnsupportedType {
                    ty: f.ty.to_string(),
                });
            }
        })
    }
}
