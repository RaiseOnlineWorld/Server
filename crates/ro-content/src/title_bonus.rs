//! The bonuses of titles and rankings (`content.specific_title_bonus`, its effects and
//! `content.bonus_clamp_limit`; Rise `SPESIFIC_TITLE_BONUS`, `BONUS_CLAMPLIMIT`), as the client's
//! recalc takes them (Phase 4 Task 12): a title is found by its ranking and the place in it
//! (`0x145777FF0`, `0x145778A90`), and each of its values is bounded by its kind's clamp before it is
//! stored (`0x145742A60`).

use std::collections::BTreeMap;

use ro_protocol::enums::{EExternalBonusTypes, EPlayerRankingGroups};

/// One bonus of a title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleBonus {
    /// What it raises.
    pub kind: EExternalBonusTypes,
    /// Percent points when `is_percent`, else an absolute amount.
    pub value: i32,
    /// Whether `value` is a percentage of the raised value.
    pub is_percent: bool,
}

/// The bounds of one bonus kind (`content.bonus_clamp_limit`), each `(lowest, highest)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BonusClamp {
    /// Of an absolute amount.
    pub flat: (i32, i32),
    /// Of a percentage.
    pub percent: (i32, i32),
}

/// The bounds by the number of their kind.
pub(crate) fn clamps_by_kind(
    clamps: impl IntoIterator<Item = (EExternalBonusTypes, BonusClamp)>,
) -> BTreeMap<u8, BonusClamp> {
    clamps
        .into_iter()
        .map(|(kind, clamp)| (u8::from(kind), clamp))
        .collect()
}

/// `bonus` within the bounds of its kind; `None` for a kind without bounds: the client's store
/// (`0x145742A60`) drops it.
pub(crate) fn bounded(bonus: TitleBonus, clamps: &BTreeMap<u8, BonusClamp>) -> Option<TitleBonus> {
    let clamp = clamps.get(&u8::from(bonus.kind))?;
    let (lowest, highest) = if bonus.is_percent {
        clamp.percent
    } else {
        clamp.flat
    };
    Some(TitleBonus {
        value: bonus.value.min(highest).max(lowest),
        ..bonus
    })
}

/// The titles' bonuses by ranking and grade.
#[derive(Debug, Clone, Default)]
pub struct TitleBonusTable {
    titles: BTreeMap<(u8, i32), Vec<TitleBonus>>,
}

impl TitleBonusTable {
    /// The table of `titles` (ranking, place, bonus) bounded by `clamps`. A bonus of a kind without a
    /// clamp row is dropped: the body stores nothing then (`0x145742A60`).
    pub fn new(
        titles: impl IntoIterator<Item = (EPlayerRankingGroups, i32, TitleBonus)>,
        clamps: impl IntoIterator<Item = (EExternalBonusTypes, BonusClamp)>,
    ) -> Self {
        let clamps = clamps_by_kind(clamps);
        let mut table = Self::default();
        for (ranking, place, bonus) in titles {
            let held = table.titles.entry((u8::from(ranking), place)).or_default();
            held.extend(bounded(bonus, &clamps));
        }
        table
    }

    /// The bonuses of the title of grade `place` in `ranking` (1 = best); empty without such a title. The
    /// grades of the two battle-point rankings are Legend, Champion, Epic, Master and Rookie, not the places
    /// 1 to 50; those of the clan ranking are the places 1 to 5.
    pub fn title(&self, ranking: EPlayerRankingGroups, place: i32) -> &[TitleBonus] {
        self.titles
            .get(&(u8::from(ranking), place))
            .map_or(&[], Vec::as_slice)
    }

    /// Number of titles.
    pub fn len(&self) -> usize {
        self.titles.len()
    }

    /// `true` if no title is loaded.
    pub fn is_empty(&self) -> bool {
        self.titles.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_titles_values_are_bounded_by_their_kinds_clamp() {
        let bonus = |kind, value, is_percent| TitleBonus {
            kind,
            value,
            is_percent,
        };
        let clamp = BonusClamp {
            flat: (-20, 100),
            percent: (0, 5),
        };
        let table = TitleBonusTable::new(
            [
                bonus(EExternalBonusTypes::MaxHpBonus, 200, false),
                bonus(EExternalBonusTypes::PhysicalAttack, 9, true),
                bonus(EExternalBonusTypes::PhysicalDef, -50, false),
                bonus(EExternalBonusTypes::MaxMpBonus, 10, false),
            ]
            .map(|b| (EPlayerRankingGroups::PrimaryBpRanking, 1, b)),
            [
                (EExternalBonusTypes::MaxHpBonus, clamp),
                (EExternalBonusTypes::PhysicalAttack, clamp),
                (EExternalBonusTypes::PhysicalDef, clamp),
            ],
        );
        assert_eq!(
            table.title(EPlayerRankingGroups::PrimaryBpRanking, 1),
            [
                bonus(EExternalBonusTypes::MaxHpBonus, 100, false),
                bonus(EExternalBonusTypes::PhysicalAttack, 5, true),
                bonus(EExternalBonusTypes::PhysicalDef, -20, false),
            ],
            "the kind without a clamp row is dropped"
        );
        assert!(
            table
                .title(EPlayerRankingGroups::PrimaryBpRanking, 2)
                .is_empty()
        );
        assert!(
            table
                .title(EPlayerRankingGroups::SecondaryBpRanking, 1)
                .is_empty()
        );
    }
}
