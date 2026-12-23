//! The integer and float primitives of the ported bodies (`fad` §0.1, `fsd` §1; K141 porting rules
//! 1–3).
//!
//! - A 32-bit product of the body (`imul`) is computed in `i64` and narrowed with a checked
//!   conversion: in-range content never overflows, and an overflow is a content error
//!   ([`CombatError::Overflow`]), never a copied wrap (R-RUST-3).
//! - `idiv` is Rust's `/` on integers: truncation toward zero, the body's `IDIV` and its reciprocal
//!   sequences (`0x51EB851F` for `/ 100`, `0xAE147AE1` for `/ -100` and `/ -200`).
//! - `trunc` is `cvttss2si` / `cvttsd2si` ([`crate::random_stream::truncate`], [`truncate_f64`]).
//! - The `(i16)` and `(u16)` cuts are written out where the body has them ([`low_i16`],
//!   [`low_u16`]): they keep the low 16 bits and wrap.

/// Why a ported body could not compute a value: content outside the body's domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CombatError {
    /// A product or sum does not fit `i32` (content far outside the client's ranges).
    #[error("a combat value does not fit i32")]
    Overflow,
    /// A resistance sum at or below −250: `GetMagicDamage` would divide by zero or less
    /// (`fsd` §4.3).
    #[error("a resistance sum at or below -250")]
    ResistanceDivisor,
}

/// `value` narrowed to `i32`.
pub fn narrow(value: i64) -> Result<i32, CombatError> {
    i32::try_from(value).map_err(|_| CombatError::Overflow)
}

/// `idiv(a × b, d)`: the product in `i64`, the division truncating toward zero, the quotient
/// narrowed. `d` is a constant of the body and never 0.
pub fn mul_div(a: i32, b: i32, d: i32) -> Result<i32, CombatError> {
    let product = i64::from(a) * i64::from(b);
    let quotient = product
        .checked_div(i64::from(d))
        .ok_or(CombatError::Overflow)?;
    narrow(quotient)
}

/// `a + b`, checked.
pub fn add(a: i32, b: i32) -> Result<i32, CombatError> {
    a.checked_add(b).ok_or(CombatError::Overflow)
}

/// `a − b`, checked.
pub fn sub(a: i32, b: i32) -> Result<i32, CombatError> {
    a.checked_sub(b).ok_or(CombatError::Overflow)
}

/// `a × b`, checked.
pub fn mul(a: i32, b: i32) -> Result<i32, CombatError> {
    a.checked_mul(b).ok_or(CombatError::Overflow)
}

/// `idiv(p × v, 100)`, saturating: the percent entries of the title bonuses (`fad` §1.8), which are
/// 0 in Phase 3.
pub fn percent_of(p: i32, v: i32) -> i32 {
    let product = i64::from(p) * i64::from(v) / 100;
    i32::try_from(product).unwrap_or(if product < 0 { i32::MIN } else { i32::MAX })
}

/// `cvttsd2si`: an `f64` truncated toward zero to `i32`; NaN and out-of-range values give the x86
/// "integer indefinite" `i32::MIN`, as the instruction does.
pub fn truncate_f64(value: f64) -> i32 {
    if value.is_nan() || value < f64::from(i32::MIN) || value >= f64::from(i32::MAX) + 1.0 {
        return i32::MIN;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "range checked above; the cast truncates toward zero as cvttsd2si does"
    )]
    let whole = value as i32;
    whole
}

/// `(i16) x`: the low 16 bits, sign-extended (`MOVSX r32, r16`). Wraps, never saturates.
pub fn low_i16(value: i32) -> i32 {
    let bytes = value.to_le_bytes();
    i32::from(i16::from_le_bytes([bytes[0], bytes[1]]))
}

/// `(u16) x`: the low 16 bits, zero-extended. Wraps, never saturates.
pub fn low_u16(value: i32) -> i32 {
    let bytes = value.to_le_bytes();
    i32::from(u16::from_le_bytes([bytes[0], bytes[1]]))
}

/// An `i32` converted to `f32` (`CVTDQ2PS` / `CVTSI2SS`: round to nearest).
pub fn to_f32(value: i32) -> f32 {
    value as f32
}
