//! Encoding: the three passes over a field list and the writing of each field.

use super::*;

impl<'c> MessageGen<'c> {
    /// Statements that write a field list whose struct value is `src`.
    pub(super) fn encode_list(
        &self,
        fields: &'c [TcpField],
        src: &TokenStream,
        scope: &mut Vec<Level<'c>>,
        path: &mut Vec<&'c TcpField>,
        top: bool,
    ) -> Result<TokenStream, GenError> {
        let mut stmts = Vec::new();
        scope.push(Level {
            fields,
            index: fields.len(),
        });
        // Pass 1: the values that conditions test.
        for f in fields {
            if !self.cond_referenced.contains(&key(f))
                && !(self.when_target(f) && !is_rejected_constant(f))
                || self.derived(f)
            {
                continue;
            }
            let local = self.local(f);
            let name = snake_id(&f.name)?;
            stmts.push(match (&f.constant, is_rejected_constant(f), &f.ty) {
                (Some(FieldConst::Int(c)), true, TcpTy::Int(int)) => {
                    let t = int_type(*int);
                    let c = Literal::i64_unsuffixed(*c);
                    quote! { let #local: #t = #c; }
                }
                (Some(FieldConst::Int(c)), true, _) => {
                    let b = *c != 0;
                    quote! { let #local: bool = #b; }
                }
                _ => quote! { let #local = #src.#name; },
            });
        }
        if top
            && let (Some(when), Some(first)) = (&self.message.when, fields.first())
            && !is_rejected_constant(first)
        {
            let test = self.cond(when, scope);
            let name = &self.name;
            stmts.push(quote! {
                let selected = #test;
                if !selected {
                    return Err(crate::EncodeError::WhenViolated { message: #name });
                }
            });
        }
        // Pass 2: derived values, struct byte lengths last.
        for sized_pass in [false, true] {
            for (i, f) in fields.iter().enumerate() {
                if let Some(level) = scope.last_mut() {
                    level.index = i;
                }
                if is_sized_by_field(f) != sized_pass {
                    continue;
                }
                path.push(f);
                stmts.push(self.derive(f, src, scope, path)?);
                path.pop();
            }
        }
        // Pass 3: write in order.
        for (i, f) in fields.iter().enumerate() {
            if let Some(level) = scope.last_mut() {
                level.index = i;
            }
            path.push(f);
            stmts.push(self.write_field(f, fields, src, scope, path)?);
            path.pop();
        }
        scope.pop();
        Ok(quote! { #(#stmts)* })
    }

    /// Writes one field, with its condition checked.
    pub(super) fn write_field(
        &self,
        f: &'c TcpField,
        list: &'c [TcpField],
        src: &TokenStream,
        scope: &mut Vec<Level<'c>>,
        path: &mut Vec<&'c TcpField>,
    ) -> Result<TokenStream, GenError> {
        if f.absent {
            return Ok(TokenStream::new());
        }
        let p = self.path(path);
        let present = f.cond.as_ref().map(|c| self.cond(c, scope));
        let missing = |field: &str| {
            quote! {
                (true, None) => return Err(crate::EncodeError::MissingConditional { field: #field }),
                (false, Some(_)) => return Err(crate::EncodeError::UnexpectedConditional { field: #field }),
            }
        };
        // A length field: the computed value. Errors name the field it is the length of.
        if self.derived(f) {
            let local = self.local(f);
            let user = list
                .iter()
                .find(|u| u.derives().any(|n| n == f.name))
                .map(|u| {
                    let mut user_path = path.clone();
                    user_path.pop();
                    user_path.push(u);
                    self.path(&user_path)
                })
                .unwrap_or_else(|| p.clone());
            return Ok(match present {
                Some(present) => {
                    let arms = missing(&user);
                    quote! {
                        match (#present, #local) {
                            (true, Some(n)) => out.extend_from_slice(&n.to_le_bytes()),
                            (false, None) => {}
                            #arms
                        }
                    }
                }
                None => quote! { out.extend_from_slice(&#local.to_le_bytes()); },
            });
        }
        // A rejected constant: its value.
        if is_rejected_constant(f) {
            let write = constant_bytes(f);
            return Ok(match present {
                Some(present) => quote! { if #present { #write } },
                None => write,
            });
        }
        let local = self.local(f);
        // Content computed in pass 2.
        let precomputed = match (&f.ty, &f.len) {
            (TcpTy::ZlibMessage, len) => {
                let packed = id(&format!("{local}_packed"))?;
                Some((packed, len.clone()))
            }
            (TcpTy::Struct(_), Some(LenSpec::Field(_))) => Some((
                id(&format!("{local}_bytes"))?,
                Some(LenSpec::Field(String::new())),
            )),
            _ => None,
        };
        if let Some((bytes, len)) = precomputed {
            let write = |b: TokenStream| self.write_bytes(&b, len.as_ref(), &p);
            return Ok(match present {
                Some(present) => {
                    let arms = missing(&p);
                    let w = write(quote!(b));
                    quote! {
                        match (#present, &#bytes) {
                            (true, Some(b)) => { #w }
                            (false, None) => {}
                            #arms
                        }
                    }
                }
                None => {
                    let w = write(quote!(b));
                    quote! {{ let b = &#bytes; #w }}
                }
            });
        }
        let name = snake_id(&f.name)?;
        let write = self.write_value(f, scope, path, &p)?;
        Ok(match present {
            Some(present) => {
                let arms = missing(&p);
                quote! {
                    match (#present, &#src.#name) {
                        (true, Some(x)) => { #write }
                        (false, None) => {}
                        #arms
                    }
                }
            }
            None => quote! {{ let x = &#src.#name; #write }},
        })
    }

    /// Writes bytes `b: &[u8]` or `&Vec<u8>` with the length form of the field.
    pub(super) fn write_bytes(
        &self,
        b: &TokenStream,
        len: Option<&LenSpec>,
        p: &str,
    ) -> TokenStream {
        match len {
            Some(LenSpec::Fixed(n)) => {
                let n = Literal::usize_unsuffixed(usize::try_from(*n).unwrap_or_default());
                quote! {
                    if #b.len() != #n {
                        return Err(crate::EncodeError::WrongCount { field: #p, expected: #n, actual: #b.len() });
                    }
                    out.extend_from_slice(#b);
                }
            }
            Some(LenSpec::Prefix(int)) => {
                let t = int_type(*int);
                quote! {
                    out.extend_from_slice(&crate::wire::length_as::<#t>(#b.len(), #p)?.to_le_bytes());
                    out.extend_from_slice(#b);
                }
            }
            Some(LenSpec::Field(_) | LenSpec::Rest) | None => quote! { out.extend_from_slice(#b); },
        }
    }

    /// Writes the value `x` (a reference) of a member.
    pub(super) fn write_value(
        &self,
        f: &'c TcpField,
        scope: &mut Vec<Level<'c>>,
        path: &mut Vec<&'c TcpField>,
        p: &str,
    ) -> Result<TokenStream, GenError> {
        Ok(match &f.ty {
            TcpTy::Int(int) => match &f.enum_name {
                Some(_) => {
                    let t = int_type(*int);
                    quote! { out.extend_from_slice(&#t::from(*x).to_le_bytes()); }
                }
                None => quote! { out.extend_from_slice(&x.to_le_bytes()); },
            },
            TcpTy::Bool8 => quote! { out.push(u8::from(*x)); },
            TcpTy::F32 | TcpTy::F64 => quote! { out.extend_from_slice(&x.to_le_bytes()); },
            TcpTy::FString => quote! { x.encode(out, #p)?; },
            TcpTy::String => {
                let w = self.write_bytes(&quote!(bytes), f.len.as_ref(), p);
                quote! {{ let bytes = crate::text::WireText::wire_bytes(x); #w }}
            }
            TcpTy::Bytes => match &f.len {
                Some(LenSpec::Fixed(_)) => quote! { out.extend_from_slice(x); },
                len => self.write_bytes(&quote!(x), len.as_ref(), p),
            },
            TcpTy::Struct(_) => {
                let body = self.encode_list(&f.fields, &quote!(x), scope, path, false)?;
                match &f.len {
                    Some(LenSpec::Prefix(int)) => {
                        let t = int_type(*int);
                        quote! {
                            let bytes = { let mut out: Vec<u8> = Vec::new(); #body out };
                            out.extend_from_slice(&crate::wire::length_as::<#t>(bytes.len(), #p)?.to_le_bytes());
                            out.extend_from_slice(&bytes);
                        }
                    }
                    _ => body,
                }
            }
            TcpTy::Array(_) => {
                let body = self.encode_list(&f.fields, &quote!(item), scope, path, false)?;
                let count = match &f.len {
                    Some(LenSpec::Fixed(n)) => {
                        let n = Literal::usize_unsuffixed(usize::try_from(*n).unwrap_or_default());
                        quote! {
                            if x.len() != #n {
                                return Err(crate::EncodeError::WrongCount { field: #p, expected: #n, actual: x.len() });
                            }
                        }
                    }
                    Some(LenSpec::Prefix(int)) => {
                        let t = int_type(*int);
                        quote! { out.extend_from_slice(&crate::wire::length_as::<#t>(x.len(), #p)?.to_le_bytes()); }
                    }
                    _ => quote!(),
                };
                quote! { #count for item in x { #body } }
            }
            TcpTy::ZlibMessage | TcpTy::Unresolved(_) | TcpTy::Unknown(_) => {
                return Err(GenError::UnsupportedType {
                    ty: f.ty.to_string(),
                });
            }
        })
    }
}
