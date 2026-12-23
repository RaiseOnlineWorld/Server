//! The struct of a message, its nested types and its impl.

use super::*;

impl<'c> MessageGen<'c> {
    /// The struct, its nested types and the impl.
    pub(crate) fn items(&self) -> Result<TokenStream, GenError> {
        let ty = id(&self.name)?;
        let mut nested = Vec::new();
        let (members, shown) = self.members(&self.message.fields, &mut Vec::new(), &mut nested)?;
        let (debug, debug_impl) = crate::generate::debug_parts(&ty, &shown);
        let opcode = hex_byte(u16::from(self.opcode.id));
        let dir = dir_tokens(self.message.direction);
        let docs = doc(&format!(
            "`{}`: opcode {:#04x}, {}. {}\ncatalog: tcp `{}`",
            self.message.name,
            self.opcode.id,
            self.message.direction.as_str(),
            crate::generate::constants::provenance(&self.message.meta),
            message_key(self.opcode, self.message)
        ));
        let sub_const = self.message.sub_id.map(|s| {
            let s = hex_byte(s);
            quote! { /// The sub-opcode byte.
            pub const SUB_OPCODE: u8 = #s; }
        });
        let ty_name = &self.name;
        let sub_check = self.message.sub_id.map(|_| {
            quote! {
                if reader.u8("sub_opcode")? != Self::SUB_OPCODE {
                    return Err(crate::DecodeError::NotThisMessage { message: #ty_name });
                }
            }
        });
        let sub_write = self
            .message
            .sub_id
            .map(|_| quote! { out.push(Self::SUB_OPCODE); });
        let mut scope = Vec::new();
        let (decode_stmts, construct) =
            self.decode_list(&self.message.fields, &mut scope, &mut Vec::new(), true)?;
        let encode_stmts = self.encode_list(
            &self.message.fields,
            &quote!(self),
            &mut Vec::new(),
            &mut Vec::new(),
            true,
        )?;
        let depth = if has_zlib(&self.message.fields) {
            quote!(depth)
        } else {
            quote!(_depth)
        };
        let message_name = &self.name;
        Ok(quote! {
            #docs
            #[derive(#debug Clone, PartialEq)]
            pub struct #ty { #members }
            #debug_impl

            impl #ty {
                /// The opcode byte.
                pub const OPCODE: u8 = #opcode;
                #sub_const
                /// The direction of the message.
                pub const DIR: crate::Dir = #dir;

                /// Decodes a whole payload, opcode first. Every byte must belong to the message.
                pub fn decode(payload: &[u8]) -> Result<Self, crate::DecodeError> {
                    Self::decode_at(payload, 0)
                }

                pub(crate) fn decode_at(payload: &[u8], #depth: usize) -> Result<Self, crate::DecodeError> {
                    let mut reader = crate::wire::Reader::new(payload);
                    if reader.u8("opcode")? != Self::OPCODE {
                        return Err(crate::DecodeError::NotThisMessage { message: #message_name });
                    }
                    #sub_check
                    #decode_stmts
                    reader.finish(#message_name)?;
                    Ok(Self { #construct })
                }

                /// Appends the whole payload, opcode first; on error `out` is left unchanged.
                pub fn encode(&self, out: &mut Vec<u8>) -> Result<(), crate::EncodeError> {
                    let start = out.len();
                    let result = self.write(out);
                    if result.is_err() {
                        out.truncate(start);
                    }
                    result
                }

                fn write(&self, out: &mut Vec<u8>) -> Result<(), crate::EncodeError> {
                    out.push(Self::OPCODE);
                    #sub_write
                    #encode_stmts
                    Ok(())
                }
            }

            #(#nested)*
        })
    }

    /// The members of a struct for a field list, with each member and whether it is a secret (for
    /// the struct's `Debug`); nested types are appended to `nested`.
    pub(super) fn members(
        &self,
        fields: &'c [TcpField],
        path: &mut Vec<&'c TcpField>,
        nested: &mut Vec<TokenStream>,
    ) -> Result<
        (
            TokenStream,
            Vec<(proc_macro2::Ident, crate::generate::Shown)>,
        ),
        GenError,
    > {
        let mut out = Vec::new();
        let mut shown = Vec::new();
        for f in fields {
            path.push(f);
            if matches!(f.ty, TcpTy::Struct(_) | TcpTy::Array(_)) {
                let nested_ty = id(&nested_name(&self.name, path))?;
                let (inner, inner_shown) = self.members(&f.fields, path, nested)?;
                let (debug, debug_impl) = crate::generate::debug_parts(&nested_ty, &inner_shown);
                let docs = doc(&format!(
                    "`{}` in `{}`: {}",
                    path.iter()
                        .map(|f| f.name.as_str())
                        .collect::<Vec<_>>()
                        .join("."),
                    self.message.name,
                    match &f.ty {
                        TcpTy::Array(n) => format!("one element of `{n}`."),
                        TcpTy::Struct(n) => format!("struct `{n}`."),
                        _ => String::new(),
                    }
                ));
                nested.push(quote! {
                    #docs
                    #[derive(#debug Clone, PartialEq)]
                    pub struct #nested_ty { #inner }
                    #debug_impl
                });
            }
            if self.is_member(f) {
                let name = snake_id(&f.name)?;
                let ty = self.rust_type(f, path)?;
                let ty = if f.cond.is_some() {
                    quote!(Option<#ty>)
                } else {
                    ty
                };
                let docs = doc(&field_doc(f));
                shown.push((
                    name.clone(),
                    crate::generate::Shown::of(f.secret, f.sensitive),
                ));
                out.push(quote! { #docs pub #name: #ty, });
            }
            path.pop();
        }
        Ok((quote! { #(#out)* }, shown))
    }

    /// The Rust type of a member, without the `Option` of a condition.
    pub(super) fn rust_type(
        &self,
        f: &TcpField,
        path: &[&TcpField],
    ) -> Result<TokenStream, GenError> {
        Ok(match &f.ty {
            TcpTy::Int(int) => match &f.enum_name {
                Some(e) => enum_path(e)?,
                None => int_type(*int),
            },
            TcpTy::Bool8 => quote!(bool),
            TcpTy::F32 => quote!(f32),
            TcpTy::F64 => quote!(f64),
            TcpTy::FString => quote!(crate::FString),
            TcpTy::String => text_type(f.encoding),
            TcpTy::Bytes => match &f.len {
                Some(LenSpec::Fixed(n)) => {
                    let n = Literal::usize_unsuffixed(usize::try_from(*n).unwrap_or_default());
                    quote!([u8; #n])
                }
                _ => quote!(Vec<u8>),
            },
            TcpTy::Struct(_) => {
                let ty = id(&nested_name(&self.name, path))?;
                quote!(#ty)
            }
            TcpTy::Array(_) => {
                let ty = id(&nested_name(&self.name, path))?;
                quote!(Vec<#ty>)
            }
            TcpTy::ZlibMessage => quote!(Box<crate::generated::tcp::TcpMessage>),
            TcpTy::Unresolved(_) | TcpTy::Unknown(_) => {
                return Err(GenError::UnsupportedType {
                    ty: f.ty.to_string(),
                });
            }
        })
    }
}
