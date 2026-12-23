//! Quantized vectors: `FVector_NetQuantize`, `...10`, `...100` (`SerializePackedVector`, which for
//! the current net version is `WriteQuantizedVector`/`ReadQuantizedVector` in
//! `QuantizedVectorSerialization.cpp`) and `FVector_NetQuantizeNormal` (`SerializeFixedVector<1,
//! 16>`, `NetSerialization.h`).

use ro_bitstream::{BitReader, BitWriter};

use super::round_to_i64;
use crate::bits::{BitCodec, read_err};
use crate::{DecodeError, EncodeError};

/// The wire form of a quantized vector: a 7-bit header (component bit count in bits 0..6, one extra
/// bit) and the components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PackedVector {
    /// `component_bits` (1 to 63) bits per component, two's complement; `scaled` is the extra bit
    /// and says whether the components were multiplied by the scale.
    Quantized {
        /// Whether the components carry the scale factor.
        scaled: bool,
        /// Bits per component, 1 to 63.
        component_bits: u8,
        /// Raw bits of X.
        x: u64,
        /// Raw bits of Y.
        y: u64,
        /// Raw bits of Z.
        z: u64,
    },
    /// Bit count 0, extra bit clear: three `f32`, given as their bits.
    Full32([u32; 3]),
    /// Bit count 0, extra bit set: three `f64`, given as their bits.
    Full64([u64; 3]),
}

/// Largest component bit count in the header.
const COMPONENT_BITS_MASK: u64 = 63;
/// The extra bit of the header.
const EXTRA_BIT: u64 = 1 << 6;
/// Width of the header (`SerializeInt(.., 1 << 7)`).
const HEADER_BITS: u32 = 7;

impl BitCodec for PackedVector {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let header = r.read_bits(HEADER_BITS).map_err(read_err(field))?;
        let count = header & COMPONENT_BITS_MASK;
        let extra = header & EXTRA_BIT != 0;
        let bits = u32::try_from(count).unwrap_or(0);
        if bits > 0 {
            let mut read = || r.read_bits(bits).map_err(read_err(field));
            return Ok(Self::Quantized {
                scaled: extra,
                component_bits: u8::try_from(count).unwrap_or(0),
                x: read()?,
                y: read()?,
                z: read()?,
            });
        }
        if extra {
            let mut read = || r.read_bits(64).map_err(read_err(field));
            Ok(Self::Full64([read()?, read()?, read()?]))
        } else {
            let mut read = || r.read_u32_le().map_err(read_err(field));
            Ok(Self::Full32([read()?, read()?, read()?]))
        }
    }

    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        match *self {
            Self::Quantized {
                scaled,
                component_bits,
                x,
                y,
                z,
            } => {
                let bits = u32::from(component_bits);
                let fits = |v: u64| v >> bits == 0;
                if !(1..=63).contains(&bits) || ![x, y, z].into_iter().all(fits) {
                    return Err(EncodeError::Inconsistent { field });
                }
                let extra = if scaled { EXTRA_BIT } else { 0 };
                w.write_bits(extra | u64::from(component_bits), HEADER_BITS);
                [x, y, z].into_iter().for_each(|v| w.write_bits(v, bits));
            }
            Self::Full32(parts) => {
                w.write_bits(0, HEADER_BITS);
                parts.into_iter().for_each(|v| w.write_u32_le(v));
            }
            Self::Full64(parts) => {
                w.write_bits(EXTRA_BIT, HEADER_BITS);
                parts.into_iter().for_each(|v| w.write_bits(v, 64));
            }
        }
        Ok(())
    }
}

/// `GetBitsNeeded` for `int64`: bits for the value including the sign bit.
fn bits_needed(value: i64) -> u32 {
    65 - (value ^ (value >> 63)).leading_zeros()
}

/// `RoundFloatToInt` for doubles: add half away from zero, then truncate.
#[expect(
    clippy::cast_possible_truncation,
    reason = "callers pass values below 2^62 in magnitude, which i64 holds after truncation"
)]
fn round_away(value: f64) -> i64 {
    let sign = if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        0.0
    };
    (value + sign * 0.5) as i64
}

impl PackedVector {
    /// The value as `WriteQuantizedVector` writes it with this scale. A NaN component makes the
    /// engine write the zero vector, and so does this.
    pub fn from_vector(value: [f64; 3], scale: i32) -> Self {
        // Beyond these exponents of a double, scaling or quantizing gains nothing.
        let max_value_to_scale = 2f64.powi(52);
        let max_scaled_value = 2f64.powi(62);
        if value.iter().any(|v| v.is_nan()) {
            return Self::from_vector([0.0; 3], scale);
        }
        let factor = f64::from(scale);
        let scaled = value.map(|v| v * factor);
        if scaled.iter().all(|v| v.abs() < max_scaled_value) {
            let use_scaled =
                value.iter().map(|v| v.abs()).fold(f64::INFINITY, f64::min) < max_value_to_scale;
            let source = if use_scaled { scaled } else { value };
            let ints = source.map(round_away);
            let bits = ints.iter().map(|v| bits_needed(*v)).max().unwrap_or(1);
            let mask = if bits >= 64 {
                u64::MAX
            } else {
                (1u64 << bits) - 1
            };
            let raw = ints.map(|v| u64::from_ne_bytes(v.to_ne_bytes()) & mask);
            return Self::Quantized {
                scaled: use_scaled,
                component_bits: u8::try_from(bits).unwrap_or(63),
                x: raw[0],
                y: raw[1],
                z: raw[2],
            };
        }
        Self::Full64(value.map(f64::to_bits))
    }

    /// The value as `ReadQuantizedVector` reads it with this scale.
    pub fn to_vector(&self, scale: i32) -> [f64; 3] {
        match *self {
            Self::Quantized {
                scaled,
                component_bits,
                x,
                y,
                z,
            } => {
                let sign = 1u64 << (u32::from(component_bits).clamp(1, 63) - 1);
                let component = |raw: u64| {
                    let extended =
                        i64::from_ne_bytes((raw ^ sign).wrapping_sub(sign).to_ne_bytes());
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "the engine converts the integer to a double the same way"
                    )]
                    let value = extended as f64;
                    if scaled {
                        value / f64::from(scale)
                    } else {
                        value
                    }
                };
                [component(x), component(y), component(z)]
            }
            Self::Full32(parts) => parts.map(|v| f64::from(f32::from_bits(v))),
            Self::Full64(parts) => parts.map(f64::from_bits),
        }
    }
}

/// A quantized vector with the scale of its type in the parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NetQuantize<const SCALE: i32>(pub PackedVector);

/// `FVector_NetQuantize`: scale 1.
pub type VectorNetQuantize = NetQuantize<1>;
/// `FVector_NetQuantize10`: scale 10.
pub type VectorNetQuantize10 = NetQuantize<10>;
/// `FVector_NetQuantize100`: scale 100.
pub type VectorNetQuantize100 = NetQuantize<100>;

impl<const SCALE: i32> NetQuantize<SCALE> {
    /// The value as the engine writes it.
    pub fn from_vector(value: [f64; 3]) -> Self {
        Self(PackedVector::from_vector(value, SCALE))
    }

    /// The value as the engine reads it.
    pub fn to_vector(&self) -> [f64; 3] {
        self.0.to_vector(SCALE)
    }
}

impl<const SCALE: i32> BitCodec for NetQuantize<SCALE> {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        Ok(Self(PackedVector::read(r, field)?))
    }
    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        self.0.write(w, field)
    }
}

/// `FVector_NetQuantizeNormal`: each component as a 16-bit delta, `value * 32767` rounded plus
/// 32768, clamped to 0..=65535.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct VectorNetQuantizeNormal(pub [u16; 3]);

/// `TFixedCompressedFloatDetails<1, 16>`.
const NORMAL_SCALE: i64 = 32767;
const NORMAL_BIAS: i64 = 32768;

impl VectorNetQuantizeNormal {
    /// The value as `WriteFixedCompressedFloat<1, 16>` writes it.
    pub fn from_vector(value: [f64; 3]) -> Self {
        Self(value.map(|v| {
            #[expect(clippy::cast_precision_loss, reason = "32767 is exact in a double")]
            let scaled = round_to_i64(NORMAL_SCALE as f64 * v);
            let delta = scaled.saturating_add(NORMAL_BIAS);
            // The engine clamps through a u32 that it reads back as i32.
            match u16::try_from(delta) {
                Ok(d) => d,
                Err(_) => {
                    let wrapped = u32::try_from(delta.rem_euclid(1 << 32)).unwrap_or(0);
                    if i32::from_ne_bytes(wrapped.to_ne_bytes()) > 0 {
                        u16::MAX
                    } else {
                        0
                    }
                }
            }
        }))
    }

    /// The value as `ReadFixedCompressedFloat<1, 16>` reads it.
    pub fn to_vector(&self) -> [f64; 3] {
        #[expect(
            clippy::cast_precision_loss,
            reason = "both values are exact in a double"
        )]
        self.0
            .map(|d| (i64::from(d) - NORMAL_BIAS) as f64 * (1.0 / NORMAL_SCALE as f64))
    }
}

impl BitCodec for VectorNetQuantizeNormal {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let mut read = || r.read_u16_le().map_err(read_err(field));
        Ok(Self([read()?, read()?, read()?]))
    }
    fn write(&self, w: &mut BitWriter, _field: &'static str) -> Result<(), EncodeError> {
        self.0.iter().for_each(|d| w.write_u16_le(*d));
        Ok(())
    }
}
