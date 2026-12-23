//! The hit roll `GetHitRate` (native entry `0x14552A530` → body `0x1457891F0`; `fad` §4, K141).
//!
//! One draw `n = trunc(fraction × 10000.0f)` (0 … 9999) from stream A for a player and stream B for
//! any other unit; the first rate row whose `f32` threshold the rate reaches gives the band bounds
//! (a NaN rate falls to the last row): 1 great success, 2 success, 3 normal, 4 fail.

use ro_protocol::enums::UnitType;

use crate::random_stream::{FRandomStream, UnitStreams, truncate};

/// `10000.0f` (`0x461C4000`): the scale of the hit roll's draw.
const ROLL_SCALE: f32 = 10_000.0;

/// The nine rate rows: `(threshold, great success up to, success up to, normal up to)`; the last
/// row's threshold is never compared (`fad` §4 table). The thresholds are the body's `f32`
/// constants: 0.8 = `0x3F4CCCCD`, 0.33 = `0x3EA8F5C3`, 0.2 = `0x3E4CCCCD`.
const ROWS: [(f32, i32, i32, i32); 8] = [
    (5.0, 3499, 7499, 9799),
    (3.0, 2499, 5999, 9599),
    (2.0, 1999, 4999, 9399),
    (1.25, 1499, 3999, 9199),
    (0.8, 999, 2999, 8999),
    (0.5, 799, 2499, 7999),
    (0.33, 599, 1999, 6999),
    (0.2, 399, 1499, 5999),
];
/// The bounds of the last row ("otherwise").
const LAST_ROW: (i32, i32, i32) = (199, 999, 4999);

/// The band of a hit roll (`GetHitRate`'s return value).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HitBand {
    /// 1: great success.
    GreatSuccess,
    /// 2: success.
    Success,
    /// 3: normal.
    Normal,
    /// 4: fail (a miss).
    Fail,
}

impl HitBand {
    /// Whether the band lands a hit: bands 1 … 3 hit alike, band 4 misses (`fad` §2.4).
    pub fn lands(self) -> bool {
        self != Self::Fail
    }

    /// The body's number of the band.
    pub fn number(self) -> u8 {
        match self {
            Self::GreatSuccess => 1,
            Self::Success => 2,
            Self::Normal => 3,
            Self::Fail => 4,
        }
    }
}

/// The band of the draw `n` (0 … 9999) at `rate`.
pub fn band_of(rate: f32, n: i32) -> HitBand {
    let (great, success, normal) = ROWS
        .iter()
        .find(|(threshold, ..)| rate >= *threshold)
        .map_or(LAST_ROW, |(_, a, b, c)| (*a, *b, *c));
    if n <= great {
        HitBand::GreatSuccess
    } else if n <= success {
        HitBand::Success
    } else if n <= normal {
        HitBand::Normal
    } else {
        HitBand::Fail
    }
}

/// The draw of one hit roll on `stream`: a step, then `trunc(fraction × 10000.0f)`.
pub fn draw(stream: &mut FRandomStream) -> i32 {
    truncate(stream.fraction() * ROLL_SCALE)
}

/// `GetHitRate(self, rate)`: one draw from stream A when `roller` is a player, from stream B
/// otherwise.
pub fn get_hit_rate(roller: UnitType, streams: &mut UnitStreams, rate: f32) -> HitBand {
    let stream = if roller == UnitType::UnitPlayer {
        &mut streams.a
    } else {
        &mut streams.b
    };
    band_of(rate, draw(stream))
}
