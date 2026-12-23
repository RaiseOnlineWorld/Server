//! Readers of the UDP sources shared by `import-legacy udp` and `import-legacy rpc`: the class net
//! cache tables, the UE5CEDumper dump and the SDK header.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::LegacyError;
use super::ue::Prop;

/// The name the class net cache tables are cited with.
pub(crate) const CLASS_NET: &str = "class-net-field-tables.json";
/// The name the dump is cited with (executable prefix removed, as `import-legacy enums` does).
pub(crate) const DUMP: &str = "dump-20261204-193545-Ingame.jsonl";
/// The name the SDK header is cited with.
pub(crate) const SDK: &str = "SDK-Ingame.h";

/// `FUNC_Net`: the function is replicated.
const FUNC_NET: u64 = 0x40;
/// `CPF_Net`: the property is replicated.
const CPF_NET: u64 = 0x20;

pub(crate) fn json<T: serde::de::DeserializeOwned>(
    text: &str,
    file: &str,
) -> Result<T, LegacyError> {
    serde_json::from_str(text).map_err(|e| LegacyError::Source {
        file: file.to_owned(),
        line: e.line(),
        message: e.to_string(),
    })
}

/// `class-net-field-tables.json`.
#[derive(Debug, Deserialize)]
pub(crate) struct ClassNet {
    pub classes: BTreeMap<String, NetClass>,
}

/// The `FClassNetCache` of one class: properties and RPCs, in field-index order.
#[derive(Debug, Deserialize)]
pub(crate) struct NetClass {
    #[serde(rename = "maxIndex")]
    pub max_index: u16,
    pub fields: Vec<NetField>,
}

/// One entry of the class net cache.
#[derive(Debug, Deserialize)]
pub(crate) struct NetField {
    pub index: u16,
    /// Declaring class.
    pub class: String,
    /// `property` or `rpc`.
    pub kind: String,
    pub name: String,
    #[serde(rename = "type", default)]
    pub ty: Option<String>,
    #[serde(default)]
    pub flags: Option<String>,
    #[serde(default)]
    pub net: Vec<String>,
    #[serde(default)]
    pub params: Vec<NetParam>,
}

/// A parameter of an RPC.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct NetParam {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub struct_type: Option<String>,
    #[serde(rename = "enum", default)]
    pub enum_name: Option<String>,
    #[serde(rename = "enumMax", default)]
    pub enum_max: Option<i64>,
    #[serde(default)]
    pub inner_type: Option<String>,
    #[serde(default)]
    pub inner_struct: Option<String>,
}

impl NetParam {
    /// The parameter as a property. The dump leaves out the enum of byte parameters, and an inner
    /// type `?` means that the live read did not find it.
    pub(crate) fn prop(&self) -> Prop {
        let inner = self.inner_type.as_deref().filter(|t| *t != "?").map(|t| {
            Box::new(Prop {
                ty: t.to_owned(),
                struct_type: self.inner_struct.clone(),
                ..Prop::default()
            })
        });
        Prop {
            ty: self.ty.clone(),
            size: self.size,
            struct_type: self.struct_type.clone(),
            enum_name: self.enum_name.clone(),
            enum_max: self.enum_max,
            byte_enum_known: false,
            inner,
        }
    }

    /// Struct names the parameter uses.
    pub(crate) fn structs(&self) -> impl Iterator<Item = &str> {
        let inner = self
            .inner_struct
            .as_deref()
            .filter(|_| self.inner_type.as_deref() == Some("StructProperty"));
        self.struct_type.as_deref().into_iter().chain(inner)
    }
}

/// A class or struct of the dump.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DumpRecord {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(rename = "super", default)]
    pub super_name: String,
    #[serde(default)]
    pub props: Vec<DumpProp>,
    #[serde(default)]
    pub funcs: Vec<DumpFunc>,
}

/// A property of a dump record.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DumpProp {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub prop_flags: Option<String>,
    #[serde(default)]
    pub struct_type: Option<String>,
    #[serde(rename = "enum", default)]
    pub enum_name: Option<String>,
}

/// A function of a dump class.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DumpFunc {
    pub flags: String,
}

fn hex(text: &str) -> u64 {
    u64::from_str_radix(text.trim_start_matches("0x"), 16).unwrap_or(0)
}

impl DumpProp {
    pub(crate) fn is_replicated(&self) -> bool {
        self.prop_flags
            .as_deref()
            .is_some_and(|f| hex(f) & CPF_NET != 0)
    }
}

impl DumpFunc {
    pub(crate) fn is_net(&self) -> bool {
        hex(&self.flags) & FUNC_NET != 0
    }
}

/// The class and struct records of the dump, by name.
#[derive(Debug, Default)]
pub(crate) struct Dump {
    pub classes: BTreeMap<String, DumpRecord>,
    pub structs: BTreeMap<String, DumpRecord>,
}

impl Dump {
    /// Reads the JSONL dump; enum, meta and summary lines are skipped.
    pub(crate) fn parse(text: &str) -> Result<Self, LegacyError> {
        let mut dump = Self::default();
        for (index, line) in text.lines().enumerate() {
            let head = line.get(..40).unwrap_or(line);
            let is_class = head.contains("\"class\"");
            let is_struct = head.contains("\"struct\"");
            if !is_class && !is_struct {
                continue;
            }
            let record: DumpRecord =
                serde_json::from_str(line).map_err(|e| LegacyError::Source {
                    file: DUMP.into(),
                    line: index + 1,
                    message: e.to_string(),
                })?;
            let map = match record.kind.as_str() {
                "class" => &mut dump.classes,
                "struct" => &mut dump.structs,
                _ => continue,
            };
            map.entry(record.name.clone()).or_insert(record);
        }
        Ok(dump)
    }
}

/// The C++ member types of the SDK header, by struct and member name.
#[derive(Debug, Default)]
pub(crate) struct Sdk {
    members: BTreeMap<String, BTreeMap<String, String>>,
}

impl Sdk {
    /// Reads `struct Name [: public Super] { <type> <name>; // … }` blocks.
    pub(crate) fn parse(text: &str) -> Self {
        let mut sdk = Self::default();
        let mut current: Option<String> = None;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("struct ") {
                let name = rest.split(" :").next().unwrap_or(rest).trim();
                if !name.is_empty() && !name.contains(';') {
                    current = Some(name.to_owned());
                }
                continue;
            }
            if line.starts_with("};") {
                current = None;
                continue;
            }
            let Some(name) = &current else { continue };
            let Some((decl, _)) = line.split_once(';') else {
                continue;
            };
            let decl = decl.split(" : ").next().unwrap_or(decl).trim();
            let Some((ty, member)) = decl.rsplit_once(' ') else {
                continue;
            };
            sdk.members
                .entry(name.clone())
                .or_default()
                .insert(member.to_owned(), ty.trim().to_owned());
        }
        sdk
    }

    /// The C++ type of a member.
    pub(crate) fn member(&self, owner: &str, member: &str) -> Option<&str> {
        self.members.get(owner)?.get(member).map(String::as_str)
    }
}

/// The property a C++ type of the SDK header stands for, as array element or byte member: `struct X`,
/// `class X*`, the integer and float types, `FString`, `FName`, `FText`, and an enum name.
pub(crate) fn sdk_prop(ctype: &str) -> Option<Prop> {
    let plain = |ty: &str| {
        Some(Prop {
            ty: ty.to_owned(),
            byte_enum_known: true,
            ..Prop::default()
        })
    };
    if let Some(s) = ctype.strip_prefix("struct ") {
        return Some(Prop {
            ty: "StructProperty".into(),
            struct_type: Some(s.trim().to_owned()),
            ..Prop::default()
        });
    }
    if ctype.starts_with("class ") && ctype.ends_with('*') {
        return plain("ObjectProperty");
    }
    match ctype {
        "bool" => plain("BoolProperty"),
        "int8_t" => plain("Int8Property"),
        "uint8_t" => plain("ByteProperty"),
        "int16_t" => plain("Int16Property"),
        "uint16_t" => plain("UInt16Property"),
        "int32_t" => plain("IntProperty"),
        "uint32_t" => plain("UInt32Property"),
        "int64_t" => plain("Int64Property"),
        "uint64_t" => plain("UInt64Property"),
        "float" => plain("FloatProperty"),
        "double" => plain("DoubleProperty"),
        "FString" => plain("StrProperty"),
        "FName" => plain("NameProperty"),
        "FText" => plain("TextProperty"),
        other
            if other.starts_with(|c: char| c.is_ascii_uppercase())
                && other
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_') =>
        {
            // An enum stored in a byte; an EnumProperty element has the same width unless the
            // enum reaches 256.
            Some(Prop {
                ty: "ByteProperty".into(),
                enum_name: Some(other.to_owned()),
                byte_enum_known: true,
                ..Prop::default()
            })
        }
        _ => None,
    }
}

/// A dump property with what the SDK header adds: the enum of a byte member and the element of an
/// array.
pub(crate) fn member_prop(p: &DumpProp, owner: &str, sdk: &Sdk) -> Prop {
    let ctype = sdk.member(owner, &p.name);
    let mut prop = Prop {
        ty: p.ty.clone(),
        size: p.size,
        struct_type: p.struct_type.clone(),
        enum_name: p.enum_name.clone(),
        enum_max: None,
        byte_enum_known: ctype.is_some(),
        inner: None,
    };
    match p.ty.as_str() {
        "ByteProperty" if prop.enum_name.is_none() => {
            if let Some(e) = ctype.filter(|c| *c != "uint8_t") {
                prop.enum_name = Some(e.to_owned());
            }
        }
        "ArrayProperty" => {
            prop.inner = ctype
                .and_then(|c| c.strip_prefix("TArray<")?.strip_suffix('>'))
                .and_then(sdk_prop)
                .map(Box::new);
        }
        _ => {}
    }
    prop
}
