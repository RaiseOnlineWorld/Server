//! `udp/`: the tables of replicated classes (handle, name and type of every field) in `udp/mod.rs`,
//! and per class with a property codec a file with `<Class>Rep`: one `Rep<T>` per field in catalog
//! order (the flattened RepLayout, root class first) and the `Replicated` / `ReplicatedClass`
//! implementations of `ro_protocol::rep`, which write and read the property tape in handle order.

use proc_macro2::{Literal, TokenStream};
use quote::{ToTokens, quote};

use super::constants::provenance;
use super::rep_codec::{
    MAX_CLASS_FIELDS, class_has_codec, field_has_codec, has_object, rust_type, tape_read_expr,
    tape_write_stmts,
};
use super::{
    GenError, Model, Shown, camel_id, debug_parts, doc, id, inner_doc, redaction_note, snake_id,
};
use crate::ident;
use crate::model::{Catalog, RepCond, RepField, RotatorQuantization, UdpClass, VectorQuantization};

/// The catalog spelling of a replication condition.
pub(crate) fn cond_name(cond: RepCond) -> String {
    serde_json::to_value(cond)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn option<T>(value: Option<T>, lit: impl Fn(T) -> TokenStream) -> TokenStream {
    match value {
        Some(v) => {
            let v = lit(v);
            quote!(Some(#v))
        }
        None => quote!(None),
    }
}

fn screaming(name: &str) -> Result<String, GenError> {
    ident::screaming(name).map_err(|e| GenError::Unsupported {
        what: format!("`{name}` {e}"),
    })
}

/// The name of the `<Class>Rep` struct, for the documents.
pub(crate) fn rep_type_name(class: &str) -> String {
    format!("{}Rep", ident::camel(class).unwrap_or_default())
}

/// `udp/mod.rs` and one file per class with a codec.
pub(super) fn modules(m: &Model<'_>) -> Result<Vec<(String, TokenStream)>, GenError> {
    let c = m.catalog;
    let mut consts = Vec::new();
    let mut classes = Vec::new();
    let mut reps = Vec::new();
    let mut files = Vec::new();
    for class in &c.udp_classes {
        let screaming = screaming(&class.name)?;
        let fields_name = id(&format!("{screaming}_FIELDS"))?;
        let class_name = id(&screaming)?;
        let fields = class.fields.iter().map(|f| field_info(c, f));
        let docs = doc(&format!(
            "Replicated fields of `{}`. {}",
            class.name,
            provenance(&class.meta)
        ));
        consts.push(quote! {
            #docs
            pub const #fields_name: &[crate::tables::RepFieldInfo] = &[#(#fields),*];
        });
        let info = class_info(class, &fields_name);
        let class_doc = doc(&format!("The class `{}`.", class.name));
        consts.push(quote! {
            #class_doc
            pub const #class_name: crate::tables::ClassInfo = #info;
        });
        classes.push(quote!(#class_name));
        if class_has_codec(c, class) {
            let module = snake_id(&class.name)?;
            let rep = camel_id(&format!("{}Rep", class.name))?;
            reps.push(quote! { mod #module; pub use #module::#rep; });
            let file = format!("udp/{}.rs", ident::snake(&class.name).unwrap_or_default());
            files.push((file, class_module(c, class, &class_name)?));
        }
    }
    let root = quote! {
        #![doc = " Replicated classes: handle, name and type of every field, and per class with a"]
        #![doc = " property codec its `<Class>Rep` (`ro_protocol::rep`)."]
        #(#reps)*
        #(#consts)*
        /// Every replicated class of the catalog.
        pub const CLASSES: &[crate::tables::ClassInfo] = &[#(#classes),*];
    };
    files.insert(0, ("udp/mod.rs".to_owned(), root));
    Ok(files)
}

fn field_info(c: &Catalog, f: &RepField) -> TokenStream {
    let handle = option(f.handle, |h| Literal::u16_unsuffixed(h).into_token_stream());
    let field_name = &f.name;
    let ty = f.ty.to_string();
    let bits = option(f.bits, |b| Literal::u8_unsuffixed(b).into_token_stream());
    let cond = option(f.cond, |k| {
        let s = cond_name(k);
        quote!(#s)
    });
    let codec = field_has_codec(c, f);
    quote! {
        crate::tables::RepFieldInfo {
            handle: #handle,
            name: #field_name,
            ty: #ty,
            bits: #bits,
            cond: #cond,
            has_codec: #codec,
        }
    }
}

fn class_info(class: &UdpClass, fields: &proc_macro2::Ident) -> TokenStream {
    let class_name = &class.name;
    let path = &class.path;
    let checksum = option(class.checksum, |v| {
        let lit = syn::LitInt::new(&format!("{v:#010x}"), proc_macro2::Span::call_site());
        quote!(#lit)
    });
    let count = option(class.net_field_count, |v| {
        Literal::u16_unsuffixed(v).into_token_stream()
    });
    quote! {
        crate::tables::ClassInfo {
            name: #class_name,
            path: #path,
            checksum: #checksum,
            net_field_count: #count,
            fields: #fields,
        }
    }
}

fn field_doc(f: &RepField) -> String {
    let mut parts = Vec::new();
    if !f.meaning.is_empty() {
        parts.push(f.meaning.clone());
    }
    if let Some(note) = redaction_note(f.secret, f.sensitive) {
        parts.push(note.to_owned());
    }
    parts.push(format!(
        "Client name: `{}`, type `{}`, handle {}.",
        f.client_name.as_ref().unwrap_or(&f.name),
        f.ty,
        f.handle.map_or_else(|| "-".to_owned(), |h| h.to_string())
    ));
    if f.absent {
        parts.push("Not in this client build: never sent.".to_owned());
    }
    if let Some(cond) = f.cond {
        parts.push(format!("Condition: `{}`.", cond_name(cond)));
    }
    if let Some(q) = f.quantization {
        let name = |v: serde_json::Result<serde_json::Value>| {
            v.ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default()
        };
        parts.push(format!(
            "Quantization: location `{}`, velocity `{}`, rotation `{}`.",
            name(serde_json::to_value(q.location)),
            name(serde_json::to_value(q.velocity)),
            name(serde_json::to_value(q.rotation))
        ));
    }
    if let Some(unit) = &f.unit {
        parts.push(format!("Unit: {unit}."));
    }
    if let Some(source) = &f.value_source {
        parts.push(format!("Value source: {source}."));
    }
    if let Some(status) = f.status {
        parts.push(format!("Status: {}.", status.as_str()));
    }
    parts.join(" ")
}

/// One generated field: its index in the table and its identifiers.
struct Field<'c> {
    index: Literal,
    /// `None` for a field the build does not have (`absent`).
    handle: Option<Literal>,
    name: proc_macro2::Ident,
    path: String,
    f: &'c RepField,
}

fn class_module(
    c: &Catalog,
    class: &UdpClass,
    class_const: &proc_macro2::Ident,
) -> Result<TokenStream, GenError> {
    if class.fields.len() > MAX_CLASS_FIELDS {
        return Err(GenError::Unsupported {
            what: format!("`{}` has more than {MAX_CLASS_FIELDS} fields", class.name),
        });
    }
    let rep = camel_id(&format!("{}Rep", class.name))?;
    let mut fields = Vec::new();
    for (i, f) in class.fields.iter().enumerate() {
        if f.handle.is_none() != f.absent {
            return Err(GenError::Unsupported {
                what: format!(
                    "`{}.{}` needs a handle, or `absent = true` instead of one",
                    class.name, f.name
                ),
            });
        }
        fields.push(Field {
            index: Literal::usize_unsuffixed(i),
            handle: f.handle.map(|h| Literal::u32_unsuffixed(u32::from(h))),
            name: snake_id(&f.name)?,
            path: format!("{}.{}", class.name, f.name),
            f,
        });
    }
    let mut members = Vec::new();
    let mut indices = Vec::new();
    for field in &fields {
        let t = rust_type(&field.f.ty)?;
        let fdoc = doc(&field_doc(field.f));
        let name = &field.name;
        members.push(quote! { #fdoc pub #name: crate::rep::Rep<#t>, });
        let index_name = id(&format!("{}_INDEX", screaming(&field.f.name)?))?;
        let index = &field.index;
        let idoc = doc(&format!(
            "Index of `{}` in the class table and in a `FieldMask`.",
            field.f.name
        ));
        indices.push(quote! { #idoc pub const #index_name: usize = #index; });
        if let Some(q) = field.f.quantization {
            let const_name = id(&format!("{}_QUANTIZATION", screaming(&field.f.name)?))?;
            let level = |v: VectorQuantization| match v {
                VectorQuantization::RoundWholeNumber => quote!(RoundWholeNumber),
                VectorQuantization::RoundOneDecimal => quote!(RoundOneDecimal),
                VectorQuantization::RoundTwoDecimals => quote!(RoundTwoDecimals),
            };
            let (location, velocity) = (level(q.location), level(q.velocity));
            let rotation = match q.rotation {
                RotatorQuantization::ByteComponents => quote!(ByteComponents),
                RotatorQuantization::ShortComponents => quote!(ShortComponents),
            };
            let qdoc = doc(&format!(
                "Quantization levels of `{}` (catalog `quantization`): the scales to build its                  vectors with, not on the wire.",
                field.f.name
            ));
            indices.push(quote! {
                #qdoc
                pub const #const_name: crate::ue::MovementQuantization = crate::ue::MovementQuantization {
                    location: crate::ue::VectorQuantization::#location,
                    velocity: crate::ue::VectorQuantization::#velocity,
                    rotation: crate::ue::RotatorQuantization::#rotation,
                };
            });
        }
    }
    // The tape is in ascending handle order, whatever the catalog order.
    let mut by_handle: Vec<&Field<'_>> = fields.iter().collect();
    by_handle.sort_by_key(|f| f.f.handle);
    let mut writes = Vec::new();
    let mut reads = Vec::new();
    for field in &by_handle {
        // A field the build does not have is never on the tape.
        let Some(handle) = &field.handle else {
            continue;
        };
        let (index, name, p) = (&field.index, &field.name, &field.path);
        let write = tape_write_stmts(c, &field.f.ty, field.f.bits, &quote!(x), p)?;
        writes.push(quote! {
            if mask.contains(#index) {
                let x = self.#name.get(#p)?;
                crate::rep::write_handle(w, #handle);
                #write
            }
        });
        let read = tape_read_expr(c, &field.f.ty, field.f.bits, p)?;
        reads.push(quote! {
            #handle => {
                let value = #read;
                out.values.#name = crate::rep::Rep::received(value);
                out.received.insert(#index);
            }
        });
    }
    let uses_ctx = class
        .fields
        .iter()
        .any(|f| !f.absent && has_object(c, &f.ty));
    let ctx = if uses_ctx { quote!(ctx) } else { quote!(_ctx) };
    let count = Literal::usize_unsuffixed(fields.len());
    let class_name = &class.name;
    // A class without fields accepts only the empty tape (a loop with one arm would never loop).
    let read_body = if fields.is_empty() {
        quote! {
            let out = crate::rep::FieldUpdates::<Self>::default();
            crate::rep::read_tape_start(r, #class_name)?;
            crate::rep::expect_handle(r, 0, #class_name)?;
            Ok(out)
        }
    } else {
        quote! {
            let mut out = crate::rep::FieldUpdates::<Self>::default();
            crate::rep::read_tape_start(r, #class_name)?;
            let mut previous = 0;
            loop {
                match crate::rep::read_handle(r, &mut previous, #class_name)? {
                    0 => break,
                    #(#reads)*
                    handle => {
                        return Err(crate::DecodeError::InvalidHandle {
                            field: #class_name,
                            handle,
                        });
                    }
                }
            }
            Ok(out)
        }
    };
    let dirty = if fields.is_empty() {
        quote! { crate::rep::FieldMask::empty() }
    } else {
        let checks = fields.iter().filter(|f| f.handle.is_some()).map(|f| {
            let (index, name) = (&f.index, &f.name);
            quote! { if self.#name.is_dirty() { mask.insert(#index); } }
        });
        quote! {
            let mut mask = crate::rep::FieldMask::empty();
            #(#checks)*
            mask
        }
    };
    let clears = fields.iter().map(|f| {
        let name = &f.name;
        quote! { self.#name.clear_dirty(); }
    });
    let shown: Vec<_> = fields
        .iter()
        .map(|f| (f.name.clone(), Shown::of(f.f.secret, f.f.sensitive)))
        .collect();
    let (debug, debug_impl) = debug_parts(&rep, &shown);
    let class_doc = doc(&format!(
        "Replicated properties of `{}` ({}): the flattened RepLayout, root class first. {}",
        class.name,
        class.path,
        provenance(&class.meta)
    ));
    let module_doc = inner_doc(&format!("`{}`: `{rep}`.", class.name));
    Ok(quote! {
        #module_doc
        #class_doc
        #[derive(#debug Clone, Default, PartialEq)]
        pub struct #rep { #(#members)* }
        #debug_impl

        impl #rep {
            #(#indices)*
        }

        impl crate::rep::Replicated for #rep {
            fn class(&self) -> &'static crate::tables::ClassInfo {
                &super::#class_const
            }

            fn write_props(
                &self,
                out: &mut ::ro_bitstream::BitWriter,
                mask: &crate::rep::FieldMask,
                #ctx: &mut dyn crate::rep::RepContext,
            ) -> Result<(), crate::EncodeError> {
                crate::rep::check_mask(mask, #count, #class_name)?;
                if mask.is_empty() {
                    return Ok(());
                }
                let mut scratch = ::ro_bitstream::BitWriter::new();
                let w = &mut scratch;
                // bDoChecksum
                w.write_bit(false);
                #(#writes)*
                crate::rep::write_handle(w, 0);
                out.append(&scratch);
                Ok(())
            }

            fn dirty_mask(&self) -> crate::rep::FieldMask {
                #dirty
            }

            fn clear_dirty(&mut self) {
                #(#clears)*
            }
        }

        impl crate::rep::ReplicatedClass for #rep {
            const CLASS: &'static crate::tables::ClassInfo = &super::#class_const;

            fn read_props(
                r: &mut ::ro_bitstream::BitReader<'_>,
                #ctx: &mut dyn crate::rep::RepContext,
            ) -> Result<crate::rep::FieldUpdates<Self>, crate::DecodeError> {
                #read_body
            }
        }
    })
}
