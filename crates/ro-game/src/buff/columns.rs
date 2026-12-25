//! One buff type, one row of a table (plan Phase 3 Task 28, Phase 4 Task 38c; `magst` §3.4; HDKO
//! `ME:625-910`): a type-4 row applies only the columns its `BuffType` names, because a column changes its
//! meaning with the buff type (`magic_type_4.md` 4.2). The table [`super::kinds`] says for every buff type
//! which column goes in which form into which input, and what makes the entry a debuff. A buff type
//! without a row applies nothing and is a register line (R-PROTO-1), never "all columns".
//!
//! For the types Rise shares with KO by number and meaning, HDKO's column choice is the starting
//! point, `guessed (HDKO)`; where the official session 2026-12-12 showed the effect on the displayed
//! values (`official-session-mining.md` §5), the input is the observed one: STR on the skill bonus
//! (7), the attack percent on `OPEN(+0x14DC)` (4), the flat defence on `m_BonusDefance` (2), the
//! maximum HP flat (1), `Undying`'s percent on `m_sACPercentSecondary` (176). The types from 165 up carry
//! Rise's own meanings: their columns are read from the descriptions that name the number (`guessed`,
//! register section "Phase 4 Task 38c"). The five `special_<class>_amount` columns are Rise-only and
//! not read.

use ro_content::MagicType4;

use super::kinds::{Feed, Form, KINDS, Kind, Nature, PERCENT_NEUTRAL};
use super::{AppliedAmounts, BuffType};

/// The columns a buff type applies: its row of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnSet(&'static Kind);

/// The columns of `kind`; `None` for a buff type of an open meaning or an unknown one (it applies nothing;
/// registered).
pub fn columns(kind: BuffType) -> Option<ColumnSet> {
    KINDS.iter().find(|row| row.kind == kind).map(ColumnSet)
}

/// Whether a buff of `kind` changes anything on this server: something reads its columns or its entry. An
/// item whose buff changes nothing is not used up (K222, [`crate::magic::cast::leg_not_built`]).
pub fn has_effect(kind: BuffType) -> bool {
    columns(kind).is_some_and(|set| !set.0.feeds.is_empty())
}

/// Whether `row` is a debuff: its kind's nature in the table. A debuff of an active kind refreshes it; a buff
/// of an active kind is refused. A type without a column set is a debuff only when it is on the list of
/// harmful kinds ([`BuffType::is_harmful`]), so that a player can cancel its own food or shield and a second
/// one is refused as every buff is.
pub fn is_debuff(row: &MagicType4) -> bool {
    match columns(BuffType(row.buff_type)) {
        Some(ColumnSet(kind)) => match kind.nature {
            Nature::Buff => false,
            Nature::Debuff => true,
            Nature::Sign => kind
                .feeds
                .iter()
                .map(|Feed(column, form, _)| form.signed(column.of(row)))
                .find(|amount| *amount != 0)
                .is_some_and(|amount| amount < 0),
        },
        None => BuffType(row.buff_type).is_harmful(),
    }
}

/// What the stats of the victim are before the buff (read after a replaced debuff is gone, `magst`
/// §3.4: HDKO's re-applied curse got weaker each time when it was the other way round).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unbuffed {
    /// The maximum HP without any buff's maximum HP amount.
    pub max_health: i32,
}

/// The amounts `row` writes through `set` on a victim of `base` (module documentation). Every
/// product is computed in `i64` and saturated into the input (R-RUST-3).
pub fn amounts(set: ColumnSet, row: &MagicType4, base: Unbuffed) -> AppliedAmounts {
    let mut a = AppliedAmounts::default();
    for Feed(column, form, input) in set.0.feeds {
        let number = form.signed(column.of(row));
        let amount = if *form == Form::PercentOfHealth {
            percent_of(number, base.max_health)
        } else {
            number
        };
        if let Some(slot) = input.slot(&mut a) {
            *slot = slot.saturating_add(amount);
        }
    }
    // K269 (1): the rows whose text wins over their column.
    if let Some(percent) = super::profession::text_percent(row.magic_id) {
        a.profession_percent = percent;
    }
    a
}

/// `percent × value / 100`, truncated toward zero, saturated into `i32` (2369's
/// `(column − 100) × live / 100`, `ME:629-631`).
fn percent_of(percent: i32, value: i32) -> i32 {
    let product = i64::from(percent) * i64::from(value) / i64::from(PERCENT_NEUTRAL);
    i32::try_from(product).unwrap_or(if product < 0 { i32::MIN } else { i32::MAX })
}
