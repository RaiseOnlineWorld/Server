//! The login HTTP API: one `serde` struct per `[[http_object]]`, the endpoint table and the body
//! dispatcher `decode_http_body`.
//!
//! Keys are serialized in catalog order, which is the order of the official server. An `s2c`
//! object refuses unknown keys, so a decoded official body re-serializes to the same JSON value;
//! a `c2s` object ignores them (the client sends keys whose meaning is open, which are not coded,
//! R-PROTO-1) and bounds every string by its `max_len` (R-PROTO-7). Decode errors carry no value of
//! the body, because request bodies hold credentials (R-SEC-1).

use std::collections::BTreeSet;

use proc_macro2::{Literal, TokenStream};
use quote::{format_ident, quote};

use super::constants::provenance;
use super::{GenError, Model, Shown, camel_id, debug_parts, doc, redaction_note, snake_id};
use crate::model::{Dir, Endpoint, HttpField, HttpMethod, HttpObject, HttpTy};

fn method_variant(m: HttpMethod) -> TokenStream {
    match m {
        HttpMethod::Get => quote!(Method::Get),
        HttpMethod::Post => quote!(Method::Post),
    }
}

/// Name of the deserializer that bounds a string type.
fn bound_fn(ty: &HttpTy, max: u32) -> Option<proc_macro2::Ident> {
    match ty {
        HttpTy::String => Some(format_ident!("de_string_max_{max}")),
        HttpTy::StringOrNumber => Some(format_ident!("de_string_or_number_max_{max}")),
        _ => None,
    }
}

fn rust_type(ty: &HttpTy) -> Result<TokenStream, GenError> {
    Ok(match ty {
        HttpTy::String => quote!(String),
        HttpTy::I32 => quote!(i32),
        HttpTy::I64 => quote!(i64),
        HttpTy::F64 => quote!(f64),
        HttpTy::Bool => quote!(bool),
        HttpTy::StringOrNumber => quote!(StringOrNumber),
        HttpTy::Object(name) => {
            let id = camel_id(name)?;
            quote!(#id)
        }
        HttpTy::List(name) => {
            let id = camel_id(name)?;
            quote!(Vec<#id>)
        }
        HttpTy::Unresolved(_) | HttpTy::Unknown(_) => {
            return Err(GenError::UnsupportedType { ty: ty.to_string() });
        }
    })
}

fn field_doc(f: &HttpField) -> String {
    let mut text = format!("`{}` ({}): {}", f.wire, f.ty, f.meaning.trim());
    if let Some(note) = redaction_note(f.secret, f.sensitive) {
        text.push_str(&format!("\n{note}"));
    }
    for (label, value) in [
        ("Unit", &f.unit),
        ("Range", &f.range),
        ("Filled from", &f.value_source),
        ("Note", &f.note),
    ] {
        if let Some(v) = value {
            text.push_str(&format!("\n{label}: {v}"));
        }
    }
    if let Some(max) = f.max_len {
        text.push_str(&format!("\nAt most {max} bytes."));
    }
    if let Some(status) = f.status {
        text.push_str(&format!("\nStatus: {}.", status.as_str()));
    }
    text
}

fn object(o: &HttpObject) -> Result<TokenStream, GenError> {
    let name = camel_id(&o.name)?;
    let mut text = format!(
        "`{}` ({}). {}",
        o.name,
        o.direction.as_str(),
        provenance(&o.meta)
    );
    if let Some(note) = &o.note {
        text.push_str(&format!("\n{note}"));
    }
    let docs = doc(&text);
    let strict = (o.direction == Dir::S2C).then(|| quote!(#[serde(deny_unknown_fields)]));
    let mut fields = Vec::new();
    let mut members = Vec::new();
    for f in &o.fields {
        let id = snake_id(&f.name)?;
        members.push((id.clone(), Shown::of(f.secret, f.sensitive)));
        let ty = rust_type(&f.ty)?;
        let wire = &f.wire;
        let docs = doc(&field_doc(f));
        let bound = f.max_len.and_then(|max| bound_fn(&f.ty, max)).map(|func| {
            let func = func.to_string();
            quote!(#[serde(deserialize_with = #func)])
        });
        fields.push(quote! {
            #docs
            #[serde(rename = #wire)]
            #bound
            pub #id: #ty,
        });
    }
    let (debug, debug_impl) = debug_parts(&name, &members);
    Ok(quote! {
        #docs
        #[derive(#debug Clone, PartialEq, serde::Serialize, serde::Deserialize)]
        #strict
        pub struct #name {
            #(#fields)*
        }
        #debug_impl
    })
}

/// The bounded-string deserializers the objects use.
fn bounds(objects: &[HttpObject]) -> TokenStream {
    let mut wanted: BTreeSet<(bool, u32)> = BTreeSet::new();
    for f in objects.iter().flat_map(|o| &o.fields) {
        if let Some(max) = f.max_len {
            match f.ty {
                HttpTy::String => {
                    wanted.insert((false, max));
                }
                HttpTy::StringOrNumber => {
                    wanted.insert((true, max));
                }
                _ => {}
            }
        }
    }
    if wanted.is_empty() {
        return TokenStream::new();
    }
    let fns = wanted.into_iter().map(|(either, max)| {
        let limit = Literal::usize_unsuffixed(usize::try_from(max).unwrap_or(usize::MAX));
        if either {
            let func = format_ident!("de_string_or_number_max_{max}");
            quote! {
                fn #func<'de, D: serde::Deserializer<'de>>(d: D) -> Result<StringOrNumber, D::Error> {
                    let value = <StringOrNumber as serde::Deserialize>::deserialize(d)?;
                    match &value {
                        StringOrNumber::String(s) if s.len() > #limit => Err(too_long(#limit)),
                        _ => Ok(value),
                    }
                }
            }
        } else {
            let func = format_ident!("de_string_max_{max}");
            quote! {
                fn #func<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
                    let value = <String as serde::Deserialize>::deserialize(d)?;
                    if value.len() > #limit {
                        return Err(too_long(#limit));
                    }
                    Ok(value)
                }
            }
        }
    });
    quote! {
        /// The error of a string longer than its catalog bound; it names the bound, not the value.
        fn too_long<E: serde::de::Error>(max: usize) -> E {
            E::custom(format_args!("string longer than {max} bytes"))
        }
        #(#fns)*
    }
}

fn endpoint_doc(e: &Endpoint) -> String {
    let methods: Vec<_> = e.method.iter().map(|m| m.as_str()).collect();
    let mut text = format!("`{} {}`.", methods.join("|"), e.path);
    if let Some(r) = &e.request {
        text.push_str(&format!(" Request: [`{r}`]."));
    }
    text.push_str(&format!(" Response: [`{}`].", e.response));
    if let Some(err) = &e.error {
        text.push_str(&format!(" Refusal: [`{err}`]."));
    }
    text.push_str(&format!(" {}", provenance(&e.meta)));
    if let Some(note) = &e.note {
        text.push_str(&format!("\n{note}"));
    }
    text
}

fn endpoints(list: &[Endpoint]) -> Result<TokenStream, GenError> {
    let mut variants = Vec::new();
    let mut all = Vec::new();
    let mut paths = Vec::new();
    let mut methods = Vec::new();
    let mut from_path = Vec::new();
    let mut routes = Vec::new();
    for e in list {
        let v = camel_id(&e.name)?;
        let docs = doc(&endpoint_doc(e));
        let path = &e.path;
        let ms: Vec<_> = e.method.iter().copied().map(method_variant).collect();
        variants.push(quote! { #docs #v, });
        all.push(quote! { Self::#v });
        paths.push(quote! { Self::#v => #path, });
        methods.push(quote! { Self::#v => &[#(#ms),*], });
        from_path.push(quote! { #path => Some(Self::#v), });
        for m in &ms {
            routes.push(quote! { (#m, #path) });
        }
    }
    let self_match = |arms: &[TokenStream]| {
        if arms.is_empty() {
            quote!(match self {})
        } else {
            quote!(match self { #(#arms)* })
        }
    };
    let path_body = self_match(&paths);
    let from_path_body = if from_path.is_empty() {
        quote! {
            let _ = path;
            None
        }
    } else {
        quote!(match path { #(#from_path)* _ => None, })
    };
    let methods_body = self_match(&methods);
    Ok(quote! {
        /// An HTTP method of the login API.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Method {
            /// `GET`
            Get,
            /// `POST`
            Post,
        }

        impl Method {
            /// The method as it is written in the request line.
            pub const fn as_str(self) -> &'static str {
                match self {
                    Self::Get => "GET",
                    Self::Post => "POST",
                }
            }
        }

        /// An endpoint of the login HTTP API (`[[endpoint]]`).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Endpoint {
            #(#variants)*
        }

        impl Endpoint {
            /// Every endpoint, in catalog order.
            pub const ALL: &'static [Self] = &[#(#all),*];

            /// The path of the endpoint.
            pub const fn path(self) -> &'static str {
                #path_body
            }

            /// The methods the endpoint answers.
            pub const fn methods(self) -> &'static [Method] {
                #methods_body
            }

            /// The endpoint with this exact path.
            pub fn from_path(path: &str) -> Option<Self> {
                #from_path_body
            }
        }

        /// Every route of the login HTTP API: (method, path).
        pub const ENDPOINTS: &[(Method, &str)] = &[#(#routes),*];
    })
}

/// The objects that are a whole body of some endpoint, in catalog order.
fn bodies<'c>(m: &Model<'c>) -> Vec<&'c HttpObject> {
    let c = m.catalog;
    let used: BTreeSet<&str> = c
        .endpoints
        .iter()
        .flat_map(|e| [e.request.as_deref(), Some(&*e.response), e.error.as_deref()])
        .flatten()
        .collect();
    c.http_objects
        .iter()
        .filter(|o| used.contains(&*o.name))
        .collect()
}

fn dispatcher(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let mut variants = Vec::new();
    for o in bodies(m) {
        let id = camel_id(&o.name)?;
        let docs = doc(&format!("[`{}`].", o.name));
        variants.push(quote! { #docs #id(#id), });
    }
    let call = |name: &str| -> Result<TokenStream, GenError> {
        let id = camel_id(name)?;
        Ok(quote!(decode(body, #name).map(HttpBody::#id)))
    };
    let mut arms = Vec::new();
    for e in &m.catalog.endpoints {
        let v = camel_id(&e.name)?;
        let request = match &e.request {
            Some(r) => call(r)?,
            None => quote!(Err(HttpDecodeError::NoBody { endpoint, dir })),
        };
        let response = call(&e.response)?;
        let response = match &e.error {
            Some(err) => {
                let err = call(err)?;
                quote!(#response.or_else(|first| #err.map_err(|_| first)))
            }
            None => response,
        };
        arms.push(quote! {
            (Endpoint::#v, crate::Dir::C2S) => #request,
            (Endpoint::#v, crate::Dir::S2C) => #response,
        });
    }
    // Without endpoints there is nothing to dispatch and no object to decode.
    let (dispatch, decode) = if arms.is_empty() {
        let dispatch = quote! {
            let _ = (dir, body);
            match endpoint {}
        };
        (dispatch, TokenStream::new())
    } else {
        let decode = quote! {
            fn decode<T: serde::de::DeserializeOwned>(
                body: &serde_json::Value,
                name: &'static str,
            ) -> Result<T, HttpDecodeError> {
                T::deserialize(body).map_err(|_| HttpDecodeError::Mismatch { body: name })
            }
        };
        (quote!(match (endpoint, dir) { #(#arms)* }), decode)
    };
    Ok(quote! {
        /// A decoded body of any endpoint. Serializes as the object it holds.
        #[derive(Debug, Clone, PartialEq, serde::Serialize)]
        #[serde(untagged)]
        pub enum HttpBody {
            #(#variants)*
        }

        /// Why a body could not be decoded. Carries no value of the body (R-SEC-1).
        #[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
        pub enum HttpDecodeError {
            /// No endpoint has the path.
            #[error("no endpoint has this path")]
            UnknownPath,
            /// The endpoint has no body in this direction.
            #[error("{endpoint:?} has no {dir} body")]
            NoBody {
                /// The endpoint.
                endpoint: Endpoint,
                /// The direction.
                dir: crate::Dir,
            },
            /// The bytes are not JSON.
            #[error("the body is not JSON")]
            NotJson,
            /// The JSON does not have the shape of the object: a missing or extra key, a wrong
            /// type, a string over its bound.
            #[error("the body is not a valid `{body}`")]
            Mismatch {
                /// The object it was decoded as (for a refused request: the success response).
                body: &'static str,
            },
        }

        /// Decodes the JSON body of `path` in direction `dir`. A response is decoded as the success
        /// object first and, if that fails and the endpoint has one, as its refusal object.
        pub fn decode_http_body(
            path: &str,
            dir: crate::Dir,
            body: &serde_json::Value,
        ) -> Result<HttpBody, HttpDecodeError> {
            let endpoint = Endpoint::from_path(path).ok_or(HttpDecodeError::UnknownPath)?;
            #dispatch
        }

        /// [`decode_http_body`] for raw bytes.
        pub fn decode_http_json(
            path: &str,
            dir: crate::Dir,
            bytes: &[u8],
        ) -> Result<HttpBody, HttpDecodeError> {
            let body: serde_json::Value =
                serde_json::from_slice(bytes).map_err(|_| HttpDecodeError::NotJson)?;
            decode_http_body(path, dir, &body)
        }

        #decode
    })
}

const STRING_OR_NUMBER: &str = "A JSON value the client sends as a number or as a string. It keeps the form it arrived in, so it \
re-serializes unchanged.";

pub(super) fn module(m: &Model<'_>) -> Result<TokenStream, GenError> {
    let c = m.catalog;
    let endpoints = endpoints(&c.endpoints)?;
    let objects = c
        .http_objects
        .iter()
        .map(object)
        .collect::<Result<Vec<_>, _>>()?;
    let bounds = bounds(&c.http_objects);
    let dispatcher = dispatcher(m)?;
    let son = doc(STRING_OR_NUMBER);
    Ok(quote! {
        #![doc = " The login HTTP API (`[[endpoint]]`, `[[http_object]]`): one `serde` struct per JSON object,"]
        #![doc = " the routes and the body dispatcher. `s2c` objects refuse unknown keys; `c2s` objects ignore"]
        #![doc = " them and bound every string (R-PROTO-7). Decode errors carry no value (R-SEC-1)."]
        #endpoints

        #son
        #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(untagged)]
        pub enum StringOrNumber {
            /// A JSON number.
            Number(serde_json::Number),
            /// A JSON string.
            String(String),
        }

        impl StringOrNumber {
            /// The value as an integer: an integral number, or a string that holds one in decimal.
            /// `None` for anything else.
            pub fn as_i64(&self) -> Option<i64> {
                match self {
                    Self::Number(n) => n.as_i64().or_else(|| {
                        let f = n.as_f64()?;
                        if f.fract() != 0.0 {
                            return None;
                        }
                        format!("{f:.0}").parse().ok()
                    }),
                    Self::String(s) => s.trim().parse().ok(),
                }
            }
        }

        #bounds

        #(#objects)*

        #dispatcher
    })
}
