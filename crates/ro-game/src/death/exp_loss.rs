//! The experience a player loses at a death (K142; plan formula amendment F9).
//!
//! The client holds no death-penalty body: `ExpLoseMMOObjectNative` is the crafting loss and
//! `Regene` is a stub (`formulas-progression-loot.md` §2, `formulas-blueprint-magic.md`). The rule is
//! the user's decision K142 over the one observed death (official session 2026-12-12: a Priest of
//! level 82 without a premium lost 221,315,968 = 4.00 % of 5,532,899,200):
//!
//! `loss = base − base × experience_restore_percent / 100`, `base = maximum_experience[level] ×
//! DeathExpLossPercent / 100`
//!
//! - The base rate is the key `DeathExpLossPercent` (4, `observed`), never a literal.
//! - `maximum_experience[level]` is the maximum the player holds (`m_iMaxExp`, `InitMaxExpValue`,
//!   [`ro_content::LevelTable::maximum_experience`]): `content.level_exp`, or `content.awake_level`
//!   at the highest level with an awake level.
//! - The premium term reads `content.premium_type.experience_restore_percent` (50, 80 or 90; 0
//!   without a premium). Observed once: the official death of 2026-12-22 at level 57 (maximum
//!   53,177,947) with a premium of 80 took 425,424. The caller passes the value of the player's active
//!   premium (Phase 4 Task 14).
//!
//! **Guessed, each with a register line** (`docs/phase-3/guessed-values.md`): the arithmetic order
//! (both divisions truncate toward zero and the restored part is subtracted: 2,127,117 − 1,701,693 =
//! 425,424). The recorded number rules out truncating the lost part (425,423) but not one rounding at
//! the end (425,423.6), so it pins the result, not the order; HDKO F15's two exceptions (none below
//! [`LOSS_FROM_LEVEL`], none for a kill by a player; KO 2369 `OnDeathKilledNpc` /
//! `ExpChange:19-21`); the loss never takes the counter below 0 and never a level ([`bounded`]: no
//! level loss is observed).

use ro_content::{MechanicSettings, PercentKey};
use ro_util::Exp;

/// The lowest level that loses experience at a death (levels 1–5 lose nothing). Source: HDKO F15
/// (`hdko/docs/server/DeathSystem.md`, after KO 2369's `ExpChange` gate `GetLevel() < 6 && iExp <
/// 0 → return`). Status: `guessed (HDKO)`; registered in `docs/phase-3/guessed-values.md`, and an
/// official death below level 6 confirms or replaces it. A named constant, not a mechanic key, by
/// the user's decision K154.
pub const LOSS_FROM_LEVEL: u8 = 6;

/// A whole quantity in percent.
const WHOLE_PERCENT: i128 = 100;

/// The experience a death at `level` takes (K142), before [`bounded`]: `max_exp` is the level's
/// maximum the player holds, `restore_percent` its premium's `experience_restore_percent` (0 without
/// one; above 100 counts as 100), `killed_by_player` whether another player dealt the killing blow.
/// The arithmetic is exact: an `i128` intermediate holds every product of an `i64` maximum and a
/// percent, so the result is the one the module documentation names, never a wrapped value.
pub fn loss(
    level: u8,
    max_exp: Exp,
    restore_percent: u16,
    killed_by_player: bool,
    settings: &MechanicSettings,
) -> Exp {
    if killed_by_player || level < LOSS_FROM_LEVEL {
        return Exp(0);
    }
    let rate = i128::from(settings.percent(PercentKey::DeathExpLossPercent));
    let restore = i128::from(restore_percent).min(WHOLE_PERCENT);
    let base = i128::from(max_exp.0.max(0)).saturating_mul(rate) / WHOLE_PERCENT;
    let restored = base.saturating_mul(restore) / WHOLE_PERCENT;
    let after_premium = base.saturating_sub(restored);
    // The rate is at most 100 by the key's range and the restored part at most the base (restore ≤
    // 100): the result is between 0 and the maximum, an i64.
    Exp(i64::try_from(after_premium).unwrap_or(max_exp.0.max(0)))
}

/// The part of `loss` the player can lose holding `current` experience: never below 0, never a
/// level (guessed: no level loss is observed).
pub fn bounded(loss: Exp, current: Exp) -> Exp {
    Exp(loss.0.clamp(0, current.0.max(0)))
}
