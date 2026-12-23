//! Bit writer: appends LSB-first bits to a growing byte vector.

use crate::fstring::layout_of;
use crate::{BitError, FName};

/// Appends bits to a buffer, mirroring Unreal's `FBitWriter`.
///
/// Unused bits of the last byte are always zero.
#[derive(Debug, Default, Clone)]
pub struct BitWriter {
    bytes: Vec<u8>,
    num_bits: usize,
}

/// Lowest byte of a value; the only narrowing the writer needs.
fn low_byte(value: u64) -> u8 {
    let [byte, ..] = value.to_le_bytes();
    byte
}

impl BitWriter {
    /// Creates an empty writer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of payload bits written so far (no termination bit, no padding).
    pub fn num_bits(&self) -> usize {
        self.num_bits
    }

    /// Writes one bit.
    pub fn write_bit(&mut self, bit: bool) {
        self.write_bits(u64::from(bit), 1);
    }

    /// Writes the low `n` bits of `value`, LSB first. The value is masked to `n` bits.
    ///
    /// `n > 64` is a programming error: it trips a debug assertion and is treated as 64.
    pub fn write_bits(&mut self, value: u64, n: u32) {
        debug_assert!(n <= 64, "write_bits called with n = {n}");
        let mut remaining = n.min(64);
        let mut value = if remaining >= 64 {
            value
        } else {
            value & ((1u64 << remaining) - 1)
        };
        while remaining > 0 {
            let offset = u32::try_from(self.num_bits % 8).unwrap_or(0);
            if offset == 0 {
                self.bytes.push(0);
            }
            let take = (8 - offset).min(remaining);
            let chunk = low_byte(value) & (0xFFu8 >> (8 - take));
            if let Some(last) = self.bytes.last_mut() {
                *last |= chunk << offset;
            }
            value >>= take;
            remaining -= take;
            self.num_bits += usize::try_from(take).unwrap_or(0);
        }
    }

    /// Writes each byte as 8 bits; the stream need not be byte aligned.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        if self.num_bits.is_multiple_of(8) {
            self.bytes.extend_from_slice(bytes);
            self.num_bits = self.num_bits.saturating_add(bytes.len().saturating_mul(8));
        } else {
            for &byte in bytes {
                self.write_bits(u64::from(byte), 8);
            }
        }
    }

    /// Writes a 16-bit little-endian integer.
    pub fn write_u16_le(&mut self, value: u16) {
        self.write_bits(u64::from(value), 16);
    }

    /// Writes a 32-bit little-endian integer.
    pub fn write_u32_le(&mut self, value: u32) {
        self.write_bits(u64::from(value), 32);
    }

    /// Writes a 64-bit float as its 8 little-endian bytes.
    pub fn write_f64_le(&mut self, value: f64) {
        self.write_bits(value.to_bits(), 64);
    }

    /// Writes an `FVector` of doubles (three f64, 192 bits).
    pub fn write_fvector_f64(&mut self, x: f64, y: f64, z: f64) {
        self.write_f64_le(x);
        self.write_f64_le(y);
        self.write_f64_le(z);
    }

    /// Writes an `FRotator` of doubles (pitch, yaw, roll; three f64, 192 bits).
    pub fn write_frotator_f64(&mut self, pitch: f64, yaw: f64, roll: f64) {
        self.write_f64_le(pitch);
        self.write_f64_le(yaw);
        self.write_f64_le(roll);
    }

    /// Writes UE `SerializeIntPacked`: 7 data bits per byte, bit 0 of each byte is "more follows".
    pub fn write_int_packed(&mut self, value: u32) {
        self.write_int_packed64(u64::from(value));
    }

    /// 64-bit variant of [`write_int_packed`](Self::write_int_packed) (at most 10 bytes).
    pub fn write_int_packed64(&mut self, mut value: u64) {
        loop {
            let group = value & 0x7F;
            value >>= 7;
            let more = u64::from(value != 0);
            self.write_bits((group << 1) | more, 8);
            if value == 0 {
                break;
            }
        }
    }

    /// Writes UE `SerializeInt(Value, ValueMax)`: only as many bits as `max` needs.
    ///
    /// A `value >= max` saturates to `max - 1` as Unreal does; `max` of 0 or 1 writes nothing.
    pub fn write_int_wrapped(&mut self, value: u32, max: u32) {
        if max <= 1 {
            return;
        }
        let value = u64::from(value.min(max - 1));
        let max = u64::from(max);
        let mut written = 0u64;
        let mut mask = 1u64;
        while written + mask < max {
            let bit = value & mask != 0;
            self.write_bit(bit);
            if bit {
                written += mask;
            }
            mask <<= 1;
        }
    }

    /// Writes a NetGUID (64-bit packed integer, the NetGUID is not truncated to 32 bits).
    pub fn write_net_guid(&mut self, guid: u64) {
        self.write_int_packed64(guid);
    }

    /// Writes an FString: empty is length 0, pure ASCII is ANSI, anything else UTF-16LE.
    ///
    /// Fails with [`BitError::ValueTooLarge`] (and writes nothing) when the length prefix does not
    /// fit in an `i32`.
    pub fn write_fstring(&mut self, text: &str) -> Result<(), BitError> {
        let layout = layout_of(text)?;
        self.write_u32_le(u32::from_le_bytes(layout.save_num.to_le_bytes()));
        if text.is_empty() {
            return Ok(());
        }
        if layout.utf16 {
            for unit in text.encode_utf16() {
                self.write_u16_le(unit);
            }
            self.write_u16_le(0);
        } else {
            self.write_bytes(text.as_bytes());
            self.write_bytes(&[0]);
        }
        Ok(())
    }

    /// Writes an `FName` in the `StaticSerializeName` layout.
    ///
    /// Fails (writing nothing) when a text name's length prefix does not fit in an `i32`.
    pub fn write_fname(&mut self, name: &FName) -> Result<(), BitError> {
        match name {
            FName::Hardcoded(index) => {
                self.write_bit(true);
                self.write_int_packed(*index);
            }
            FName::Text { name, number } => {
                layout_of(name)?;
                self.write_bit(false);
                self.write_fstring(name)?;
                self.write_u32_le(*number);
            }
        }
        Ok(())
    }

    /// Writes the first `n` bits of `bits` (bit `i` is bit `i & 7` of byte `i >> 3`).
    ///
    /// Fails with [`BitError::Overrun`], writing nothing, when the slice has fewer than `n` bits.
    pub fn write_raw_bits(&mut self, bits: &[u8], n: usize) -> Result<(), BitError> {
        let available = bits.len().saturating_mul(8);
        if n > available {
            return Err(BitError::Overrun {
                wanted: n,
                remaining: available,
            });
        }
        let full_bytes = n / 8;
        self.write_bytes(bits.get(..full_bytes).unwrap_or_default());
        let tail_bits = u32::try_from(n % 8).unwrap_or(0);
        if let Some(&byte) = bits.get(full_bytes) {
            self.write_bits(u64::from(byte), tail_bits);
        }
        Ok(())
    }

    /// Appends all bits of another writer.
    pub fn append(&mut self, other: &BitWriter) {
        // `other` always holds at least `num_bits` bits, so the call cannot fail.
        let _ = self.write_raw_bits(&other.bytes, other.num_bits);
    }

    /// Ends the stream. With `termination_bit` one `1` bit follows the payload; zero bits pad to
    /// a byte boundary (a byte-aligned stream without termination gets no extra byte).
    pub fn finish(mut self, termination_bit: bool) -> Vec<u8> {
        if termination_bit {
            self.write_bit(true);
        }
        self.bytes
    }
}
