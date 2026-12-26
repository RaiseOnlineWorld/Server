//! The low-HP set-item triggers of the regeneration tick (`0x145794790`,
//! `formulas-progression-loot.md` §4.3; plan Phase 3 Task 29): called inside `HPTimeChange`
//! between the item HP proc and the item MP proc, on the unit's stream A. Their inputs are the set
//! rows of the worn items ([`crate::player::stats::SetBonuses`]) and the stamps [`LowHpStamps`], which
//! every HP change with an attacker keeps (`HpChange` `0x1457A61B0`; Phase 4 Task 12).

use super::RegenSettings;
use crate::random_stream::FRandomStream;

/// A low-HP trigger's chance that fires without a roll, and the upper end of its roll
/// `RandRange(0, 10000)` (`fpl` §4.3).
const TRIGGER_CERTAIN: i32 = 10_000;
/// The seconds between two attempts of the 20 % trigger.
const TRIGGER_20_RETRY_S: i32 = 60;
/// The seconds between two attempts of the 10 % trigger.
const TRIGGER_10_RETRY_S: i32 = 30;
/// The seconds HP must stay under the threshold before a trigger.
const TRIGGER_UNDER_S: i32 = 3;

/// The classes (`PlayerClass % 100`) whose HP changes keep the stamps (`0x1457A61B0`).
const STAMPED_CLASSES: [u8; 4] = [6, 8, 10, 12];
/// `% 100` of the class byte.
const CLASS_TYPE_DIVISOR: u8 = 100;
/// The lowest level whose HP changes keep the stamps (`0x3B < m_bLevel`).
const STAMPED_LEVEL: u8 = 60;
/// The percents of the two thresholds.
const UNDER_20: i64 = 20;
const UNDER_10: i64 = 10;

/// Whether a low-HP set-item trigger casts its skill: not built (G-P3-130). The apply asks it before it logs a
/// fired trigger as unwired, and the skill matrix reads it ([`crate::audit`], K224). The procs on damage given
/// and taken (`item_set.cause_damage_skill_*`, `receive_damage_skill_*`) fire since Phase 7 Task 38
/// (`instance::triggers`, `set_procs_on_hit`); the matrix still shows every set's skill by this answer.
pub fn casts_skill() -> bool {
    false
}

/// The stamps of the low-HP triggers, Unix seconds, 0 = none (`+0x1448`, `+0x1450`, `+0xEC8`, `+0xECC`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LowHpStamps {
    /// `m_LastHPUnderPercent20Time`: since when HP is under 20 %.
    pub under_20_since: i32,
    /// `m_LastHPUnderPercent10Time`: since when HP is under 10 %.
    pub under_10_since: i32,
    /// The last attempt of the 20 % trigger.
    pub last_20_attempt: i32,
    /// The last attempt of the 10 % trigger.
    pub last_10_attempt: i32,
}

impl LowHpStamps {
    /// The stamps after an HP change by an attacker (`0x1457A69B2` …): for each threshold, a change
    /// from at least it to under it stamps `now_s` unless a stamp stands, and one that ends above it
    /// clears the stamp. Only for a living character of [`STAMPED_CLASSES`] from [`STAMPED_LEVEL`] on;
    /// the caller passes the changes that have an attacker (the character itself counts as one).
    pub fn on_hp_change(
        &mut self,
        (class_id, level): (u8, u8),
        maximum: i32,
        (before, after): (i32, i32),
        now_s: i32,
    ) {
        if after <= 0
            || level < STAMPED_LEVEL
            || !STAMPED_CLASSES.contains(&(class_id % CLASS_TYPE_DIVISOR))
        {
            return;
        }
        for (stamp, percent) in [
            (&mut self.under_20_since, UNDER_20),
            (&mut self.under_10_since, UNDER_10),
        ] {
            let threshold = threshold(maximum, percent);
            if before >= threshold && after < threshold {
                if *stamp == 0 {
                    *stamp = now_s;
                }
            } else if after > threshold {
                *stamp = 0;
            }
        }
    }

    /// The character died: no HP is under a threshold any more. The waits of the last attempts stay.
    pub fn end_life(&mut self) {
        self.under_20_since = 0;
        self.under_10_since = 0;
    }

    /// Writes what a tick's triggers did: their attempts, and the cleared stamp of one that fired.
    pub fn triggered(&mut self, outcome: &LowHpOutcome) {
        if outcome.clear_under_20 {
            self.under_20_since = 0;
        }
        if outcome.clear_under_10 {
            self.under_10_since = 0;
        }
        if let Some(at) = outcome.attempted_20 {
            self.last_20_attempt = at;
        }
        if let Some(at) = outcome.attempted_10 {
            self.last_10_attempt = at;
        }
    }
}

/// `(MaxHp × percent) / 100` cut to its low 16 bits, as the body holds it.
fn threshold(maximum: i32, percent: i64) -> i32 {
    let whole = i64::from(maximum) * percent / 100;
    let [low, high, ..] = whole.to_le_bytes();
    i32::from(u16::from_le_bytes([low, high]))
}

/// The inputs of the low-HP set-item triggers (`fpl` §4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LowHpInputs {
    /// `m_IncreaseHPRegenValue` (`+0x13CC`): the HP the 20 % trigger restores.
    pub hp_regen_value: i32,
    /// `m_iHpRegenSetItem20Skill` (`+0x144C`): the skill of the 20 % trigger.
    pub skill_20: i32,
    /// `m_LastHPUnderPercent20Time` (`+0x1448`): since when HP is under 20 % (Unix s; 0 = not).
    pub under_20_since: i32,
    /// `m_iHpRegenSetItem10Skill` (`+0x1454`): the skill of the 10 % trigger.
    pub skill_10: i32,
    /// `m_LastHPUnderPercent10Time` (`+0x1450`): since when HP is under 10 %.
    pub under_10_since: i32,
    /// `+0xEC8` (no reflected name; meaning fixed by the trigger): the last attempt of the 20 %
    /// trigger.
    pub last_20_attempt: i32,
    /// `+0xECC`: the last attempt of the 10 % trigger.
    pub last_10_attempt: i32,
    /// `m_isBlinking == 4` (`+0xED6`): the spawn protection holds; no trigger runs.
    pub blinking: bool,
}

/// What the low-HP set-item triggers do (`fpl` §4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LowHpOutcome {
    /// `HpChange(u, m_IncreaseHPRegenValue, attacker = u)` of the 20 % trigger.
    pub heal: Option<i32>,
    /// `ExecuteSkill(u, m_iHpRegenSetItem20Skill, target = u)`.
    pub skill_20: Option<i32>,
    /// `ExecuteSkill(u, m_iHpRegenSetItem10Skill, target = u)`.
    pub skill_10: Option<i32>,
    /// The new `+0xEC8`: an attempt of the 20 % trigger was made (whether or not its roll passed).
    pub attempted_20: Option<i32>,
    /// The new `+0xECC`.
    pub attempted_10: Option<i32>,
    /// `m_LastHPUnderPercent20Time` goes back to 0 (the 20 % trigger fired).
    pub clear_under_20: bool,
    /// `m_LastHPUnderPercent10Time` goes back to 0.
    pub clear_under_10: bool,
}

impl LowHpOutcome {
    /// Whether the triggers changed nothing.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The low-HP set-item triggers (`0x145794790`, `fpl` §4.3), called inside the tick: the 20 % block
/// (a roll of `0 ..= 10000` strictly below its chance), then, unless it fired, the 10 % block (a roll
/// at most its chance); a chance of 10000 fires without a draw. Each block's attempt is stamped
/// whether or not its roll passed. Nothing while the spawn protection holds (`m_isBlinking == 4`).
/// The caller has already returned for a dead unit.
pub fn low_hp_triggers(
    inputs: &LowHpInputs,
    now_s: i32,
    stream: &mut FRandomStream,
    settings: &RegenSettings,
) -> LowHpOutcome {
    let mut out = LowHpOutcome::default();
    if inputs.blinking {
        return out;
    }
    let mut fired = false;
    if now_s.wrapping_sub(inputs.last_20_attempt) >= TRIGGER_20_RETRY_S
        && settings.low_hp_20_on
        && (inputs.skill_20 > 0 || inputs.hp_regen_value > 0)
        && inputs.under_20_since > 0
        && now_s.wrapping_sub(inputs.under_20_since) > TRIGGER_UNDER_S
    {
        let chance = settings.low_hp_20_chance;
        if chance == TRIGGER_CERTAIN || stream.rand_range(0, TRIGGER_CERTAIN) < chance {
            if inputs.hp_regen_value > 0 {
                out.heal = Some(inputs.hp_regen_value);
            }
            if inputs.skill_20 > 0 {
                out.skill_20 = Some(inputs.skill_20);
            }
            fired = true;
            out.clear_under_20 = true;
        }
        out.attempted_20 = Some(now_s);
    }
    if now_s.wrapping_sub(inputs.last_10_attempt) >= TRIGGER_10_RETRY_S
        && !fired
        && settings.low_hp_10_on
        && inputs.skill_10 > 0
        && inputs.under_10_since > 0
        && now_s.wrapping_sub(inputs.under_10_since) > TRIGGER_UNDER_S
    {
        let chance = settings.low_hp_10_chance;
        if chance == TRIGGER_CERTAIN || stream.rand_range(0, TRIGGER_CERTAIN) <= chance {
            out.skill_10 = Some(inputs.skill_10);
            out.clear_under_10 = true;
        }
        out.attempted_10 = Some(now_s);
    }
    out
}
