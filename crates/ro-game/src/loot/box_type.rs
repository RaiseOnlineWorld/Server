//! The box drop type of a monster, a port of `0x145798030` (called by `InitMonsterInfo` and
//! `SetNpcTable`; `fpl` §5.2, K141): `m_BoxDropType` starts at 0 and is set from the monster's
//! `title` only while the runtime flag `0x14C48DF4C` (`LootBoxDropTypeOn`, compiled 0) is on. The
//! value is the loot owner's mode ([`super::owner`]) and what a monster's spawn information sends
//! (Task 20's entry: 0 for every one of the five captured monster kinds).

use crate::random_stream::FRandomStream;

/// The titles whose value is the box drop type itself.
const TITLES_KEPT: [i32; 7] = [0, 1, 2, 4, 5, 6, 8];
/// The title of the three-way roll.
const TITLE_ROLLED: i32 = 3;
/// The title of the two-way roll.
const TITLE_ONE_OR_TWO: i32 = 7;
/// The three-way roll's range (`RandRange(1, 10000)`).
const ROLL_MIN: i32 = 1;
/// Its upper bound.
const ROLL_MAX: i32 = 10_000;
/// The two-way roll's range (`RandRange(1, 2)`).
const ONE_OR_TWO: (i32, i32) = (1, 2);
/// The results of the three-way roll.
const LOW: u8 = 0;
/// Its middle result.
const MIDDLE: u8 = 1;
/// Its high result.
const HIGH: u8 = 2;

/// The thresholds of the three-way roll (`LootBoxTypeLowRollMax` 2000 at `0x14BEEB7EC`,
/// `LootBoxTypeMiddleRollSpan` 4000 at `0x14BEEB7F0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoxTypeRoll {
    /// A roll at most this gives 0.
    pub low_max: i32,
    /// A roll above `low_max` + this gives 2, else 1.
    pub middle_span: i32,
}

/// `m_BoxDropType` of a monster of `title` at its spawn: 0 unless `flag` is on; else the title
/// itself for 0, 1, 2, 4, 5, 6 and 8, a roll of stream B for 3 (at most `low_max` → 0, above
/// `low_max + middle_span` → 2, else 1) and for 7 (1 or 2), and 0 for any other title. No draw
/// while the flag is off.
pub fn at_spawn(title: i32, flag: bool, stream_b: &mut FRandomStream, roll: BoxTypeRoll) -> u8 {
    if !flag {
        return LOW;
    }
    if TITLES_KEPT.contains(&title) {
        return u8::try_from(title).unwrap_or(LOW);
    }
    match title {
        TITLE_ROLLED => {
            let r = stream_b.rand_range(ROLL_MIN, ROLL_MAX);
            if r <= roll.low_max {
                LOW
            } else if i64::from(r) > i64::from(roll.low_max) + i64::from(roll.middle_span) {
                HIGH
            } else {
                MIDDLE
            }
        }
        TITLE_ONE_OR_TWO => {
            u8::try_from(stream_b.rand_range(ONE_OR_TWO.0, ONE_OR_TWO.1)).unwrap_or(LOW)
        }
        _ => LOW,
    }
}
