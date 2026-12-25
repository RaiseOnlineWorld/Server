//! Types of replicated fields, RPC parameters and struct members.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::IntTy;

/// Type of a replicated value, written as a string. The encodings are those of Unreal's
/// `NetSerializeItem`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum RepTy {
    /// `u8` … `i64`, little-endian.
    Int(IntTy),
    /// `enum:<Name>`: an enum of the catalog. The field's `bits` gives the width and is mandatory.
    Enum(String),
    /// `struct:<Name>`: a `[[struct]]` of the catalog, member by member.
    Struct(String),
    /// `array:<element type>`: `u16` element count, then the elements. In a property tape the
    /// elements carry handles, counted over the flattened members of the element type, and a
    /// handle 0 ends them.
    Array(Box<RepTy>),
    /// `bool`: one bit.
    Bool,
    /// `f32`
    F32,
    /// `f64`
    F64,
    /// `fstring`: Unreal `FString`.
    FString,
    /// `fname`: Unreal `FName`, hard-coded index or string and number.
    FName,
    /// `object`: an object, class or weak object reference, as `UPackageMapClient::SerializeObject`
    /// writes it outside export bunches (`InternalLoadObject`, `PackageMapClient.cpp`): the NetGUID
    /// as a packed 64-bit integer (0 is no object). After the default GUID 1 follow the export
    /// flags (one byte: bit 0 has path, bit 1 no load, bit 2 has network checksum) and, with a
    /// path, the outer object (the same form, nested at most 16 deep), the name as `FString` and,
    /// with a checksum, a 32-bit checksum.
    Object,
    /// `vector`: `FVector`, three doubles.
    Vector,
    /// `vector2d`: `FVector2D` with its own net serializer.
    Vector2d,
    /// `vector_q`: `FVector_NetQuantize`.
    VectorQ,
    /// `vector_q10`: `FVector_NetQuantize10`.
    VectorQ10,
    /// `vector_q100`: `FVector_NetQuantize100`.
    VectorQ100,
    /// `vector_qnormal`: `FVector_NetQuantizeNormal`.
    VectorQNormal,
    /// `rotator`: `FRotator`, compressed to shorts.
    Rotator,
    /// `quat`: `FQuat` with its own net serializer.
    Quat,
    /// `date_time`: `FDateTime`, `i64` ticks.
    DateTime,
    /// `unique_net_id`: `FUniqueNetIdRepl`.
    UniqueNetId,
    /// `rep_movement`: `FRepMovement` as `FRepMovement::NetSerialize` writes it
    /// (`ReplicatedState.cpp:67-160`) for the current net version: 4 flag bits, location, rotation,
    /// linear velocity, angular velocity with `bRepPhysics`, packed server frame and physics handle
    /// when flagged, the `bRepAcceleration` bit and the acceleration. The vectors are packed vectors
    /// whose header carries the bit count, so the actor's location and velocity quantization levels
    /// only scale the values; the rotation is in the `ByteComponents` form, the engine default
    /// (`ReplicatedState.cpp:36`) that the field note must confirm for the class.
    RepMovement,
    /// `root_motion_source_group`: `FRootMotionSourceGroup` as its `NetSerialize` writes it
    /// (`RootMotionSource.cpp:2115-2152`): three 32-bit bools, `FVector_NetQuantize10`, a 32-bit
    /// bool, a flags byte and two source counts. The polymorphic sources are not modelled: the codec
    /// writes both counts as 0 and refuses to read a source.
    RootMotionSourceGroup,
    /// `server_move_packed_bits`: `FCharacterServerMovePackedBits`.
    ServerMovePackedBits,
    /// `move_response_packed_bits`: `FCharacterMoveResponsePackedBits`.
    MoveResponsePackedBits,
    /// `level_visibility_transaction_id`: `FNetLevelVisibilityTransactionId`.
    LevelVisibilityTransactionId,
    /// `level_visibility_info`: `FUpdateLevelVisibilityLevelInfo` as its `NetSerialize` writes it
    /// (`UpdateLevelVisibilityLevelInfo.cpp`): five flag bits (the file name is the package name, the
    /// level is visible, the client wants to make it visible, the cook package is the package, there is
    /// no cook package), the package name, the file name and the cook package name where a flag does not
    /// replace them, and the transaction id.
    LevelVisibilityInfo,
    /// `ftext_empty`: an `FText` whose only catalogued value is the empty text, the engine's zero
    /// value of an RPC parameter, which is never sent (its send bit is 0). A codec writes only the
    /// empty text and refuses to read a sent one (Phase 3 Task 30 ruling on G-P3-35, every captured
    /// `OpenLootContainer.Name`); a parameter that carries text is an [`Self::FTextSource`].
    FTextEmpty,
    /// `soft_object_path`: a soft object or class pointer (`FNetBitWriter::operator<<(FSoftObjectPtr&)`,
    /// UE 5.8.2 `CoreNet.cpp:454-497`): a bit that says "by path", then the path as an `FString`. The
    /// other form (a NetGUID, for an object without a stable name) has no codec.
    SoftObjectPath,
    /// `ftext_source`: an `FText` that is a source text (history type `Base`): flags `u32`, history
    /// type `u8` 0, then namespace, key and source as `FString`. Every other history has no codec.
    FTextSource,
    /// `unresolved:<what the source says>`: the type is not known. Reported by validation; no code
    /// can be generated for it.
    Unresolved(String),
    /// Any other string. Kept so that validation can report it instead of failing to load.
    Unknown(String),
}

/// The types without an argument. The structs in this list have their own net serializer in the
/// engine (`WithNetSerializer`), so their members do not describe the wire.
static PLAIN: [(&str, RepTy); 25] = [
    ("bool", RepTy::Bool),
    ("f32", RepTy::F32),
    ("f64", RepTy::F64),
    ("fstring", RepTy::FString),
    ("fname", RepTy::FName),
    ("object", RepTy::Object),
    ("vector", RepTy::Vector),
    ("vector2d", RepTy::Vector2d),
    ("vector_q", RepTy::VectorQ),
    ("vector_q10", RepTy::VectorQ10),
    ("vector_q100", RepTy::VectorQ100),
    ("vector_qnormal", RepTy::VectorQNormal),
    ("rotator", RepTy::Rotator),
    ("quat", RepTy::Quat),
    ("date_time", RepTy::DateTime),
    ("unique_net_id", RepTy::UniqueNetId),
    ("rep_movement", RepTy::RepMovement),
    ("root_motion_source_group", RepTy::RootMotionSourceGroup),
    ("server_move_packed_bits", RepTy::ServerMovePackedBits),
    ("move_response_packed_bits", RepTy::MoveResponsePackedBits),
    (
        "level_visibility_transaction_id",
        RepTy::LevelVisibilityTransactionId,
    ),
    ("level_visibility_info", RepTy::LevelVisibilityInfo),
    ("ftext_empty", RepTy::FTextEmpty),
    ("ftext_source", RepTy::FTextSource),
    ("soft_object_path", RepTy::SoftObjectPath),
];

impl RepTy {
    /// The type itself, or the innermost element type of an array.
    pub fn element(&self) -> &Self {
        match self {
            Self::Array(inner) => inner.element(),
            other => other,
        }
    }
}

impl From<String> for RepTy {
    fn from(s: String) -> Self {
        if let Some(int) = IntTy::parse(&s) {
            return Self::Int(int);
        }
        if let Some((_, ty)) = PLAIN.iter().find(|(name, _)| *name == s) {
            return ty.clone();
        }
        match s.split_once(':') {
            Some(("enum", name)) if !name.is_empty() => Self::Enum(name.into()),
            Some(("struct", name)) if !name.is_empty() => Self::Struct(name.into()),
            Some(("unresolved", what)) if !what.is_empty() => Self::Unresolved(what.into()),
            // Unreal has no replicated array of arrays.
            Some(("array", element)) => match Self::from(element.to_owned()) {
                Self::Unknown(_) | Self::Array(_) => Self::Unknown(s),
                element => Self::Array(Box::new(element)),
            },
            _ => Self::Unknown(s),
        }
    }
}

impl fmt::Display for RepTy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(int) => f.write_str(int.as_str()),
            Self::Enum(name) => write!(f, "enum:{name}"),
            Self::Struct(name) => write!(f, "struct:{name}"),
            Self::Array(element) => write!(f, "array:{element}"),
            Self::Unresolved(what) => write!(f, "unresolved:{what}"),
            Self::Unknown(s) => f.write_str(s),
            plain => PLAIN
                .iter()
                .find(|(_, ty)| ty == plain)
                .map_or(Err(fmt::Error), |(name, _)| f.write_str(name)),
        }
    }
}

impl From<RepTy> for String {
    fn from(ty: RepTy) -> Self {
        ty.to_string()
    }
}

super::string_schema!(
    RepTy,
    "u8 i8 u16 i16 u32 i32 u64 i64 bool f32 f64 fstring fname object vector vector2d vector_q \
     vector_q10 vector_q100 vector_qnormal rotator quat date_time unique_net_id rep_movement \
     root_motion_source_group server_move_packed_bits move_response_packed_bits \
     level_visibility_transaction_id ftext_empty ftext_source soft_object_path, enum:<Name> (with `bits`), struct:<Name>, \
     array:<element type>, unresolved:<source type>."
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_string_round_trips() {
        let composed = [
            "i64",
            "enum:ENetRole",
            "struct:PazarPreview",
            "array:f32",
            "array:struct:PazarPreview",
            "array:unresolved:StructProperty",
            "unresolved:EnumProperty",
        ];
        for text in PLAIN.iter().map(|(name, _)| *name).chain(composed) {
            let ty = RepTy::from(text.to_owned());
            assert!(!matches!(ty, RepTy::Unknown(_)), "{text}");
            assert_eq!(ty.to_string(), text);
        }
    }

    #[test]
    fn malformed_type_strings_stay_unknown() {
        for text in [
            "",
            "Bool",
            "enum:",
            "struct:",
            "unresolved:",
            "unresolved",
            "array:",
            "array:nope",
            "array:array:u8",
            "IntProperty",
        ] {
            assert_eq!(RepTy::from(text.to_owned()), RepTy::Unknown(text.into()));
        }
    }
}
