//! Unreal types with their own net serializer, in their wire form. Each type keeps exactly what is
//! on the wire, so a value that decodes re-encodes to the same bits; conversions to game values
//! are separate methods. Sources are the UE 5.8.2 engine files named at each type.
#![deny(clippy::indexing_slicing)]

mod movement;
mod net_id;
mod object;
mod quantize;

use ro_bitstream::{BitReader, BitWriter};

pub use movement::{
    MovementQuantization, RepMovement, RootMotionSourceGroup, RotatorBytes, RotatorQuantization,
    VectorQuantization,
};
pub use net_id::{NetIdPayload, UniqueNetId};
pub use object::{Name, ObjectExport, ObjectPath, ObjectRef};
pub use quantize::{
    NetQuantize, PackedVector, VectorNetQuantize, VectorNetQuantize10, VectorNetQuantize100,
    VectorNetQuantizeNormal,
};

use crate::bits::{BitCodec, read_err};
use crate::{DecodeError, EncodeError};

/// Bytes of the shortest `SerializeIntPacked` form of `value`: seven bits per byte.
fn packed_len(value: u64) -> usize {
    let bits = usize::try_from(u64::BITS - value.leading_zeros()).unwrap_or(64);
    bits.div_ceil(7).max(1)
}

/// Reads a packed integer and rejects forms with superfluous bytes, which the engine never writes.
pub fn read_packed64(r: &mut BitReader<'_>, field: &'static str) -> Result<u64, DecodeError> {
    let start = r.position();
    let value = r.read_int_packed64().map_err(read_err(field))?;
    if r.position() - start != packed_len(value) * 8 {
        return Err(DecodeError::NonCanonical { field });
    }
    Ok(value)
}

/// As [`read_packed64`], for a value that must fit 32 bits.
pub fn read_packed32(r: &mut BitReader<'_>, field: &'static str) -> Result<u32, DecodeError> {
    let start = r.position();
    let value = r.read_int_packed().map_err(read_err(field))?;
    if r.position() - start != packed_len(u64::from(value)) * 8 {
        return Err(DecodeError::NonCanonical { field });
    }
    Ok(value)
}

/// Three doubles, read and written in order.
fn read_f64s<const N: usize>(
    r: &mut BitReader<'_>,
    field: &'static str,
) -> Result<[f64; N], DecodeError> {
    let mut out = [0.0; N];
    for value in &mut out {
        *value = r.read_f64_le().map_err(read_err(field))?;
    }
    Ok(out)
}

/// `FVector` with doubles (`Vector.h`, `NetSerialize` for the current net version).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vector {
    /// X.
    pub x: f64,
    /// Y.
    pub y: f64,
    /// Z.
    pub z: f64,
}

impl BitCodec for Vector {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let [x, y, z] = read_f64s(r, field)?;
        Ok(Self { x, y, z })
    }
    fn write(&self, w: &mut BitWriter, _field: &'static str) -> Result<(), EncodeError> {
        w.write_fvector_f64(self.x, self.y, self.z);
        Ok(())
    }
}

/// `FVector2D` with doubles (`Vector2D.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vector2d {
    /// X.
    pub x: f64,
    /// Y.
    pub y: f64,
}

impl BitCodec for Vector2d {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let [x, y] = read_f64s(r, field)?;
        Ok(Self { x, y })
    }
    fn write(&self, w: &mut BitWriter, _field: &'static str) -> Result<(), EncodeError> {
        w.write_f64_le(self.x);
        w.write_f64_le(self.y);
        Ok(())
    }
}

/// `FQuat` as `TQuat::NetSerialize` sends it (`UnrealMath.cpp`): X, Y and Z of the unit quaternion
/// with non-negative W; the receiver derives W.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    /// X.
    pub x: f64,
    /// Y.
    pub y: f64,
    /// Z.
    pub z: f64,
}

impl Quat {
    /// W as the engine derives it: `sqrt(1 - x² - y² - z²)`, or 0 when that is negative (the engine
    /// then also normalizes X, Y and Z).
    pub fn w(&self) -> f64 {
        let w_squared = 1.0 - (self.x * self.x + self.y * self.y + self.z * self.z);
        if w_squared >= 0.0 {
            w_squared.sqrt()
        } else {
            0.0
        }
    }
}

impl BitCodec for Quat {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let [x, y, z] = read_f64s(r, field)?;
        Ok(Self { x, y, z })
    }
    fn write(&self, w: &mut BitWriter, _field: &'static str) -> Result<(), EncodeError> {
        w.write_fvector_f64(self.x, self.y, self.z);
        Ok(())
    }
}

/// `FDateTime`: its 64-bit tick count (`DateTime.cpp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DateTime {
    /// Ticks of 100 ns since 0001-01-01.
    pub ticks: i64,
}

impl BitCodec for DateTime {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        Ok(Self {
            ticks: crate::bits::read_int(r, None, field)?,
        })
    }
    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        crate::bits::write_int(w, self.ticks, None, field)
    }
}

/// `FRotator` as `SerializeCompressedShort` writes it (`UnrealMath.cpp`): per axis one bit, and the
/// axis as a 16-bit short when the bit is set. `None` is the clear bit (angle 0). The engine never
/// sends a set bit with a zero short, but accepts it, so it is kept as `Some(0)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Rotator {
    /// Pitch.
    pub pitch: Option<u16>,
    /// Yaw.
    pub yaw: Option<u16>,
    /// Roll.
    pub roll: Option<u16>,
}

impl Rotator {
    /// `CompressAxisToShort` of each angle in degrees; a zero short is sent as a clear bit.
    pub fn from_degrees(pitch: f64, yaw: f64, roll: f64) -> Self {
        let axis = |angle: f64| {
            let short = round_to_i64(angle * 65536.0 / 360.0).rem_euclid(65536);
            u16::try_from(short).ok().filter(|s| *s != 0)
        };
        Self {
            pitch: axis(pitch),
            yaw: axis(yaw),
            roll: axis(roll),
        }
    }

    /// `DecompressAxisFromShort` of each axis: (pitch, yaw, roll) in degrees.
    pub fn to_degrees(&self) -> (f64, f64, f64) {
        let axis = |short: Option<u16>| f64::from(short.unwrap_or(0)) * 360.0 / 65536.0;
        (axis(self.pitch), axis(self.yaw), axis(self.roll))
    }
}

/// `FMath::RoundToInt`: `floor(x + 0.5)`; NaN gives 0 and values out of range saturate.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is floored first; `as` saturates out-of-range values and maps NaN to 0"
)]
pub fn round_to_i64(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

impl BitCodec for Rotator {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let mut axis = || -> Result<Option<u16>, DecodeError> {
            if r.read_bit().map_err(read_err(field))? {
                Ok(Some(r.read_u16_le().map_err(read_err(field))?))
            } else {
                Ok(None)
            }
        };
        Ok(Self {
            pitch: axis()?,
            yaw: axis()?,
            roll: axis()?,
        })
    }
    fn write(&self, w: &mut BitWriter, _field: &'static str) -> Result<(), EncodeError> {
        for axis in [self.pitch, self.yaw, self.roll] {
            w.write_bit(axis.is_some());
            if let Some(short) = axis {
                w.write_u16_le(short);
            }
        }
        Ok(())
    }
}

/// A soft object or class pointer sent by its path (catalog type `soft_object_path`;
/// `FNetBitWriter::operator<<(FSoftObjectPtr&)`, UE 5.8.2 `CoreNet.cpp:454-497`): one bit, 1 for "by
/// path", then the path. The form with a NetGUID is for objects without a stable name; it is refused.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SoftObjectPath(pub crate::FString);

impl BitCodec for SoftObjectPath {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        if !r.read_bit().map_err(read_err(field))? {
            return Err(DecodeError::Unsupported {
                field,
                what: "a soft pointer sent as a NetGUID",
            });
        }
        Ok(Self(crate::FString::read_bits(r, field)?))
    }
    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        let mut path = BitWriter::new();
        self.0.write_bits(&mut path, field)?;
        w.write_bit(true);
        w.append(&path);
        Ok(())
    }
}

/// An `FText` that is a source text (catalog type `ftext_source`): the flags, the history type
/// `Base` (0), then namespace, key and source. Read so in every town NPC the official server opened
/// for client build 2026-12-17 (docs/phase-4/build-17-report.md section 4). Another history type is
/// refused (G-X-01).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceText {
    /// `ETextFlag` bits; 0 in every recorded text.
    pub flags: u32,
    /// The localization namespace; empty in every recorded text.
    pub namespace: crate::FString,
    /// The localization key.
    pub key: crate::FString,
    /// The text in the source language.
    pub source: crate::FString,
}

impl SourceText {
    /// `ETextHistoryType::Base`.
    const HISTORY_BASE: u32 = 0;
    /// `ETextFlag::Immutable` (`Text.h:40`), which `FTextCache::FindOrCache` gives every literal: the flags of
    /// the four `AddInfoLogWindow` texts the official server sent (Phase 5, `docs/phase-5/re-turn-in-refusal.md`).
    pub const IMMUTABLE: u32 = 1 << 3;

    /// A text literal of a Blueprint, whose namespace is empty (`FText::AsLocalizable_Advanced`).
    pub fn literal(key: &str, source: &str) -> Self {
        Self {
            flags: Self::IMMUTABLE,
            namespace: Self::key_string(""),
            key: Self::key_string(key),
            source: crate::FString::new(source),
        }
    }

    /// A text of a C++ `NSLOCTEXT` (namespace, key, source) with the flags of every literal. The fish messages
    /// of client 17.0.1 come so: flags 8, history Base, namespace `MMOFishingArea` (official capture of
    /// 2026-12-25, RE f5df6da3c and e5461f251).
    pub fn localized(namespace: &str, key: &str, source: &str) -> Self {
        Self {
            flags: Self::IMMUTABLE,
            namespace: Self::key_string(namespace),
            key: Self::key_string(key),
            source: crate::FString::new(source),
        }
    }

    /// The source, as `Conv_TextToString` shows it.
    ///
    /// # Errors
    /// The UTF-16 units do not form a string.
    pub fn to_text(&self) -> Result<String, crate::FStringError> {
        self.source.to_text()
    }

    /// A key as `SaveKeyString` writes it: an `FString` that has its terminator also when it is empty
    /// (`TextKey.cpp:612`).
    fn key_string(text: &str) -> crate::FString {
        if text.is_empty() {
            crate::FString::from_ansi_units(vec![0])
        } else {
            crate::FString::new(text)
        }
    }

    /// Whether the text is empty: the zero value of an RPC parameter, which is not sent.
    pub fn is_empty(&self) -> bool {
        self.source.is_empty()
    }
}

impl BitCodec for SourceText {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let flags = crate::bits::read_int::<u32>(r, None, field)?;
        let history = crate::bits::read_int::<u32>(r, Some(8), field)?;
        if history != Self::HISTORY_BASE {
            return Err(DecodeError::Unsupported {
                field,
                what: "an FText that is no source text",
            });
        }
        Ok(Self {
            flags,
            namespace: crate::FString::read_bits(r, field)?,
            key: crate::FString::read_bits(r, field)?,
            source: crate::FString::read_bits(r, field)?,
        })
    }
    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        let mut out = BitWriter::new();
        crate::bits::write_int(&mut out, self.flags, None, field)?;
        crate::bits::write_int(&mut out, Self::HISTORY_BASE, Some(8), field)?;
        for text in [&self.namespace, &self.key, &self.source] {
            text.write_bits(&mut out, field)?;
        }
        w.append(&out);
        Ok(())
    }
}

/// A text that one build sends as an `FText` (a [`SourceText`]) and another as an `FString`: the same call
/// makes either (K248), so code that sends it compiles for every build.
pub trait LocalizedText: Sized {
    /// The text `NSLOCTEXT(namespace, key, source)` gives; as an `FString` only the source.
    fn localized(namespace: &str, key: &str, source: &str) -> Self;
}

impl LocalizedText for SourceText {
    fn localized(namespace: &str, key: &str, source: &str) -> Self {
        SourceText::localized(namespace, key, source)
    }
}

impl LocalizedText for crate::FString {
    fn localized(_namespace: &str, _key: &str, source: &str) -> Self {
        crate::FString::new(source)
    }
}

/// `FNetLevelVisibilityTransactionId` (`UpdateLevelVisibilityLevelInfo.cpp`): one bit, then the
/// packed index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LevelVisibilityTransactionId {
    /// Whether the client started the transaction.
    pub is_client_instigator: bool,
    /// The transaction index as on the wire.
    pub transaction_index: u32,
}

impl BitCodec for LevelVisibilityTransactionId {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let is_client_instigator = r.read_bit().map_err(read_err(field))?;
        let transaction_index = read_packed32(r, field)?;
        Ok(Self {
            is_client_instigator,
            transaction_index,
        })
    }
    fn write(&self, w: &mut BitWriter, _field: &'static str) -> Result<(), EncodeError> {
        w.write_bit(self.is_client_instigator);
        w.write_int_packed(self.transaction_index);
        Ok(())
    }
}

/// The cook package of a [`LevelVisibilityInfo`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CookPackageName {
    /// There is none: what a client outside the editor sends.
    None,
    /// The package itself.
    SameAsPackage,
    /// Another name.
    Named(Name),
}

/// `FUpdateLevelVisibilityLevelInfo` (`UpdateLevelVisibilityLevelInfo.cpp`): five flag bits, the
/// package name, the names the flags do not replace, and the transaction id.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LevelVisibilityInfo {
    /// The package of the level whose state changed.
    pub package_name: Name,
    /// The asset file of the level; absent when it is the package name.
    pub file_name: Option<Name>,
    /// The cook package.
    pub cook_package_name: CookPackageName,
    /// Whether the level is visible now.
    pub is_visible: bool,
    /// Whether the client waits for the server's word to make the level visible.
    pub try_make_visible: bool,
    /// The request, which the answer repeats.
    pub visibility_request_id: LevelVisibilityTransactionId,
}

impl BitCodec for LevelVisibilityInfo {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let file_is_package = r.read_bit().map_err(read_err(field))?;
        let is_visible = r.read_bit().map_err(read_err(field))?;
        let try_make_visible = r.read_bit().map_err(read_err(field))?;
        let cook_is_package = r.read_bit().map_err(read_err(field))?;
        let no_cook_package = r.read_bit().map_err(read_err(field))?;
        let package_name = Name::read(r, field)?;
        let file_name = if file_is_package {
            None
        } else {
            Some(Name::read(r, field)?)
        };
        let cook_package_name = match (no_cook_package, cook_is_package) {
            (true, false) => CookPackageName::None,
            (false, true) => CookPackageName::SameAsPackage,
            (false, false) => CookPackageName::Named(Name::read(r, field)?),
            // Both only for a level without a package, which does not exist.
            (true, true) => return Err(DecodeError::NonCanonical { field }),
        };
        Ok(Self {
            package_name,
            file_name,
            cook_package_name,
            is_visible,
            try_make_visible,
            visibility_request_id: LevelVisibilityTransactionId::read(r, field)?,
        })
    }

    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        w.write_bit(self.file_name.is_none());
        w.write_bit(self.is_visible);
        w.write_bit(self.try_make_visible);
        w.write_bit(self.cook_package_name == CookPackageName::SameAsPackage);
        w.write_bit(self.cook_package_name == CookPackageName::None);
        self.package_name.write(w, field)?;
        if let Some(file_name) = &self.file_name {
            file_name.write(w, field)?;
        }
        if let CookPackageName::Named(name) = &self.cook_package_name {
            name.write(w, field)?;
        }
        self.visibility_request_id.write(w, field)
    }
}

/// The bits of `FCharacterServerMovePackedBits` and `FCharacterMoveResponsePackedBits`
/// (`CharacterMovementComponent.cpp`): a packed bit count, then the bits. Their content is a
/// movement stream of its own, decoded elsewhere.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct PackedBits {
    num_bits: u32,
    data: Vec<u8>,
}

impl PackedBits {
    /// The engine default of `net.PackedMovementMaxBits`; larger counts are dropped by the engine.
    /// Whether the client changes the console variable is not established (guessed).
    pub const MAX_BITS: u32 = 4096;

    /// The first `num_bits` bits of `data` (bit `i` is bit `i & 7` of byte `i >> 3`); `None` when
    /// `data` is too short or the count is above [`MAX_BITS`](Self::MAX_BITS).
    pub fn new(data: &[u8], num_bits: u32) -> Option<Self> {
        let bytes = usize::try_from(num_bits.div_ceil(8)).ok()?;
        if num_bits > Self::MAX_BITS || data.len() < bytes {
            return None;
        }
        let mut w = BitWriter::new();
        w.write_raw_bits(data, usize::try_from(num_bits).ok()?)
            .ok()?;
        Some(Self {
            num_bits,
            data: w.finish(false),
        })
    }

    /// Number of bits.
    pub fn num_bits(&self) -> u32 {
        self.num_bits
    }

    /// The bits, padded with zero bits to whole bytes.
    pub fn data(&self) -> &[u8] {
        &self.data
    }
}

impl BitCodec for PackedBits {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let num_bits = read_packed32(r, field)?;
        if num_bits > Self::MAX_BITS {
            return Err(DecodeError::TooLong {
                field,
                count: u64::from(num_bits),
            });
        }
        let count = usize::try_from(num_bits).map_err(|_| DecodeError::InvalidLength { field })?;
        if count > r.remaining() {
            return Err(DecodeError::Truncated {
                field,
                needed: count,
                remaining: r.remaining(),
            });
        }
        let mut w = BitWriter::new();
        let mut left = count;
        while left > 0 {
            let take = left.min(64);
            let chunk = r
                .read_bits(u32::try_from(take).unwrap_or(64))
                .map_err(read_err(field))?;
            w.write_bits(chunk, u32::try_from(take).unwrap_or(64));
            left -= take;
        }
        Ok(Self {
            num_bits,
            data: w.finish(false),
        })
    }

    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        let count =
            usize::try_from(self.num_bits).map_err(|_| EncodeError::OutOfRange { field })?;
        w.write_int_packed(self.num_bits);
        w.write_raw_bits(&self.data, count)
            .map_err(crate::bits::write_err(field))
    }
}

/// `FGuid`: four 32-bit integers in field order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Guid(pub [u32; 4]);

impl BitCodec for Guid {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let mut out = [0; 4];
        for part in &mut out {
            *part = r.read_u32_le().map_err(read_err(field))?;
        }
        Ok(Self(out))
    }
    fn write(&self, w: &mut BitWriter, _field: &'static str) -> Result<(), EncodeError> {
        self.0.iter().for_each(|part| w.write_u32_le(*part));
        Ok(())
    }
}

/// `FNetworkGUID` on its own, as in control channel messages: the packed 64-bit id.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct NetGuid(pub u64);

impl NetGuid {
    /// No object (`FNetworkGUID` 0, `IsValid` is false).
    pub const NULL: Self = Self(0);
    /// `FNetworkGUID::GetDefault()`: index 0, static; only a client writes it (the object follows
    /// by path).
    pub const DEFAULT: Self = Self(ObjectRef::DEFAULT_GUID);

    /// `FNetworkGUID::CreateFromIndex` (UE 5.8.2 `Core/Public/Misc/NetworkGuid.h:86-92`):
    /// `index << 1`, low bit set for a static object. `None` when the index does not fit.
    pub fn from_index(index: u64, is_static: bool) -> Option<Self> {
        if index > (u64::MAX >> 1) {
            return None;
        }
        Some(Self((index << 1) | u64::from(is_static)))
    }

    /// `IsValid`: not the null GUID.
    pub fn is_valid(self) -> bool {
        self.0 > 0
    }

    /// `IsStatic`: the low bit; a static object is resolved by its path name.
    pub fn is_static(self) -> bool {
        self.0 & 1 == 1
    }

    /// `IsDynamic`: valid and not static; a dynamic object is spawned by the server.
    pub fn is_dynamic(self) -> bool {
        self.is_valid() && !self.is_static()
    }

    /// `IsDefault`: the default GUID 1.
    pub fn is_default(self) -> bool {
        self == Self::DEFAULT
    }
}

impl BitCodec for NetGuid {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        Ok(Self(read_packed64(r, field)?))
    }
    fn write(&self, w: &mut BitWriter, _field: &'static str) -> Result<(), EncodeError> {
        w.write_int_packed64(self.0);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
