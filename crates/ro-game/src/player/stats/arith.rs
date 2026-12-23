//! The integer and float conversions of the client's bodies (`fad` §0.1), written out where the
//! bodies have them (porting rule 3): a 16-bit cut wraps, it never saturates; `cvttss2si` and
//! `cvttsd2si` give the integer indefinite outside `i32`. Every 32-bit sum and product is computed in
//! `i64` and stopped at the bound ([`Bounds`], R-RUST-3). The durability port
//! ([`crate::equipment::durability`]) uses the same `cvttss2si` and `cvttsd2si`.

use std::cell::Cell;

/// A percent's whole (`idiv(…, 100)`, `fad` §0.1).
pub(super) const PERCENT: i64 = 100;

/// `(u16) x`: the low 16 bits (`fad` §0.1; wraps).
pub(super) fn low_u16(x: i32) -> u16 {
    let [a, b, _, _] = x.to_le_bytes();
    u16::from_le_bytes([a, b])
}

/// `(i16) x`: the low 16 bits, sign-extended (`fad` §0.1; wraps).
pub(super) fn low_i16(x: i32) -> i16 {
    let [a, b, _, _] = x.to_le_bytes();
    i16::from_le_bytes([a, b])
}

/// `(u8) x`: the low 8 bits.
pub(super) fn low_u8(x: i32) -> u8 {
    let [a, _, _, _] = x.to_le_bytes();
    a
}

/// `(f32)(u32) x`: the bits of `x` read as unsigned, converted to single precision (`fad` §1.5
/// converts `S` and `S + 40` this way).
pub(super) fn f32_of_bits(x: i32) -> f32 {
    u32::from_le_bytes(x.to_le_bytes()) as f32
}

/// `(f32) x` of a signed value (`cvtsi2ss`): rounded to the nearest single-precision value.
pub(super) fn f32_of(x: i32) -> f32 {
    x as f32
}

/// `cvttss2si`: toward zero; NaN or outside `i32` gives the integer indefinite `i32::MIN`.
pub(crate) fn cvtt(x: f32) -> i32 {
    const LIMIT: f32 = 2_147_483_648.0;
    if x.is_nan() || x >= LIMIT || x < -LIMIT {
        return i32::MIN;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "cvttss2si of the body: finite and inside the i32 range, checked above"
    )]
    let whole = x as i32;
    whole
}

/// `cvttsd2si` of a double-precision value: as [`cvtt`].
pub(crate) fn cvtt64(x: f64) -> i32 {
    const LIMIT: f64 = 2_147_483_648.0;
    if x.is_nan() || x >= LIMIT || x < -LIMIT {
        return i32::MIN;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "cvttsd2si: finite and inside the i32 range, checked above"
    )]
    let whole = x as i32;
    whole
}

/// The 32-bit arithmetic of one recalc (R-RUST-3). A sum or product that leaves `i32` stops at the
/// bound, and the first field it happened to is noted, so the caller can log it: only damaged data gets
/// there (the client's body wraps), and a character must be able to enter with it.
#[derive(Debug, Default)]
pub(super) struct Bounds(Cell<Option<&'static str>>);

impl Bounds {
    fn note(&self, field: &'static str) {
        if self.0.get().is_none() {
            self.0.set(Some(field));
        }
    }

    /// The first field that was stopped at a bound.
    pub(super) fn first(&self) -> Option<&'static str> {
        self.0.get()
    }

    /// A sum or product computed in `i64`, as an `i32`.
    pub(super) fn narrow(&self, value: i64, field: &'static str) -> i32 {
        i32::try_from(value).unwrap_or_else(|_| {
            self.note(field);
            if value < 0 { i32::MIN } else { i32::MAX }
        })
    }

    /// `a + b`.
    pub(super) fn add(&self, a: i32, b: i32, field: &'static str) -> i32 {
        self.narrow(i64::from(a) + i64::from(b), field)
    }

    /// `idiv(a * b, 100)`: the quotient truncated toward zero.
    pub(super) fn percent_of(&self, a: i64, b: i64, field: &'static str) -> i32 {
        self.narrow(a.saturating_mul(b) / PERCENT, field)
    }
}
