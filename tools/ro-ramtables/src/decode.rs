//! Decoding one struct instance from dump memory into a [`Value`], driven by its reflected layout.
//! Every pointer is followed through the bounded minidump reader; invalid strings, non-finite floats
//! and out-of-range counts are errors that name the address.

use crate::error::{Error, Result};
use crate::minidump::{at as add, element, span};
use crate::reflect::{Field, Kind, Layout};
use crate::ue::Ue;
use crate::value::Value;

/// Longest FString accepted, in UTF-16 units (the longest game-DB string is about 11k characters).
pub const MAX_STRING_UNITS: i32 = 1 << 20;
/// Largest TArray accepted inside a row.
pub const MAX_ARRAY: i32 = 1 << 20;

fn take<const N: usize>(buf: &[u8], at: u64, base: u64) -> Result<[u8; N]> {
    let start = usize::try_from(at).map_err(|_| Error::invalid(base, "offset"))?;
    let s = buf
        .get(start..start.saturating_add(N))
        .ok_or_else(|| Error::invalid(base.saturating_add(at), "field outside the element"))?;
    s.try_into()
        .map_err(|_| Error::invalid(base.saturating_add(at), "field outside the element"))
}

impl Ue<'_> {
    /// Decodes the struct of `layout` at `addr`.
    pub fn decode_struct(&self, addr: u64, layout: &Layout) -> Result<Value> {
        let buf = self.dump.read(addr, layout.size)?;
        self.decode_fields(&buf, addr, layout)
    }

    /// Decodes the fields of `layout` from `buf`, which holds the struct read from `addr`.
    pub fn decode_fields(&self, buf: &[u8], addr: u64, layout: &Layout) -> Result<Value> {
        let mut out = Vec::with_capacity(layout.fields.len());
        for f in &layout.fields {
            out.push((f.name.clone(), self.decode_field(buf, addr, f)?));
        }
        Ok(Value::Object(out))
    }

    fn decode_field(&self, buf: &[u8], base: u64, f: &Field) -> Result<Value> {
        if f.dim == 1 {
            return self.decode_one(buf, base, f.offset, f);
        }
        let mut items = Vec::new();
        for i in 0..u64::from(f.dim) {
            items.push(self.decode_one(buf, base, element(f.offset, i, f.size)?, f)?);
        }
        Ok(Value::Array(items))
    }

    /// Decodes one element of field `f` at offset `at` of `buf` (read from `base`).
    fn decode_one(&self, buf: &[u8], base: u64, at: u64, f: &Field) -> Result<Value> {
        let here = add(base, at)?;
        Ok(match &f.kind {
            Kind::Int(1) => Value::Int(i64::from(i8::from_le_bytes(take::<1>(buf, at, base)?))),
            Kind::Int(2) => Value::Int(i64::from(i16::from_le_bytes(take::<2>(buf, at, base)?))),
            Kind::Int(4) => Value::Int(i64::from(i32::from_le_bytes(take::<4>(buf, at, base)?))),
            Kind::Int(8) => Value::Int(i64::from_le_bytes(take::<8>(buf, at, base)?)),
            Kind::UInt(n) | Kind::Enum(n) => match n {
                1 => Value::UInt(u64::from(take::<1>(buf, at, base)?[0])),
                2 => Value::UInt(u64::from(u16::from_le_bytes(take::<2>(buf, at, base)?))),
                4 => Value::UInt(u64::from(u32::from_le_bytes(take::<4>(buf, at, base)?))),
                8 => Value::UInt(u64::from_le_bytes(take::<8>(buf, at, base)?)),
                _ => {
                    return Err(Error::invalid(
                        here,
                        format!("{}: integer width {n}", f.name),
                    ));
                }
            },
            Kind::Int(n) => {
                return Err(Error::invalid(
                    here,
                    format!("{}: integer width {n}", f.name),
                ));
            }
            Kind::Bool { byte_offset, mask } => {
                let b = take::<1>(buf, at + u64::from(*byte_offset), base)?[0];
                Value::Bool(b & mask != 0)
            }
            Kind::Float => {
                let v = f32::from_le_bytes(take::<4>(buf, at, base)?);
                if !v.is_finite() {
                    return Err(Error::invalid(
                        here,
                        format!("{}: non-finite float", f.name),
                    ));
                }
                Value::F32(v)
            }
            Kind::Double => {
                let v = f64::from_le_bytes(take::<8>(buf, at, base)?);
                if !v.is_finite() {
                    return Err(Error::invalid(
                        here,
                        format!("{}: non-finite double", f.name),
                    ));
                }
                Value::F64(v)
            }
            Kind::Str => Value::Str(self.fstring(take::<16>(buf, at, base)?, here)?),
            Kind::Name => {
                let b = take::<8>(buf, at, base)?;
                let (i, n) = split_name(b);
                Value::Str(self.name(i, n)?)
            }
            Kind::Text => {
                let data = u64::from_le_bytes(take::<8>(buf, at, base)?);
                if data == 0 {
                    return Err(Error::invalid(
                        here,
                        format!("{}: FText without text data", f.name),
                    ));
                }
                let at_str = add(data, self.layout.text_data_display_string)?;
                let raw: [u8; 16] = self
                    .dump
                    .read(at_str, 16)?
                    .try_into()
                    .map_err(|_| Error::invalid(at_str, "FText string"))?;
                Value::Str(self.fstring(raw, at_str)?)
            }
            Kind::Object => {
                let p = u64::from_le_bytes(take::<8>(buf, at, base)?);
                if p == 0 {
                    Value::Null
                } else {
                    Value::Str(self.object_path(p)?)
                }
            }
            Kind::SoftObject => {
                // TPersistentObjectPtr: weak pointer, then FSoftObjectPath {package FName, asset FName, sub path FString}.
                let (pi, pn) = split_name(take::<8>(buf, at + 8, base)?);
                let (ai, an) = split_name(take::<8>(buf, at + 16, base)?);
                let sub = self.fstring(take::<16>(buf, at + 24, base)?, add(here, 24)?)?;
                if pi == 0 && ai == 0 && sub.is_empty() {
                    Value::Null
                } else {
                    let mut s = format!("{}.{}", self.name(pi, pn)?, self.name(ai, an)?);
                    if !sub.is_empty() {
                        s.push(':');
                        s.push_str(&sub);
                    }
                    Value::Str(s)
                }
            }
            Kind::Struct(layout) => {
                let start = usize::try_from(at).map_err(|_| Error::invalid(here, "offset"))?;
                let end = start.saturating_add(
                    usize::try_from(layout.size).map_err(|_| Error::invalid(here, "size"))?,
                );
                let sub = buf
                    .get(start..end)
                    .ok_or_else(|| Error::invalid(here, "struct outside the element"))?;
                self.decode_fields(sub, here, layout)?
            }
            Kind::Array(inner) => {
                let b = take::<16>(buf, at, base)?;
                let (ptr, num, max) = split_array(b);
                if num < 0 || num > max || num > MAX_ARRAY {
                    return Err(Error::invalid(
                        here,
                        format!("{}: array count {num} of {max}", f.name),
                    ));
                }
                let n = u64::try_from(num).map_err(|_| Error::invalid(here, "count"))?;
                let data = self.dump.read(ptr, span(ptr, n, inner.size)?)?;
                let mut items = Vec::new();
                for i in 0..n {
                    let off = element(0, i, inner.size)?;
                    items.push(self.decode_one(&data, ptr, off, inner)?);
                }
                Value::Array(items)
            }
            Kind::Unsupported(class) => {
                return Err(Error::invalid(
                    here,
                    format!("{}: property kind {class} is not decoded", f.name),
                ));
            }
        })
    }

    /// Decodes an FString header (`data pointer, num, max`) found at `at`.
    pub fn fstring(&self, header: [u8; 16], at: u64) -> Result<String> {
        let (ptr, num, max) = split_array(header);
        if num == 0 {
            return Ok(String::new());
        }
        if num < 0 || num > max || num > MAX_STRING_UNITS {
            return Err(Error::invalid(at, format!("FString count {num} of {max}")));
        }
        let n = u64::try_from(num).map_err(|_| Error::invalid(at, "count"))?;
        let raw = self.dump.read(ptr, span(ptr, n, 2)?)?;
        let units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        match units.split_last() {
            Some((0, text)) => String::from_utf16(text)
                .map_err(|_| Error::invalid(ptr, "FString is not valid UTF-16")),
            _ => Err(Error::invalid(ptr, "FString is not NUL-terminated")),
        }
    }
}

fn split_name(b: [u8; 8]) -> (u32, u32) {
    let v = u64::from_le_bytes(b);
    (
        u32::try_from(v & 0xFFFF_FFFF).unwrap_or(0),
        u32::try_from(v >> 32).unwrap_or(0),
    )
}

/// Splits a TArray/FString header into data pointer, count and capacity.
pub fn split_array(b: [u8; 16]) -> (u64, i32, i32) {
    let [
        p0,
        p1,
        p2,
        p3,
        p4,
        p5,
        p6,
        p7,
        n0,
        n1,
        n2,
        n3,
        m0,
        m1,
        m2,
        m3,
    ] = b;
    (
        u64::from_le_bytes([p0, p1, p2, p3, p4, p5, p6, p7]),
        i32::from_le_bytes([n0, n1, n2, n3]),
        i32::from_le_bytes([m0, m1, m2, m3]),
    )
}
