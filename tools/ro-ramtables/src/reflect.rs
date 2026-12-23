//! Struct layouts from the dump's reflection data. A layout lists every property with its kind, offset
//! and size, so the element stride of a container follows from the struct size and alignment instead
//! of being configured.

use crate::error::{Error, Result};
use crate::minidump::at as add;
use crate::ue::Ue;

/// Nesting limit for struct-in-struct and array-of-struct properties.
const MAX_DEPTH: usize = 16;
const MAX_FIELDS: usize = 4096;

/// The kind of a reflected property, as far as this tool decodes it.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Signed integer of 1, 2, 4 or 8 bytes.
    Int(u8),
    /// Unsigned integer of 1, 2, 4 or 8 bytes (ByteProperty without enum included).
    UInt(u8),
    /// Enum stored in an unsigned integer of the given size.
    Enum(u8),
    /// Bitfield or plain bool: byte offset within the property and the bit mask.
    Bool {
        /// Byte offset added to the property offset.
        byte_offset: u8,
        /// Bit mask in that byte.
        mask: u8,
    },
    /// 32-bit float.
    Float,
    /// 64-bit float.
    Double,
    /// FString.
    Str,
    /// FName.
    Name,
    /// FText (display string through ITextData).
    Text,
    /// Hard object or class reference (written as the object path).
    Object,
    /// Soft object or class reference (written as the asset path).
    SoftObject,
    /// Nested struct.
    Struct(Box<Layout>),
    /// TArray of the inner property.
    Array(Box<Field>),
    /// A property kind this tool does not decode (its class name).
    Unsupported(String),
}

/// One property.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Property name as reflected (user-defined struct suffixes removed).
    pub name: String,
    /// Kind.
    pub kind: Kind,
    /// Offset in the owning struct.
    pub offset: u64,
    /// Element size.
    pub size: u64,
    /// Static array dimension.
    pub dim: u32,
}

/// A struct layout.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// Struct name.
    pub name: String,
    /// PropertiesSize.
    pub size: u64,
    /// MinAlignment.
    pub align: u64,
    /// Properties of the struct and its super structs, in memory order of declaration.
    pub fields: Vec<Field>,
}

/// Removes the `_<number>_<32 hex digits>` suffix that the editor adds to user-defined struct members.
pub fn clean_member_name(name: &str) -> String {
    let parts: Vec<&str> = name.rsplitn(3, '_').collect();
    if let [guid, number, base] = parts.as_slice()
        && guid.len() == 32
        && guid.chars().all(|c| c.is_ascii_hexdigit())
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
        && !base.is_empty()
    {
        return (*base).to_owned();
    }
    name.to_owned()
}

impl Layout {
    /// Element stride of `TMap<int32, Self>` in a TSet sparse array, and the value offset in it.
    ///
    /// The pair is `{int32 key; Self value}`, followed by the hash link and hash index (two int32); the
    /// element is aligned to the larger of 4 and the struct alignment.
    pub fn map_element(&self) -> (u64, u64) {
        let a = self.align.max(4);
        let value_offset = align_up(4, self.align.max(1));
        let pair = align_up(value_offset + self.size, a);
        (align_up(pair + 8, a), value_offset)
    }
}

/// Rounds `x` up to a multiple of `a` (a > 0).
pub fn align_up(x: u64, a: u64) -> u64 {
    x.div_ceil(a) * a
}

impl Ue<'_> {
    /// The layout of the struct at `addr`, super structs included.
    pub fn layout(&self, addr: u64) -> Result<Layout> {
        self.layout_at(addr, 0)
    }

    fn layout_at(&self, addr: u64, depth: usize) -> Result<Layout> {
        if depth > MAX_DEPTH {
            return Err(Error::invalid(addr, "struct nesting too deep"));
        }
        let l = self.layout;
        let size = u64::from(self.dump.u32(add(addr, l.ustruct_properties_size)?)?);
        let align = u64::from(self.dump.u16(add(addr, l.ustruct_min_alignment)?)?);
        if align == 0 || align > 64 || !align.is_power_of_two() {
            return Err(Error::invalid(addr, format!("struct alignment {align}")));
        }
        let mut chain = vec![addr];
        let mut sup = self.dump.u64(add(addr, l.ustruct_super)?)?;
        while sup != 0 {
            if chain.len() > MAX_DEPTH {
                return Err(Error::invalid(addr, "super chain too long"));
            }
            chain.push(sup);
            sup = self.dump.u64(add(sup, l.ustruct_super)?)?;
        }
        let mut fields = Vec::new();
        for s in chain.iter().rev() {
            let mut p = self.dump.u64(add(*s, l.ustruct_child_properties)?)?;
            while p != 0 {
                if fields.len() > MAX_FIELDS {
                    return Err(Error::invalid(addr, "too many properties"));
                }
                fields.push(self.field(p, depth)?);
                p = self.dump.u64(add(p, l.ffield_next)?)?;
            }
        }
        for f in &fields {
            let end = f
                .offset
                .checked_add(f.size.saturating_mul(u64::from(f.dim)));
            if end.is_none_or(|e| e > size) {
                return Err(Error::invalid(
                    addr,
                    format!("property {} lies outside the struct", f.name),
                ));
            }
        }
        Ok(Layout {
            name: self.object_name(addr)?,
            size,
            align,
            fields,
        })
    }

    fn field(&self, p: u64, depth: usize) -> Result<Field> {
        let l = self.layout;
        let name = clean_member_name(&self.fname_at(add(p, l.ffield_name)?)?);
        let class = self.dump.u64(add(p, l.ffield_class)?)?;
        let class_name = self.fname_at(add(class, l.ffieldclass_name)?)?;
        let dim = self.dump.u32(add(p, l.property_array_dim)?)?;
        let size = u64::from(self.dump.u32(add(p, l.property_element_size)?)?);
        let offset = u64::from(self.dump.u32(add(p, l.property_offset)?)?);
        if dim == 0 || dim > 4096 {
            return Err(Error::invalid(
                p,
                format!("property {name}: array dim {dim}"),
            ));
        }
        let width = || u8::try_from(size).map_err(|_| Error::invalid(p, "integer size"));
        let kind = match class_name.as_str() {
            "Int8Property" | "Int16Property" | "IntProperty" | "Int64Property" => {
                Kind::Int(width()?)
            }
            "ByteProperty" | "UInt16Property" | "UInt32Property" | "UInt64Property" => {
                if class_name == "ByteProperty" && self.dump.u64(add(p, l.property_data)?)? != 0 {
                    Kind::Enum(1)
                } else {
                    Kind::UInt(width()?)
                }
            }
            "EnumProperty" => Kind::Enum(width()?),
            "BoolProperty" => {
                let b = self.dump.read(add(p, l.property_data)?, 4)?;
                match b.as_slice() {
                    [_field_size, byte_offset, mask, _field_mask] => Kind::Bool {
                        byte_offset: *byte_offset,
                        mask: *mask,
                    },
                    _ => return Err(Error::invalid(p, "bool property")),
                }
            }
            "FloatProperty" => Kind::Float,
            "DoubleProperty" => Kind::Double,
            "StrProperty" => Kind::Str,
            "NameProperty" => Kind::Name,
            "TextProperty" => Kind::Text,
            "ObjectProperty" | "ClassProperty" | "ObjectPtrProperty" | "ClassPtrProperty" => {
                Kind::Object
            }
            "SoftObjectProperty" | "SoftClassProperty" => Kind::SoftObject,
            "StructProperty" => {
                let s = self.dump.u64(add(p, l.property_data)?)?;
                Kind::Struct(Box::new(self.layout_at(s, depth + 1)?))
            }
            "ArrayProperty" => {
                let inner = self.dump.u64(add(p, l.property_data2)?)?;
                Kind::Array(Box::new(self.field(inner, depth + 1)?))
            }
            other => Kind::Unsupported(other.to_owned()),
        };
        Ok(Field {
            name,
            kind,
            offset,
            size,
            dim,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(size: u64, align: u64) -> Layout {
        Layout {
            name: "S".into(),
            size,
            align,
            fields: Vec::new(),
        }
    }

    #[test]
    fn map_element_stride_follows_the_struct_alignment() {
        // 4-aligned structs pack the pair and the two hash ints without padding (MAGIC_TRIGGER, RANK_REWARDS).
        assert_eq!(layout(0x28, 4).map_element(), (52, 4));
        assert_eq!(layout(0x30, 4).map_element(), (60, 4));
        assert_eq!(layout(0x34, 4).map_element(), (64, 4));
        // 8-aligned structs start at offset 8 (RATE_INFO_MONSTER, ITEMTABLE).
        assert_eq!(layout(0x28, 8).map_element(), (56, 8));
        assert_eq!(layout(0xF8, 8).map_element(), (264, 8));
    }

    #[test]
    fn user_defined_struct_suffixes_are_removed() {
        assert_eq!(
            clean_member_name("Category_51_02F7E3B1472CCCD9B03C9AAA3760BFCF"),
            "Category"
        );
        assert_eq!(clean_member_name("Skill_Point10"), "Skill_Point10");
        assert_eq!(clean_member_name("A_1_XYZ"), "A_1_XYZ");
    }
}
