//! Unreal `FString` as it is on the wire: a signed `i32` count, then that many ANSI bytes, or for a
//! negative count that many UTF-16 units, terminator included. The value keeps the units exactly,
//! so every string that decodes re-encodes to the same bytes, also one without a terminator.
#![deny(clippy::indexing_slicing)]

use ro_bitstream::{BitReader, BitWriter};

use crate::wire::Reader;

use crate::{DecodeError, EncodeError};

/// An `FString` with its units as they are on the wire.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct FString {
    units: Units,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Units {
    Ansi(Vec<u8>),
    Utf16(Vec<u16>),
}

impl Default for Units {
    fn default() -> Self {
        Self::Ansi(Vec::new())
    }
}

/// Why the units of an `FString` are no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the UTF-16 units of the string are not valid text")]
pub struct FStringError;

/// Bytes (or bits) that `count` units of `unit_size` take, checked for overflow.
fn units_needed(count: usize, unit_size: usize, field: &'static str) -> Result<usize, DecodeError> {
    count
        .checked_mul(unit_size)
        .ok_or(DecodeError::InvalidLength { field })
}

impl From<&str> for FString {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl FString {
    /// The string as Unreal writes it: empty as count 0, pure ASCII as ANSI, anything else as
    /// UTF-16, both with a terminator.
    pub fn new(text: &str) -> Self {
        if text.is_empty() {
            return Self::default();
        }
        let units = if text.is_ascii() {
            let mut bytes = text.as_bytes().to_vec();
            bytes.push(0);
            Units::Ansi(bytes)
        } else {
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            wide.push(0);
            Units::Utf16(wide)
        };
        Self { units }
    }

    /// ANSI units exactly as on the wire, terminator included.
    pub fn from_ansi_units(units: Vec<u8>) -> Self {
        Self {
            units: Units::Ansi(units),
        }
    }

    /// UTF-16 units exactly as on the wire, terminator included. No units is the empty string.
    pub fn from_utf16_units(units: Vec<u16>) -> Self {
        if units.is_empty() {
            return Self::default();
        }
        Self {
            units: Units::Utf16(units),
        }
    }

    /// Whether the string is empty as `FString::Len` sees it: no units, or only the terminator.
    /// `FStrProperty::Identical` compares by length and text, so such a string equals the zero
    /// value an RPC parameter is compared with (`FRepLayout::SendPropertiesForRPC`).
    pub fn is_empty(&self) -> bool {
        match &self.units {
            Units::Ansi(units) => units.len() <= 1,
            Units::Utf16(units) => units.len() <= 1,
        }
    }

    /// The ANSI units, if the string is stored as ANSI.
    pub fn ansi_units(&self) -> Option<&[u8]> {
        match &self.units {
            Units::Ansi(units) => Some(units),
            Units::Utf16(_) => None,
        }
    }

    /// The units themselves, terminator included, for a secret whose memory the caller wipes.
    ///
    /// # Errors
    /// The UTF-16 units of a string that is not stored as ANSI.
    pub fn into_units(self) -> Result<Vec<u8>, Vec<u16>> {
        match self.units {
            Units::Ansi(units) => Ok(units),
            Units::Utf16(units) => Err(units),
        }
    }

    /// The UTF-16 units, if the string is stored as UTF-16.
    pub fn utf16_units(&self) -> Option<&[u16]> {
        match &self.units {
            Units::Utf16(units) => Some(units),
            Units::Ansi(_) => None,
        }
    }

    /// The text as Unreal loads it: the last unit is replaced by the terminator, the text ends at
    /// the first terminator (and, for UTF-16, at the first `0xffff`), ANSI bytes are widened as
    /// Latin-1.
    pub fn to_text(&self) -> Result<String, FStringError> {
        match &self.units {
            Units::Ansi(units) => {
                let body = units.split_last().map_or(&[][..], |(_, body)| body);
                let end = body.iter().position(|b| *b == 0).unwrap_or(body.len());
                Ok(body.iter().take(end).map(|b| char::from(*b)).collect())
            }
            Units::Utf16(units) => {
                let body = units.split_last().map_or(&[][..], |(_, body)| body);
                let end = body
                    .iter()
                    .position(|u| *u == 0 || *u == 0xffff)
                    .unwrap_or(body.len());
                char::decode_utf16(body.iter().take(end).copied())
                    .collect::<Result<String, _>>()
                    .map_err(|_| FStringError)
            }
        }
    }

    /// The signed count of the wire form.
    fn save_num(&self, field: &'static str) -> Result<i32, EncodeError> {
        let too_long = |len| EncodeError::TooLong { field, len };
        match &self.units {
            Units::Ansi(units) => i32::try_from(units.len()).map_err(|_| too_long(units.len())),
            Units::Utf16(units) => i32::try_from(units.len())
                .map(|n| -n)
                .map_err(|_| too_long(units.len())),
        }
    }

    /// Splits a count into (number of units, UTF-16).
    fn units_of(save_num: i32) -> (usize, bool) {
        let count = usize::try_from(save_num.unsigned_abs()).unwrap_or(usize::MAX);
        (count, save_num < 0)
    }

    /// Reads the byte form (TCP).
    pub fn decode(r: &mut Reader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let save_num = r.i32(field)?;
        if save_num == i32::MIN {
            return Err(DecodeError::InvalidLength { field });
        }
        let (count, utf16) = Self::units_of(save_num);
        if utf16 {
            let bytes = r.take(units_needed(count, 2, field)?, field)?;
            let (pairs, _) = bytes.as_chunks::<2>();
            let units = pairs.iter().map(|p| u16::from_le_bytes(*p)).collect();
            Ok(Self::from_utf16_units(units))
        } else {
            Ok(Self::from_ansi_units(r.take(count, field)?.to_vec()))
        }
    }

    /// Appends the byte form (TCP); on error nothing is appended.
    pub fn encode(&self, out: &mut Vec<u8>, field: &'static str) -> Result<(), EncodeError> {
        out.extend_from_slice(&self.save_num(field)?.to_le_bytes());
        match &self.units {
            Units::Ansi(units) => out.extend_from_slice(units),
            Units::Utf16(units) => units
                .iter()
                .for_each(|u| out.extend_from_slice(&u.to_le_bytes())),
        }
        Ok(())
    }

    /// Reads the bit form (UDP).
    pub fn read_bits(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let bits = |source| DecodeError::Bits { field, source };
        let raw = r.read_u32_le().map_err(bits)?;
        let save_num = i32::from_le_bytes(raw.to_le_bytes());
        if save_num == i32::MIN {
            return Err(DecodeError::InvalidLength { field });
        }
        let (count, utf16) = Self::units_of(save_num);
        let needed = units_needed(count, if utf16 { 16 } else { 8 }, field)?;
        if needed > r.remaining() {
            return Err(DecodeError::Truncated {
                field,
                needed,
                remaining: r.remaining(),
            });
        }
        if utf16 {
            let mut units = Vec::with_capacity(count);
            for _ in 0..count {
                units.push(r.read_u16_le().map_err(bits)?);
            }
            Ok(Self::from_utf16_units(units))
        } else {
            Ok(Self::from_ansi_units(r.read_bytes(count).map_err(bits)?))
        }
    }

    /// Writes the bit form (UDP); on error nothing is written.
    pub fn write_bits(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        let save_num = self.save_num(field)?;
        w.write_u32_le(u32::from_le_bytes(save_num.to_le_bytes()));
        match &self.units {
            Units::Ansi(units) => w.write_bytes(units),
            Units::Utf16(units) => units.iter().for_each(|u| w.write_u16_le(*u)),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes_of(s: &FString) -> Vec<u8> {
        let mut out = Vec::new();
        s.encode(&mut out, "s").unwrap();
        out
    }

    /// A caller that wipes a secret gets the units of either form, the terminator included.
    #[test]
    fn the_units_are_handed_out_whole() {
        assert_eq!(FString::new("1234").into_units(), Ok(b"1234\0".to_vec()));
        let wide: Vec<u16> = "١٢\0".encode_utf16().collect();
        assert_eq!(FString::new("١٢").into_units(), Err(wide));
    }

    #[test]
    fn written_as_unreal_writes_it() {
        assert_eq!(bytes_of(&FString::new("")), [0, 0, 0, 0]);
        assert_eq!(bytes_of(&FString::new("EA")), [3, 0, 0, 0, b'E', b'A', 0]);
        // Not pure ASCII: UTF-16 with a negative count.
        assert_eq!(
            bytes_of(&FString::new("é")),
            [0xfe, 0xff, 0xff, 0xff, 0xe9, 0, 0, 0]
        );
    }

    #[test]
    fn any_units_round_trip_and_load_as_unreal_loads_them() {
        for wire in [
            vec![2, 0, 0, 0, b'a', b'b'], // no terminator: the last unit is dropped
            vec![3, 0, 0, 0, 0xe9, 0, b'x'], // Latin-1, stops at the first terminator
            vec![0xfd, 0xff, 0xff, 0xff, 0x3b, 0x01, 0xff, 0xff, 0, 0],
        ] {
            let s = FString::decode(&mut Reader::new(&wire), "s").unwrap();
            assert_eq!(bytes_of(&s), wire);
        }
        let s = FString::decode(&mut Reader::new(&[2, 0, 0, 0, b'a', b'b']), "s").unwrap();
        assert_eq!(s.to_text().as_deref(), Ok("a"));
        let s = FString::decode(&mut Reader::new(&[3, 0, 0, 0, 0xe9, 0, b'x']), "s").unwrap();
        assert_eq!(s.to_text().as_deref(), Ok("é"));
    }

    #[test]
    fn hostile_counts_are_rejected_before_allocating() {
        let min = i32::MIN.to_le_bytes();
        assert_eq!(
            FString::decode(&mut Reader::new(&min), "s"),
            Err(DecodeError::InvalidLength { field: "s" })
        );
        let huge = i32::MAX.to_le_bytes();
        assert!(matches!(
            FString::decode(&mut Reader::new(&huge), "s"),
            Err(DecodeError::Truncated { .. })
        ));
        let mut w = BitWriter::new();
        w.write_u32_le(u32::from_le_bytes((-1_000_000i32).to_le_bytes()));
        let bytes = w.finish(false);
        let mut r = BitReader::new(&bytes, bytes.len() * 8);
        assert!(matches!(
            FString::read_bits(&mut r, "s"),
            Err(DecodeError::Truncated { .. })
        ));
    }

    #[test]
    fn bit_form_matches_the_byte_form() {
        for text in ["", "EA2105B9", "ğüş"] {
            let s = FString::new(text);
            let mut w = BitWriter::new();
            s.write_bits(&mut w, "s").unwrap();
            let bits = w.finish(false);
            assert_eq!(bits, bytes_of(&s));
            let mut r = BitReader::new(&bits, bits.len() * 8);
            assert_eq!(FString::read_bits(&mut r, "s").unwrap(), s);
        }
    }
}
