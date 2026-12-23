//! Movement structs with their own net serializer: `FRepMovement` (`ReplicatedState.cpp`) and
//! `FRootMotionSourceGroup` (`RootMotionSource.cpp`), for the current engine network version
//! (`FEngineNetworkCustomVersion::LatestVersion` 44, which includes `RepMoveServerFrameAndHandle`
//! 25 and `RepMoveOptionalAcceleration` 35; UE 5.8.2 `Core/Public/Misc/EngineNetworkCustomVersion.h:40-63`).

use ro_bitstream::{BitReader, BitWriter};

use super::{PackedVector, VectorNetQuantize10, read_packed32, round_to_i64};
use crate::bits::{BitCodec, read_err};
use crate::{DecodeError, EncodeError};

/// `EVectorQuantization` (`ReplicatedState.h:11-19`): how `FRepMovement` scales its location and
/// velocity. The level is a setting of the actor's `ReplicatedMovement`, not on the wire: the packed
/// vector header carries its own bit count, so the level only decides the scale of the values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VectorQuantization {
    /// `RoundWholeNumber`: scale 1 (the `FRepMovement` default, `ReplicatedState.cpp:34-35`).
    RoundWholeNumber,
    /// `RoundOneDecimal`: scale 10.
    RoundOneDecimal,
    /// `RoundTwoDecimals`: scale 100 (the location level of every pawn, `Pawn.cpp:104`).
    RoundTwoDecimals,
}

impl VectorQuantization {
    /// The scale `FRepMovement::SerializeQuantizedVector` passes to `SerializePackedVector`
    /// (`ReplicatedState.cpp:40-63`).
    pub fn scale(self) -> i32 {
        match self {
            Self::RoundWholeNumber => 1,
            Self::RoundOneDecimal => 10,
            Self::RoundTwoDecimals => 100,
        }
    }
}

/// `ERotatorQuantization` (`ReplicatedState.h:23-29`): how `FRepMovement` writes its rotation. The
/// level is an actor setting, not on the wire, and changes the wire form; [`RepMovement`] is the
/// `ByteComponents` form, the generator gives a codec only to fields with that level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RotatorQuantization {
    /// 8 bits per axis ([`RotatorBytes`]).
    ByteComponents,
    /// 16 bits per axis ([`Rotator`](super::Rotator)).
    ShortComponents,
}

/// The quantization levels of an actor's `ReplicatedMovement`, from the catalog (`quantization` of
/// the field); the generated `<FIELD>_QUANTIZATION` constant of a class holds them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MovementQuantization {
    /// `LocationQuantizationLevel`: the scale of [`RepMovement::location`].
    pub location: VectorQuantization,
    /// `VelocityQuantizationLevel`: the scale of the velocities and the acceleration.
    pub velocity: VectorQuantization,
    /// `RotationQuantizationLevel`.
    pub rotation: RotatorQuantization,
}

/// `FRotator::SerializeCompressed` (`UnrealMath.cpp:84-130`): per axis one bit, and the axis as a
/// byte when the bit is set. `None` is the clear bit (angle 0); a set bit with a zero byte is kept as
/// `Some(0)`, as for [`Rotator`](super::Rotator).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct RotatorBytes {
    /// Pitch.
    pub pitch: Option<u8>,
    /// Yaw.
    pub yaw: Option<u8>,
    /// Roll.
    pub roll: Option<u8>,
}

impl RotatorBytes {
    /// `CompressAxisToByte` of each angle in degrees (`RoundToInt(angle * 256 / 360) & 0xFF`); a zero
    /// byte is sent as a clear bit.
    pub fn from_degrees(pitch: f64, yaw: f64, roll: f64) -> Self {
        let axis = |angle: f64| {
            let byte = round_to_i64(angle * 256.0 / 360.0).rem_euclid(256);
            u8::try_from(byte).ok().filter(|b| *b != 0)
        };
        Self {
            pitch: axis(pitch),
            yaw: axis(yaw),
            roll: axis(roll),
        }
    }

    /// `DecompressAxisFromByte` of each axis: (pitch, yaw, roll) in degrees.
    pub fn to_degrees(&self) -> (f64, f64, f64) {
        let axis = |byte: Option<u8>| f64::from(byte.unwrap_or(0)) * 360.0 / 256.0;
        (axis(self.pitch), axis(self.yaw), axis(self.roll))
    }
}

impl BitCodec for RotatorBytes {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let mut axis = || -> Result<Option<u8>, DecodeError> {
            if r.read_bit().map_err(read_err(field))? {
                let byte = r.read_bits(8).map_err(read_err(field))?;
                Ok(Some(u8::try_from(byte).unwrap_or(u8::MAX)))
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
            if let Some(byte) = axis {
                w.write_bits(u64::from(byte), 8);
            }
        }
        Ok(())
    }
}

/// `FRepMovement` as `FRepMovement::NetSerialize` writes it (`ReplicatedState.cpp:67-160`): four
/// flag bits (bit 0 `bSimulatedPhysicSleep`, bit 1 `bRepPhysics`, bit 2 server frame, bit 3 server
/// physics handle), the location, the rotation, the linear velocity, the angular velocity when
/// `bRepPhysics`, the packed server frame and physics handle when flagged, one
/// `bRepAcceleration` bit and the acceleration when it is set.
///
/// The rotation is in the `ByteComponents` form, the engine default (`ReplicatedState.cpp:36`); the
/// catalog gives every class its levels ([`MovementQuantization`]), and only `ByteComponents` fields
/// get this codec. The vectors are packed vectors; the levels give their scale
/// ([`VectorQuantization::scale`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RepMovement {
    /// `bSimulatedPhysicSleep`.
    pub simulated_physic_sleep: bool,
    /// `Location`, with the location quantization level of the actor.
    pub location: PackedVector,
    /// `Rotation`.
    pub rotation: RotatorBytes,
    /// `LinearVelocity`, with the velocity quantization level.
    pub linear_velocity: PackedVector,
    /// `AngularVelocity`; present exactly when `bRepPhysics` is set.
    pub angular_velocity: Option<PackedVector>,
    /// `ServerFrame`; present when its flag bit is set (the engine sets it for a frame above 0).
    pub server_frame: Option<u32>,
    /// `ServerPhysicsHandle`; present when its flag bit is set (the engine sets it for a handle
    /// other than `INDEX_NONE`).
    pub server_physics_handle: Option<u32>,
    /// `Acceleration`, with the velocity quantization level; present exactly when
    /// `bRepAcceleration` is set.
    pub acceleration: Option<PackedVector>,
}

/// Width of the flags of `FRepMovement` for the current net version.
const MOVEMENT_FLAG_BITS: u32 = 4;
const SLEEP: u64 = 1 << 0;
const REP_PHYSICS: u64 = 1 << 1;
const SERVER_FRAME: u64 = 1 << 2;
const SERVER_HANDLE: u64 = 1 << 3;

impl BitCodec for RepMovement {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let flags = r.read_bits(MOVEMENT_FLAG_BITS).map_err(read_err(field))?;
        let location = PackedVector::read(r, field)?;
        let rotation = RotatorBytes::read(r, field)?;
        let linear_velocity = PackedVector::read(r, field)?;
        let angular_velocity = if flags & REP_PHYSICS != 0 {
            Some(PackedVector::read(r, field)?)
        } else {
            None
        };
        let server_frame = if flags & SERVER_FRAME != 0 {
            Some(read_packed32(r, field)?)
        } else {
            None
        };
        let server_physics_handle = if flags & SERVER_HANDLE != 0 {
            Some(read_packed32(r, field)?)
        } else {
            None
        };
        let acceleration = if r.read_bit().map_err(read_err(field))? {
            Some(PackedVector::read(r, field)?)
        } else {
            None
        };
        Ok(Self {
            simulated_physic_sleep: flags & SLEEP != 0,
            location,
            rotation,
            linear_velocity,
            angular_velocity,
            server_frame,
            server_physics_handle,
            acceleration,
        })
    }

    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        let mut flags = 0;
        for (set, bit) in [
            (self.simulated_physic_sleep, SLEEP),
            (self.angular_velocity.is_some(), REP_PHYSICS),
            (self.server_frame.is_some(), SERVER_FRAME),
            (self.server_physics_handle.is_some(), SERVER_HANDLE),
        ] {
            if set {
                flags |= bit;
            }
        }
        // Encode into a scratch writer so that an error leaves `w` untouched.
        let mut out = BitWriter::new();
        out.write_bits(flags, MOVEMENT_FLAG_BITS);
        self.location.write(&mut out, field)?;
        self.rotation.write(&mut out, field)?;
        self.linear_velocity.write(&mut out, field)?;
        if let Some(angular) = &self.angular_velocity {
            angular.write(&mut out, field)?;
        }
        for value in [self.server_frame, self.server_physics_handle]
            .into_iter()
            .flatten()
        {
            out.write_int_packed(value);
        }
        out.write_bit(self.acceleration.is_some());
        if let Some(acceleration) = &self.acceleration {
            acceleration.write(&mut out, field)?;
        }
        w.append(&out);
        Ok(())
    }
}

/// `FRootMotionSourceGroup` as `FRootMotionSourceGroup::NetSerialize` writes it
/// (`RootMotionSource.cpp:2115-2152`) without root motion sources: the bit-field bools are written
/// with `Ar << bool`, which a bit archive serializes as a 32-bit 0 or 1 (`Archive.h:1543-1580`), then
/// `LastPreAdditiveVelocity` (`FVector_NetQuantize10`), `LastAccumulatedSettings.Flags` (a byte),
/// and the counts of `RootMotionSources` and `PendingAddRootMotionSources` as bytes
/// (`NetSerializeRMSArray`, `RootMotionSource.cpp:2026-2040`).
///
/// A source is a script struct reference followed by that struct's own net serializer
/// (`RootMotionSource.cpp:2041-2104`); the sources are not modelled. The writer always writes both
/// counts as 0 (the group a character without root motion has); a nonzero count is read as
/// [`DecodeError::Unsupported`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RootMotionSourceGroup {
    /// `bHasAdditiveSources`.
    pub has_additive_sources: bool,
    /// `bHasOverrideSources`.
    pub has_override_sources: bool,
    /// `bHasOverrideSourcesWithIgnoreZAccumulate`.
    pub has_override_sources_with_ignore_z_accumulate: bool,
    /// `LastPreAdditiveVelocity`.
    pub last_pre_additive_velocity: VectorNetQuantize10,
    /// `bIsAdditiveVelocityApplied`.
    pub is_additive_velocity_applied: bool,
    /// `LastAccumulatedSettings.Flags` (`ERootMotionSourceSettingsFlags` bits).
    pub last_accumulated_settings_flags: u8,
}

/// `Ar << bool` on a bit archive: a 32-bit 0 or 1; anything above 1 is an archive error.
fn read_archive_bool(r: &mut BitReader<'_>, field: &'static str) -> Result<bool, DecodeError> {
    match r.read_u32_le().map_err(read_err(field))? {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(DecodeError::InvalidBool {
            field,
            value: u8::try_from(other).unwrap_or(u8::MAX),
        }),
    }
}

fn read_byte(r: &mut BitReader<'_>, field: &'static str) -> Result<u8, DecodeError> {
    let byte = r.read_bits(8).map_err(read_err(field))?;
    Ok(u8::try_from(byte).unwrap_or(u8::MAX))
}

impl BitCodec for RootMotionSourceGroup {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let has_additive_sources = read_archive_bool(r, field)?;
        let has_override_sources = read_archive_bool(r, field)?;
        let has_override_sources_with_ignore_z_accumulate = read_archive_bool(r, field)?;
        let last_pre_additive_velocity = VectorNetQuantize10::read(r, field)?;
        let is_additive_velocity_applied = read_archive_bool(r, field)?;
        let last_accumulated_settings_flags = read_byte(r, field)?;
        for _ in 0..2 {
            if read_byte(r, field)? != 0 {
                return Err(DecodeError::Unsupported {
                    field,
                    what: "a root motion source",
                });
            }
        }
        Ok(Self {
            has_additive_sources,
            has_override_sources,
            has_override_sources_with_ignore_z_accumulate,
            last_pre_additive_velocity,
            is_additive_velocity_applied,
            last_accumulated_settings_flags,
        })
    }

    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        let mut out = BitWriter::new();
        for flag in [
            self.has_additive_sources,
            self.has_override_sources,
            self.has_override_sources_with_ignore_z_accumulate,
        ] {
            out.write_u32_le(u32::from(flag));
        }
        self.last_pre_additive_velocity.write(&mut out, field)?;
        out.write_u32_le(u32::from(self.is_additive_velocity_applied));
        out.write_bits(u64::from(self.last_accumulated_settings_flags), 8);
        // No root motion sources and no pending ones.
        out.write_bits(0, 8);
        out.write_bits(0, 8);
        w.append(&out);
        Ok(())
    }
}
