//! The release costs of a skill (plan Phase 3 Task 25): a port of `FlySkillConsume`
//! (`0x145785920`, `fsd` §10; K141): the ammunition item `UseItem` × `NeedArrow`'s low byte (at least
//! 1; 1 for a skill that is not type 2), the MP `Msp`, and the cooldown `ReCastTime` seconds when the
//! tunable `0x14BEEB76C` is non-zero and the caster does not cast instantly (`m_bInstantCast`).
//!
//! The cooldown is the body's 100 ns tick count `floor(f64(cd × 1e7 + 0.5))`, with `cd × 1e7 + 0.5`
//! in single precision. The client's per-skill override map (`0x14BEEB940`, under the flag
//! `+0x2C8C & 0x40`) is an OPEN input with no entry (porting rule 7).

use std::time::Duration;

use ro_content::{MagicBase, MagicType2};
use ro_util::ItemId;

/// `Type1` of an arrow.
const TYPE_ARROW: u8 = 2;
/// `1.0e7f` (`0x4B189680`): seconds to 100 ns ticks.
const TICKS_PER_SECOND: f32 = f32::from_bits(0x4B18_9680);
/// `0.5f` (`0x3F000000`): the tick rounding.
const TICK_ROUNDING: f32 = f32::from_bits(0x3F00_0000);
/// Nanoseconds per 100 ns tick.
const NANOS_PER_TICK: u64 = 100;

/// What one release takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseCosts {
    /// The item and the pieces `RemoveItem` takes; `None` for a skill that names no item.
    pub item: Option<(ItemId, u32)>,
    /// The MP `MSpChange` takes (`Msp`).
    pub mana: i32,
    /// The cooldown stamped, if any.
    pub cooldown: Option<Duration>,
}

/// The inputs of `FlySkillConsume` beyond the skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReleaseInputs {
    /// The tunable `0x14BEEB76C` (`FlySkillCooldownOn`).
    pub cooldown_stamp_on: bool,
    /// `m_bInstantCast` of the caster (no writer is ported: false).
    pub instant_cast: bool,
}

/// The pieces `FlySkillConsume` takes: the low byte of `NeedArrow` of a `Type1` 2 skill with its
/// `MAGIC_TYPE2` row `arrow`, at least 1; 1 for any other skill. It is also the number of arrows a
/// release flies (Task 25b).
pub fn arrow_count(magic: &MagicBase, arrow: Option<&MagicType2>) -> u8 {
    let mut count: u8 = 1;
    if magic.first_effect_type == TYPE_ARROW
        && let Some(row) = arrow
    {
        count = row.required_arrow_count.to_le_bytes()[0];
        if count == 0 {
            count = 1;
        }
    }
    count
}

/// `FlySkillConsume(skill)` (module documentation); `arrow` is the skill's `MAGIC_TYPE2` row.
pub fn release_costs(
    magic: &MagicBase,
    arrow: Option<&MagicType2>,
    inputs: ReleaseInputs,
) -> ReleaseCosts {
    let count = arrow_count(magic, arrow);
    let seconds = magic.cooldown.as_secs_f32();
    let cooldown = (inputs.cooldown_stamp_on && !inputs.instant_cast && seconds > 0.0)
        .then(|| cooldown_duration(seconds));
    ReleaseCosts {
        item: magic.required_item.map(|item| (item, u32::from(count))),
        mana: magic.mana_cost,
        cooldown,
    }
}

/// The body's tick count of `seconds` as a duration.
fn cooldown_duration(seconds: f32) -> Duration {
    let ticks = f64::from(seconds * TICKS_PER_SECOND + TICK_ROUNDING).floor();
    // A cooldown is below 3600 s in the build (3.6e10 ticks): exact in f64 and inside u64.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a floored non-negative tick count far below u64::MAX (cvttsd2si of the body)"
    )]
    let ticks = ticks.max(0.0) as u64;
    Duration::from_nanos(ticks.saturating_mul(NANOS_PER_TICK))
}
