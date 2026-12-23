//! Unreal property types of the dump, the class net cache and the SDK header as catalog types.
//!
//! The sources describe a property by its `FProperty` class (`IntProperty`, `StructProperty`, …)
//! and, where they know them, its struct, enum and array element. [`type_of`] turns that into a
//! [`RepTy`] with the wire width of enums, or into `unresolved:<what>` with the reason, so that an
//! open type is never coded (R-PROTO-1) and stays marked as `guessed` with its raw property class
//! (K69).

use std::collections::BTreeMap;
use std::path::Path;

use super::{LegacyError, read};
use crate::model::{CatalogFile, EnumDef, IntTy, RepTy};

/// A catalog enum and whether it is native (`/Script/...`) or a blueprint enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumEntry {
    /// The enum as in the catalog.
    pub def: EnumDef,
    /// Whether the enum comes from a native module; blueprint enums are in `blueprint.toml`.
    pub native: bool,
}

/// The enums of every `*.toml` below `dir` (no layering). An enum in a file named `blueprint.toml`
/// is a blueprint enum, every other one is native: the layout `import-legacy enums` writes.
pub fn enums_in(dir: &Path) -> Result<Vec<EnumEntry>, LegacyError> {
    let mut out = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let entries = std::fs::read_dir(&current).map_err(|source| LegacyError::Io {
            path: current.clone(),
            source,
        })?;
        let mut paths = Vec::new();
        for entry in entries {
            let path = entry
                .map_err(|source| LegacyError::Io {
                    path: current.clone(),
                    source,
                })?
                .path();
            paths.push(path);
        }
        paths.sort();
        for path in paths {
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "toml") {
                let file: CatalogFile =
                    toml::from_str(&read(&path)?).map_err(|e| LegacyError::Source {
                        file: path.display().to_string(),
                        line: 0,
                        message: e.to_string(),
                    })?;
                let native = path.file_name().is_none_or(|n| n != "blueprint.toml");
                out.extend(file.enums.into_iter().map(|def| EnumEntry { def, native }));
            }
        }
    }
    Ok(out)
}

/// Looks up catalog enums by the client's name.
pub(crate) struct EnumIndex<'a> {
    by_client: BTreeMap<&'a str, Vec<&'a EnumEntry>>,
}

/// The result of an enum lookup.
pub(crate) enum EnumLookup<'a> {
    /// The catalog name and the largest value, `_MAX` included (`UEnum::GetMaxEnumValue`).
    Found { name: &'a str, max: i64 },
    /// No catalog enum has the name.
    Missing,
    /// Several catalog enums have the name, and the owner does not decide between them.
    Ambiguous(Vec<&'a str>),
}

impl<'a> EnumIndex<'a> {
    pub(crate) fn new(entries: &'a [EnumEntry]) -> Self {
        let mut by_client: BTreeMap<&str, Vec<&EnumEntry>> = BTreeMap::new();
        for e in entries {
            let client = e.def.client_name.as_deref().unwrap_or(&e.def.name);
            by_client.entry(client).or_default().push(e);
        }
        Self { by_client }
    }

    /// The enum the client calls `client`. A native owner cannot use a blueprint enum, so when the
    /// name exists natively and as a blueprint enum, a native owner gets the native one.
    pub(crate) fn find(&self, client: &str, native_owner: bool) -> EnumLookup<'a> {
        let Some(candidates) = self.by_client.get(client) else {
            return EnumLookup::Missing;
        };
        let natives: Vec<_> = candidates.iter().filter(|e| e.native).collect();
        let chosen = match (candidates.as_slice(), natives.as_slice()) {
            ([only], _) => *only,
            (_, [native]) if native_owner => **native,
            _ => {
                return EnumLookup::Ambiguous(
                    candidates.iter().map(|e| e.def.name.as_str()).collect(),
                );
            }
        };
        let max = chosen.def.values.iter().map(|v| v.value).max().unwrap_or(0);
        EnumLookup::Found {
            name: &chosen.def.name,
            max,
        }
    }
}

/// `FMath::CeilLogTwo64`: the smallest `n` with `2^n >= value`; 0 for 0 and 1.
pub(crate) fn ceil_log2(value: u64) -> u32 {
    if value <= 1 {
        0
    } else {
        u64::BITS - (value - 1).leading_zeros()
    }
}

/// `FEnumProperty::GetMaxNetSerializeBits` and `FByteProperty::GetMaxNetSerializeBits`: enough
/// bits for every value up to the largest one, at most the width of the stored integer.
pub(crate) fn enum_bits(max: i64, width: u32) -> u8 {
    let max = u64::try_from(max).unwrap_or(0);
    let bits = ceil_log2(max.saturating_add(1)).min(width);
    u8::try_from(bits).unwrap_or(u8::MAX)
}

/// A property as a source describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Prop {
    /// The `FProperty` class, for example `IntProperty`.
    pub ty: String,
    /// Size in bytes, where known.
    pub size: Option<u64>,
    /// Struct of a `StructProperty`.
    pub struct_type: Option<String>,
    /// Enum of an `EnumProperty` or `ByteProperty`.
    pub enum_name: Option<String>,
    /// The largest enum value the source gives, `_MAX` included.
    pub enum_max: Option<i64>,
    /// Whether a `ByteProperty` without `enum_name` is known to have no enum. The dump leaves out
    /// the enum of `ByteProperty` function parameters (`TEnumAsByte`), so for them it is not.
    pub byte_enum_known: bool,
    /// Element of an `ArrayProperty`; `None` when the source does not know it.
    pub inner: Option<Box<Prop>>,
}

/// A catalog type with the reason why it is guessed, if it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Typed {
    pub ty: RepTy,
    pub bits: Option<u8>,
    /// Why the type is not established: the field gets `status = "guessed"` and this note.
    pub guessed: Option<String>,
}

impl Typed {
    fn plain(ty: RepTy) -> Self {
        Self {
            ty,
            bits: None,
            guessed: None,
        }
    }

    fn open(what: &str, why: String) -> Self {
        Self {
            ty: RepTy::Unresolved(what.to_owned()),
            bits: None,
            guessed: Some(why),
        }
    }
}

/// Structs with their own replicated form, by the client's name without `F`. The ones with a
/// catalog type become that type; [`NET_SERIALIZER_STRUCTS`] have none yet.
const PLAIN_STRUCTS: [(&str, RepTy); 15] = [
    ("Vector", RepTy::Vector),
    ("Vector2D", RepTy::Vector2d),
    ("Vector_NetQuantize", RepTy::VectorQ),
    ("Vector_NetQuantize10", RepTy::VectorQ10),
    ("Vector_NetQuantize100", RepTy::VectorQ100),
    ("Vector_NetQuantizeNormal", RepTy::VectorQNormal),
    ("Rotator", RepTy::Rotator),
    ("Quat", RepTy::Quat),
    ("DateTime", RepTy::DateTime),
    ("UniqueNetIdRepl", RepTy::UniqueNetId),
    ("RepMovement", RepTy::RepMovement),
    ("RootMotionSourceGroup", RepTy::RootMotionSourceGroup),
    ("CharacterServerMovePackedBits", RepTy::ServerMovePackedBits),
    (
        "CharacterMoveResponsePackedBits",
        RepTy::MoveResponsePackedBits,
    ),
    (
        "NetLevelVisibilityTransactionId",
        RepTy::LevelVisibilityTransactionId,
    ),
];

/// Engine structs with `WithNetSerializer` whose wire form the catalog has no type for. Their
/// members do not describe the wire, so they are not imported as `[[struct]]`.
pub(crate) const NET_SERIALIZER_STRUCTS: [&str; 1] = [
    // UpdateLevelVisibilityLevelInfo.h:106, TStructOpsTypeTraits WithNetSerializer = true.
    "UpdateLevelVisibilityLevelInfo",
];

/// Whether a struct of that name is imported as a `[[struct]]` of its members.
pub(crate) fn is_member_struct(name: &str) -> bool {
    !PLAIN_STRUCTS.iter().any(|(n, _)| *n == name) && !NET_SERIALIZER_STRUCTS.contains(&name)
}

/// The catalog type of a property. `native_owner` says whether the class or struct that declares it
/// is native, which decides between a native and a blueprint enum of the same name.
pub(crate) fn type_of(p: &Prop, enums: &EnumIndex<'_>, native_owner: bool) -> Typed {
    let int = |t| Typed::plain(RepTy::Int(t));
    match p.ty.as_str() {
        "BoolProperty" => Typed::plain(RepTy::Bool),
        "Int8Property" => int(IntTy::I8),
        "Int16Property" => int(IntTy::I16),
        "IntProperty" => int(IntTy::I32),
        "Int64Property" => int(IntTy::I64),
        "UInt16Property" => int(IntTy::U16),
        "UInt32Property" => int(IntTy::U32),
        "UInt64Property" => int(IntTy::U64),
        "FloatProperty" => Typed::plain(RepTy::F32),
        "DoubleProperty" => Typed::plain(RepTy::F64),
        "StrProperty" => Typed::plain(RepTy::FString),
        "NameProperty" => Typed::plain(RepTy::FName),
        "ObjectProperty" | "ClassProperty" | "WeakObjectProperty" => Typed::plain(RepTy::Object),
        "ByteProperty" => match &p.enum_name {
            Some(e) => enum_type(e, p.enum_max, 8, enums, native_owner),
            None if p.byte_enum_known => int(IntTy::U8),
            None => Typed {
                ty: RepTy::Int(IntTy::U8),
                bits: None,
                guessed: Some(
                    "the dump leaves out the enum of a ByteProperty parameter (TEnumAsByte): \
                     with an enum the wire width is smaller than 8 bits"
                        .into(),
                ),
            },
        },
        "EnumProperty" => match &p.enum_name {
            Some(e) => {
                let width = p.size.map_or(8, |s| s.saturating_mul(8));
                let width = u32::try_from(width).unwrap_or(64);
                enum_type(e, p.enum_max, width, enums, native_owner)
            }
            None => Typed::open(
                "EnumProperty",
                "the sources do not name the enum of this EnumProperty".into(),
            ),
        },
        "StructProperty" => match p.struct_type.as_deref() {
            Some(s) => {
                if let Some((_, ty)) = PLAIN_STRUCTS.iter().find(|(n, _)| *n == s) {
                    Typed::plain(ty.clone())
                } else if NET_SERIALIZER_STRUCTS.contains(&s) {
                    Typed::open(
                        s,
                        format!(
                            "{s} has its own net serializer, which the catalog has no type for"
                        ),
                    )
                } else {
                    Typed::plain(RepTy::Struct(s.to_owned()))
                }
            }
            None => Typed::open(
                "StructProperty",
                "the sources do not name the struct".into(),
            ),
        },
        "ArrayProperty" => match &p.inner {
            Some(inner) => {
                let element = type_of(inner, enums, native_owner);
                match element.ty {
                    RepTy::Array(_) => Typed::open(
                        "ArrayProperty",
                        "an array of arrays cannot be replicated".into(),
                    ),
                    ty => Typed {
                        ty: RepTy::Array(Box::new(ty)),
                        bits: element.bits,
                        guessed: element.guessed,
                    },
                }
            }
            None => Typed::open(
                "ArrayProperty",
                "the sources do not give the element type of this array".into(),
            ),
        },
        "TextProperty" => Typed::open(
            "TextProperty",
            "FText is replicated by its own serializer, which the catalog has no type for".into(),
        ),
        other => Typed::open(other, format!("{other} has no catalog type")),
    }
}

fn enum_type(
    client: &str,
    source_max: Option<i64>,
    width: u32,
    enums: &EnumIndex<'_>,
    native_owner: bool,
) -> Typed {
    match enums.find(client, native_owner) {
        EnumLookup::Found { name, max } => {
            let guessed = source_max.filter(|m| *m != max).map(|m| {
                format!(
                    "the source gives {m} as the largest value of {client}, the catalog enum {max}"
                )
            });
            Typed {
                ty: RepTy::Enum(name.to_owned()),
                bits: Some(enum_bits(max, width)),
                guessed,
            }
        }
        EnumLookup::Missing => Typed::open(client, format!("no catalog enum is named {client}")),
        EnumLookup::Ambiguous(names) => Typed::open(
            client,
            format!(
                "{client} is the client name of {}; the owner does not decide which",
                names.join(" and ")
            ),
        ),
    }
}

/// The name of a blueprint struct member without the suffix the editor adds
/// (`Type_2_80BE729B426CF6258A807DAD34194517` → `Type`), or `None` when it has none.
pub(crate) fn strip_bp_suffix(name: &str) -> Option<&str> {
    let (rest, guid) = name.rsplit_once('_')?;
    let (base, number) = rest.rsplit_once('_')?;
    let is_guid = guid.len() == 32 && guid.bytes().all(|b| b.is_ascii_hexdigit());
    let is_number = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    (is_guid && is_number && !base.is_empty()).then_some(base)
}

/// A catalog name for a client name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Named {
    pub name: String,
    /// The client's name when `name` differs.
    pub client_name: Option<String>,
    /// Why the name differs, when a table row renamed it.
    pub basis: Option<String>,
    /// Whether the table row says the new name rests on an inference.
    pub guessed: bool,
}

/// The catalog name of the parameter, member or field `client` of `owner` with type `ty`: the
/// blueprint suffix removed, then the row of the fix table, then the keyword rule (an enum-typed
/// name takes its enum's name without `E`, any other gets the suffix `Value`).
pub(crate) fn name_for(
    client: &str,
    owner: &str,
    ty: &RepTy,
    fixes: &super::udp_fixes::UdpFixes,
) -> Named {
    let (name, basis, guessed) = if let Some(row) = fixes.renamed(owner, client) {
        (
            row.new.clone(),
            Some(format!("Renamed: {}", row.basis)),
            row.guessed,
        )
    } else {
        let base = strip_bp_suffix(client).unwrap_or(client);
        let name = match crate::ident::snake(base) {
            Err(crate::ident::IdentError::Keyword(_)) => match ty.element() {
                RepTy::Enum(e) => {
                    let e = e.rsplit('_').next().unwrap_or(e);
                    let bare = e
                        .strip_prefix('E')
                        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()));
                    bare.unwrap_or(e).to_owned()
                }
                _ => format!("{base}Value"),
            },
            _ => base.to_owned(),
        };
        (name, None, false)
    };
    let client_name = (name != client).then(|| client.to_owned());
    Named {
        name,
        client_name,
        basis,
        guessed,
    }
}

/// The note of a field: why its type is guessed, then why it was renamed.
pub(crate) fn join_notes(type_note: Option<String>, name_note: Option<String>) -> Option<String> {
    match (type_note, name_note) {
        (Some(t), Some(n)) => Some(super::text::join_sentences([t.as_str(), n.as_str()])),
        (t, n) => t.or(n),
    }
}

/// `//Game/MMO/Blueprints/X/X_C` (the dump's path: package, `/`, object) as the object path
/// `/Game/MMO/Blueprints/X.X_C`, the form the engine exports.
pub(crate) fn object_path(dump_path: &str) -> Option<String> {
    let path = dump_path.strip_prefix('/')?;
    let (package, object) = path.rsplit_once('/')?;
    (package.starts_with('/') && !object.is_empty()).then(|| format!("{package}.{object}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_follow_the_engine() {
        assert_eq!(ceil_log2(0), 0);
        assert_eq!(ceil_log2(1), 0);
        assert_eq!(ceil_log2(4), 2);
        assert_eq!(ceil_log2(5), 3);
        assert_eq!(ceil_log2(257), 9);
        // ENetRole: ROLE_MAX = 4 → 3 bits; a byte enum with _MAX = 256 stays at 8 bits.
        assert_eq!(enum_bits(4, 8), 3);
        assert_eq!(enum_bits(3, 8), 2);
        assert_eq!(enum_bits(256, 8), 8);
    }

    #[test]
    fn blueprint_suffix_and_object_path() {
        assert_eq!(
            strip_bp_suffix("Type_2_80BE729B426CF6258A807DAD34194517"),
            Some("Type")
        );
        assert_eq!(strip_bp_suffix("Slot_Item"), None);
        assert_eq!(
            object_path("//Game/MMO/Blueprints/MMOPlayerController/MMOPlayerController_C")
                .as_deref(),
            Some("/Game/MMO/Blueprints/MMOPlayerController.MMOPlayerController_C")
        );
        assert_eq!(
            object_path("//Script/Engine/WorldSettings").as_deref(),
            Some("/Script/Engine.WorldSettings")
        );
    }
}
