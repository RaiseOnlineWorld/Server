//! Byte-level reading for the TCP codecs. Public so that hand-written codecs build on the same
//! checks as the generated ones. The reader faces untrusted bytes: every read checks the
//! remaining length first and returns an error instead of panicking (R-PROTO-7).
#![deny(clippy::indexing_slicing)]

use crate::{DecodeError, EncodeError};

/// How deep compressed messages may nest: a compressed message may contain any message except
/// another compressed one. The official server never nests them (`tcp.zlib.messages_per_frame`),
/// and the bound keeps a small packet from expanding without end.
pub const MAX_ZLIB_NESTING: usize = 1;

/// The operators of catalog conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    /// `==`
    Eq,
    /// `!=`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `&`: at least one bit of the mask is set.
    AnyBit,
}

/// One comparison of a catalog condition. An absent field (`None`) makes it false.
pub fn holds(value: Option<i128>, op: CmpOp, constant: i128) -> bool {
    value.is_some_and(|v| match op {
        CmpOp::Eq => v == constant,
        CmpOp::Ne => v != constant,
        CmpOp::Lt => v < constant,
        CmpOp::Le => v <= constant,
        CmpOp::Gt => v > constant,
        CmpOp::Ge => v >= constant,
        CmpOp::AnyBit => v & constant != 0,
    })
}

/// Reads little-endian values from the front of a byte slice.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    /// The bytes not read yet.
    rest: &'a [u8],
}

macro_rules! read_le {
    ($($name:ident: $ty:ty),*) => {$(
        /// Reads one little-endian value.
        pub fn $name(&mut self, field: &'static str) -> Result<$ty, DecodeError> {
            Ok(<$ty>::from_le_bytes(self.array(field)?))
        }
    )*};
}

impl<'a> Reader<'a> {
    /// A reader over the whole slice.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    /// Bytes not read yet.
    pub fn remaining(&self) -> usize {
        self.rest.len()
    }

    /// The next byte, without reading it.
    pub fn peek(&self) -> Option<u8> {
        self.rest.first().copied()
    }

    /// The next `n` bytes.
    pub fn take(&mut self, n: usize, field: &'static str) -> Result<&'a [u8], DecodeError> {
        match self.rest.split_at_checked(n) {
            Some((head, tail)) => {
                self.rest = tail;
                Ok(head)
            }
            None => Err(DecodeError::Truncated {
                field,
                needed: n,
                remaining: self.rest.len(),
            }),
        }
    }

    /// Everything that is left.
    pub fn rest(&mut self) -> &'a [u8] {
        std::mem::take(&mut self.rest)
    }

    /// The next `N` bytes as an array.
    pub fn array<const N: usize>(&mut self, field: &'static str) -> Result<[u8; N], DecodeError> {
        let bytes = self.take(N, field)?;
        bytes.try_into().map_err(|_| DecodeError::Truncated {
            field,
            needed: N,
            remaining: bytes.len(),
        })
    }

    read_le!(u8: u8, i8: i8, u16: u16, i16: i16, u32: u32, i32: i32, u64: u64, i64: i64, f32: f32, f64: f64);

    /// A `bool8`: 0 or 1, anything else is an error.
    pub fn bool8(&mut self, field: &'static str) -> Result<bool, DecodeError> {
        match self.u8(field)? {
            0 => Ok(false),
            1 => Ok(true),
            value => Err(DecodeError::InvalidBool { field, value }),
        }
    }

    /// Fails unless everything was read.
    pub fn finish(&self, field: &'static str) -> Result<(), DecodeError> {
        match self.rest.len() {
            0 => Ok(()),
            count => Err(DecodeError::TrailingBytes { field, count }),
        }
    }

    /// Checks a count against the remaining bytes and the smallest element size before anything
    /// is allocated for it.
    pub fn count(
        &self,
        count: usize,
        min_element_size: usize,
        field: &'static str,
    ) -> Result<usize, DecodeError> {
        let too_large = || DecodeError::CountTooLarge {
            field,
            count: u64::try_from(count).unwrap_or(u64::MAX),
        };
        let needed = count.checked_mul(min_element_size).ok_or_else(too_large)?;
        if needed > self.rest.len() {
            return Err(too_large());
        }
        Ok(count)
    }
}

/// A length or count read from the wire, as `usize`. Negative values are errors.
pub fn length<T: TryInto<usize>>(value: T, field: &'static str) -> Result<usize, DecodeError> {
    value
        .try_into()
        .map_err(|_| DecodeError::InvalidLength { field })
}

/// A length or count to be written into a field of type `T`.
pub fn length_as<T: TryFrom<usize>>(len: usize, field: &'static str) -> Result<T, EncodeError> {
    T::try_from(len).map_err(|_| EncodeError::TooLong { field, len })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_little_endian_values_and_reports_the_shortfall() {
        let mut r = Reader::new(&[0x34, 0x12, 0xff, 1, 2]);
        assert_eq!(r.u16("a"), Ok(0x1234));
        assert_eq!(r.i8("b"), Ok(-1));
        assert_eq!(
            r.u32("c"),
            Err(DecodeError::Truncated {
                field: "c",
                needed: 4,
                remaining: 2
            })
        );
        assert_eq!(r.remaining(), 2, "a failed read consumes nothing");
        assert_eq!(
            r.finish("m"),
            Err(DecodeError::TrailingBytes {
                field: "m",
                count: 2
            })
        );
    }

    #[test]
    fn conditions_are_false_for_absent_fields() {
        assert!(holds(Some(3), CmpOp::AnyBit, 0x02));
        assert!(!holds(Some(4), CmpOp::AnyBit, 0x02));
        assert!(holds(Some(-1), CmpOp::Lt, 0));
        assert!(!holds(None, CmpOp::Ne, 1));
    }

    #[test]
    fn bool8_is_zero_or_one() {
        let mut r = Reader::new(&[0, 1, 2]);
        assert_eq!(r.bool8("x"), Ok(false));
        assert_eq!(r.bool8("x"), Ok(true));
        assert_eq!(
            r.bool8("x"),
            Err(DecodeError::InvalidBool {
                field: "x",
                value: 2
            })
        );
    }

    #[test]
    fn counts_are_checked_against_the_remaining_bytes() {
        let r = Reader::new(&[0; 8]);
        assert_eq!(r.count(4, 2, "a"), Ok(4));
        assert_eq!(
            r.count(5, 2, "a"),
            Err(DecodeError::CountTooLarge {
                field: "a",
                count: 5
            })
        );
        assert!(r.count(usize::MAX, 2, "a").is_err());
    }

    #[test]
    fn lengths_convert_with_checks() {
        assert_eq!(
            length(-1i32, "n"),
            Err(DecodeError::InvalidLength { field: "n" })
        );
        assert_eq!(length(7u16, "n"), Ok(7));
        assert_eq!(
            length_as::<u8>(256, "s"),
            Err(EncodeError::TooLong {
                field: "s",
                len: 256
            })
        );
        assert_eq!(length_as::<u8>(255, "s"), Ok(255));
    }
}
