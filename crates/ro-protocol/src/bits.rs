//! Bit-level helpers for the UDP codecs: every replicated type implements [`BitCodec`], and
//! integers are read and written with an optional bit width.
#![deny(clippy::indexing_slicing)]

use ro_bitstream::{BitError, BitReader, BitWriter};

use crate::{DecodeError, EncodeError};

/// Engine limit of a replicated array: `ValidateArraySize` (`RepLayout.cpp`, UE 5.8) rejects
/// `uint16::MAX` elements or more, when sending and when receiving.
pub const MAX_REP_ARRAY_LEN: usize = 0xfffe;

/// A value with a fixed bit-level wire form.
pub trait BitCodec: Sized {
    /// Reads the value. After an error the position of the reader is unspecified.
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError>;
    /// Writes the value. On error the writer may hold a partial value; callers that promise to
    /// write nothing on error write into a scratch writer first.
    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError>;
}

/// The value whose every field is zero, its texts and arrays empty: what a struct parameter of a call
/// carries when the server has nothing to put there. A call writes every struct parameter it has, so
/// none can be left out. `None` for a struct one of whose enums has no zero.
pub fn zeroed<T: BitCodec>() -> Option<T> {
    /// More than any struct of the catalog takes when all of it is zero.
    const BYTES: usize = 8 * 1024;
    let zeros = [0_u8; BYTES];
    T::read(&mut BitReader::new(&zeros, BYTES * 8), "zeroed").ok()
}

/// Maps a reader error to the field.
pub fn read_err(field: &'static str) -> impl Fn(BitError) -> DecodeError {
    move |source| DecodeError::Bits { field, source }
}

/// Maps a writer error to the field.
pub fn write_err(field: &'static str) -> impl Fn(BitError) -> EncodeError {
    move |source| EncodeError::Bits { field, source }
}

/// An integer type of the catalog on the bit-level wire: its natural width little-endian, or the
/// low `bits` bits when the catalog gives a width. A value read with fewer bits than the natural
/// width is never negative.
pub trait RepInt: Sized + Copy {
    /// The natural width in bits.
    const WIDTH: u32;
    /// The value of the raw bits read with `bits` bits.
    fn from_raw(raw: u64, bits: u32) -> Option<Self>;
    /// The raw bits to write with `bits` bits, if the value fits.
    fn to_raw(self, bits: u32) -> Option<u64>;
}

macro_rules! rep_int {
    ($($ty:ty => $unsigned:ty),*) => {$(
        impl RepInt for $ty {
            const WIDTH: u32 = <$ty>::BITS;
            fn from_raw(raw: u64, bits: u32) -> Option<Self> {
                if bits == Self::WIDTH {
                    let unsigned = <$unsigned>::try_from(raw).ok()?;
                    Some(<$ty>::from_le_bytes(unsigned.to_le_bytes()))
                } else {
                    <$ty>::try_from(raw).ok()
                }
            }
            fn to_raw(self, bits: u32) -> Option<u64> {
                if bits == Self::WIDTH {
                    let unsigned = <$unsigned>::from_le_bytes(self.to_le_bytes());
                    return Some(u64::from(unsigned));
                }
                let raw = u64::try_from(self).ok()?;
                (bits < 64 && raw >> bits == 0).then_some(raw)
            }
        }
    )*};
}
rep_int!(u8 => u8, i8 => u8, u16 => u16, i16 => u16, u32 => u32, i32 => u32, u64 => u64, i64 => u64);

/// Reads an integer with `bits` bits (its natural width when `None`).
pub fn read_int<T: RepInt>(
    r: &mut BitReader<'_>,
    bits: Option<u32>,
    field: &'static str,
) -> Result<T, DecodeError> {
    let bits = bits.unwrap_or(T::WIDTH);
    let raw = r.read_bits(bits).map_err(read_err(field))?;
    T::from_raw(raw, bits).ok_or(DecodeError::Bits {
        field,
        source: BitError::ValueTooLarge,
    })
}

/// Writes an integer with `bits` bits (its natural width when `None`).
pub fn write_int<T: RepInt>(
    w: &mut BitWriter,
    value: T,
    bits: Option<u32>,
    field: &'static str,
) -> Result<(), EncodeError> {
    let bits = bits.unwrap_or(T::WIDTH);
    let raw = value
        .to_raw(bits)
        .ok_or(EncodeError::OutOfRange { field })?;
    w.write_bits(raw, bits);
    Ok(())
}

/// Reads the element count of a replicated array and checks it against the engine limit and the
/// remaining bits before anything is allocated.
pub fn read_array_len(
    r: &mut BitReader<'_>,
    min_element_bits: usize,
    field: &'static str,
) -> Result<usize, DecodeError> {
    let count = usize::from(r.read_u16_le().map_err(read_err(field))?);
    if count > MAX_REP_ARRAY_LEN {
        return Err(DecodeError::TooLong {
            field,
            count: u64::from(u16::try_from(count).unwrap_or(u16::MAX)),
        });
    }
    let needed = count.saturating_mul(min_element_bits);
    if needed > r.remaining() {
        return Err(DecodeError::Truncated {
            field,
            needed,
            remaining: r.remaining(),
        });
    }
    Ok(count)
}

/// Reads the bit in front of an RPC parameter that says whether the parameter was sent.
pub fn read_present(r: &mut BitReader<'_>, field: &'static str) -> Result<bool, DecodeError> {
    r.read_bit().map_err(read_err(field))
}

/// Writes the element count of a replicated array.
pub fn write_array_len(
    w: &mut BitWriter,
    len: usize,
    field: &'static str,
) -> Result<(), EncodeError> {
    if len > MAX_REP_ARRAY_LEN {
        return Err(EncodeError::TooLong { field, len });
    }
    let len = u16::try_from(len).map_err(|_| EncodeError::TooLong { field, len })?;
    w.write_u16_le(len);
    Ok(())
}

impl BitCodec for bool {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        r.read_bit().map_err(read_err(field))
    }
    fn write(&self, w: &mut BitWriter, _field: &'static str) -> Result<(), EncodeError> {
        w.write_bit(*self);
        Ok(())
    }
}

impl BitCodec for f32 {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        Ok(f32::from_bits(r.read_u32_le().map_err(read_err(field))?))
    }
    fn write(&self, w: &mut BitWriter, _field: &'static str) -> Result<(), EncodeError> {
        w.write_u32_le(self.to_bits());
        Ok(())
    }
}

impl BitCodec for f64 {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        r.read_f64_le().map_err(read_err(field))
    }
    fn write(&self, w: &mut BitWriter, _field: &'static str) -> Result<(), EncodeError> {
        w.write_f64_le(*self);
        Ok(())
    }
}

impl BitCodec for crate::FString {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        Self::read_bits(r, field)
    }
    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        self.write_bits(w, field)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip<T: RepInt + PartialEq + std::fmt::Debug>(value: T, bits: Option<u32>) -> Vec<u8> {
        let mut w = BitWriter::new();
        write_int(&mut w, value, bits, "x").unwrap();
        let bytes = w.finish(false);
        let mut r = BitReader::new(&bytes, bytes.len() * 8);
        assert_eq!(read_int::<T>(&mut r, bits, "x").unwrap(), value);
        bytes
    }

    #[test]
    fn integers_use_their_natural_width_or_the_given_bits() {
        assert_eq!(round_trip(-2i32, None), [0xfe, 0xff, 0xff, 0xff]);
        assert_eq!(round_trip(0x1234u16, None), [0x34, 0x12]);
        assert_eq!(round_trip(5u8, Some(3)), [0b101]);
        assert_eq!(round_trip(i64::MIN, None), [0, 0, 0, 0, 0, 0, 0, 0x80]);
    }

    #[test]
    fn values_that_do_not_fit_the_bits_cannot_be_written() {
        let mut w = BitWriter::new();
        assert_eq!(
            write_int(&mut w, 8u8, Some(3), "x"),
            Err(EncodeError::OutOfRange { field: "x" })
        );
        assert_eq!(
            write_int(&mut w, -1i32, Some(3), "x"),
            Err(EncodeError::OutOfRange { field: "x" })
        );
    }

    #[test]
    fn array_counts_are_checked_before_allocating() {
        let mut w = BitWriter::new();
        w.write_u16_le(0xffff);
        let bytes = w.finish(false);
        let mut r = BitReader::new(&bytes, 16);
        assert!(matches!(
            read_array_len(&mut r, 1, "a"),
            Err(DecodeError::TooLong { .. })
        ));
        let mut w = BitWriter::new();
        w.write_u16_le(100);
        let bytes = w.finish(false);
        let mut r = BitReader::new(&bytes, 16);
        assert!(matches!(
            read_array_len(&mut r, 1, "a"),
            Err(DecodeError::Truncated { .. })
        ));
        assert_eq!(
            write_array_len(&mut BitWriter::new(), 0xffff, "a"),
            Err(EncodeError::TooLong {
                field: "a",
                len: 0xffff
            })
        );
    }
}
