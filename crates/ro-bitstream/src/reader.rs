//! Bit reader over untrusted bytes. Every read returns a `Result`; nothing here panics.
//!
//! A failed primitive read (`read_bit`, `read_bits`, `read_bytes`, ...) does not advance the
//! position. After a failed composite read (integers, strings, names, vectors) the position is
//! unspecified: the caller must drop the data and the reader.
#![deny(clippy::indexing_slicing)]

use crate::fstring::DEFAULT_FSTRING_MAX_CHARS;
use crate::{BitError, FName};

/// Largest number of data bytes of a packed 32-bit integer.
const INT_PACKED_MAX_BYTES: u32 = 5;
/// Largest number of data bytes of a packed 64-bit integer.
const INT_PACKED64_MAX_BYTES: u32 = 10;

/// Reads LSB-first bits from a byte slice, mirroring Unreal's `FBitReader`.
#[derive(Debug, Clone)]
pub struct BitReader<'a> {
    bytes: &'a [u8],
    num_bits: usize,
    position: usize,
}

impl<'a> BitReader<'a> {
    /// Reads the first `num_bits` bits of `bytes`.
    ///
    /// `num_bits` is capped at the bit length of the buffer, so a hostile length cannot make the
    /// reader point past its data.
    pub fn new(bytes: &'a [u8], num_bits: usize) -> Self {
        Self {
            bytes,
            num_bits: num_bits.min(bytes.len().saturating_mul(8)),
            position: 0,
        }
    }

    /// Reads a stream ended by a termination bit: the highest set bit of the LAST byte is the
    /// termination bit and is not data. An empty buffer or a zero last byte is an error.
    pub fn from_terminated(bytes: &'a [u8]) -> Result<Self, BitError> {
        let last = bytes.last().copied().unwrap_or(0);
        if last == 0 {
            return Err(BitError::MissingTerminationBit);
        }
        let top_bit = usize::try_from(7 - last.leading_zeros()).unwrap_or(0);
        let num_bits = (bytes.len() - 1).saturating_mul(8).saturating_add(top_bit);
        Ok(Self::new(bytes, num_bits))
    }

    /// Bits consumed so far.
    pub fn position(&self) -> usize {
        self.position
    }

    /// Bits left to read.
    pub fn remaining(&self) -> usize {
        self.num_bits.saturating_sub(self.position)
    }

    fn require(&self, wanted: usize) -> Result<(), BitError> {
        let remaining = self.remaining();
        if wanted > remaining {
            Err(BitError::Overrun { wanted, remaining })
        } else {
            Ok(())
        }
    }

    /// Reads one bit.
    pub fn read_bit(&mut self) -> Result<bool, BitError> {
        Ok(self.read_bits(1)? != 0)
    }

    /// Reads `n <= 64` bits, the first bit read becoming bit 0 of the result.
    pub fn read_bits(&mut self, n: u32) -> Result<u64, BitError> {
        if n > 64 {
            return Err(BitError::InvalidBitCount { requested: n });
        }
        let wanted = usize::try_from(n).unwrap_or(usize::MAX);
        self.require(wanted)?;
        let mut value = 0u64;
        let mut got = 0u32;
        let mut position = self.position;
        while got < n {
            let byte = self.bytes.get(position / 8).copied().unwrap_or(0);
            let offset = u32::try_from(position % 8).unwrap_or(0);
            let take = (8 - offset).min(n - got);
            let chunk = u64::from((byte >> offset) & (0xFFu8 >> (8 - take)));
            value |= chunk << got;
            got += take;
            position += usize::try_from(take).unwrap_or(0);
        }
        self.position = position;
        Ok(value)
    }

    /// Reads `count` bytes (8 bits each, not necessarily aligned).
    ///
    /// The length is checked against the remaining bits before anything is allocated.
    pub fn read_bytes(&mut self, count: usize) -> Result<Vec<u8>, BitError> {
        let wanted = count.checked_mul(8).ok_or(BitError::Overrun {
            wanted: usize::MAX,
            remaining: self.remaining(),
        })?;
        self.require(wanted)?;
        if self.position.is_multiple_of(8) {
            let start = self.position / 8;
            let end = start.saturating_add(count);
            let slice = self.bytes.get(start..end).ok_or(BitError::Overrun {
                wanted,
                remaining: self.remaining(),
            })?;
            self.position += wanted;
            return Ok(slice.to_vec());
        }
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            out.push(self.read_u8()?);
        }
        Ok(out)
    }

    fn read_u8(&mut self) -> Result<u8, BitError> {
        let [byte, ..] = self.read_bits(8)?.to_le_bytes();
        Ok(byte)
    }

    /// Reads a 16-bit little-endian integer.
    pub fn read_u16_le(&mut self) -> Result<u16, BitError> {
        u16::try_from(self.read_bits(16)?).map_err(|_| BitError::ValueTooLarge)
    }

    /// Reads a 32-bit little-endian integer.
    pub fn read_u32_le(&mut self) -> Result<u32, BitError> {
        u32::try_from(self.read_bits(32)?).map_err(|_| BitError::ValueTooLarge)
    }

    /// Reads a 64-bit float from its 8 little-endian bytes.
    pub fn read_f64_le(&mut self) -> Result<f64, BitError> {
        Ok(f64::from_bits(self.read_bits(64)?))
    }

    /// Reads an `FVector` of doubles.
    pub fn read_fvector_f64(&mut self) -> Result<[f64; 3], BitError> {
        Ok([
            self.read_f64_le()?,
            self.read_f64_le()?,
            self.read_f64_le()?,
        ])
    }

    /// Reads an `FRotator` of doubles (pitch, yaw, roll).
    pub fn read_frotator_f64(&mut self) -> Result<[f64; 3], BitError> {
        self.read_fvector_f64()
    }

    /// Reads UE `SerializeIntPacked` as a 32-bit value.
    ///
    /// Strict: at most 5 bytes; a fifth byte with the "more" flag or a value above `u32::MAX` is
    /// [`BitError::ValueTooLarge`]. (The Node prototype truncates modulo 2^32 instead.)
    pub fn read_int_packed(&mut self) -> Result<u32, BitError> {
        let value = self.read_packed(INT_PACKED_MAX_BYTES)?;
        u32::try_from(value).map_err(|_| BitError::ValueTooLarge)
    }

    /// Reads the 64-bit packed integer (at most 10 bytes, the value must fit in `u64`).
    pub fn read_int_packed64(&mut self) -> Result<u64, BitError> {
        self.read_packed(INT_PACKED64_MAX_BYTES)
    }

    fn read_packed(&mut self, max_bytes: u32) -> Result<u64, BitError> {
        let mut value = 0u64;
        for index in 0..max_bytes {
            let byte = u64::from(self.read_u8()?);
            let data = byte >> 1;
            let shifted = data << (7 * index);
            if shifted >> (7 * index) != data {
                return Err(BitError::ValueTooLarge);
            }
            value |= shifted;
            if byte & 1 == 0 {
                return Ok(value);
            }
        }
        Err(BitError::ValueTooLarge)
    }

    /// Reads a NetGUID (64-bit packed integer).
    pub fn read_net_guid(&mut self) -> Result<u64, BitError> {
        self.read_int_packed64()
    }

    /// Reads UE `SerializeInt(Value, ValueMax)`. The result is always below `max`.
    pub fn read_int_wrapped(&mut self, max: u32) -> Result<u32, BitError> {
        let max = u64::from(max);
        let mut value = 0u64;
        let mut mask = 1u64;
        while value + mask < max {
            if self.read_bit()? {
                value += mask;
            }
            mask <<= 1;
        }
        u32::try_from(value).map_err(|_| BitError::ValueTooLarge)
    }

    /// Reads an FString of at most `max_chars` characters (code units for UTF-16).
    ///
    /// The limit counts characters as the Node reader does and is checked, together with the
    /// remaining stream length, before anything is allocated. ANSI decodes as latin1, a negative
    /// length is UTF-16LE (lone surrogates are [`BitError::InvalidString`]), one trailing NUL is
    /// stripped if present and a missing one is accepted.
    pub fn read_fstring(&mut self, max_chars: usize) -> Result<String, BitError> {
        let save_num = i32::from_le_bytes(self.read_u32_le()?.to_le_bytes());
        // unsigned_abs keeps i32::MIN from overflowing.
        let chars =
            usize::try_from(save_num.unsigned_abs()).map_err(|_| BitError::ValueTooLarge)?;
        if chars > max_chars {
            return Err(BitError::ValueTooLarge);
        }
        if save_num == 0 {
            return Ok(String::new());
        }
        if save_num > 0 {
            let mut bytes = self.read_bytes(chars)?;
            if bytes.last() == Some(&0) {
                bytes.pop();
            }
            return Ok(bytes.into_iter().map(char::from).collect());
        }
        let raw = self.read_bytes(chars.checked_mul(2).ok_or(BitError::ValueTooLarge)?)?;
        let mut units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        if units.last() == Some(&0) {
            units.pop();
        }
        char::decode_utf16(units)
            .collect::<Result<String, _>>()
            .map_err(|_| BitError::InvalidString)
    }

    /// Reads an `FName` in the `StaticSerializeName` layout.
    pub fn read_fname(&mut self) -> Result<FName, BitError> {
        if self.read_bit()? {
            return Ok(FName::Hardcoded(self.read_int_packed()?));
        }
        let name = self.read_fstring(DEFAULT_FSTRING_MAX_CHARS)?;
        let number = self.read_u32_le()?;
        Ok(FName::Text { name, number })
    }
}
