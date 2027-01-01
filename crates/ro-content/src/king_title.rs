//! The titles a king gives (`content.king_title`, `content.king_title_bonus`; Phase 7 Task 26): 16 places
//! per nation, in the order of the client's holder list (`KingTitleOwnerInfo`, RE 7-05).
//!
//! The first 15 are the client's `EExternalTitleTag`. The last, Foolish, has no tag: the client shows its
//! holder in that list only and knows no bonus for it.
//!
//! **What a title gives** is not in the client: the official king guide F 18550 (2023-09-26) names it, and
//! content/1005 seeds its bonuses and conditions (WP-2.1); an operator's own rows replace them. Foolish's
//! penalties count on the server only, as its holder has no tag. The values are bounded like every external bonus
//! ([`crate::title_bonus`]). Four kinds are no number but a privilege ([`KingTitle::grants`]).

use std::collections::BTreeMap;

use ro_protocol::enums::{ClassType, ECharacterGender, EExternalBonusTypes, EExternalTitleTag};

use crate::title_bonus::{BonusClamp, TitleBonus, bounded, clamps_by_kind};

/// The number of a title, 1 to 16.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KingTitleId(u8);

impl KingTitleId {
    /// The king's own.
    pub const KING: Self = Self(1);
    /// The one without a tag.
    pub const FOOLISH: Self = Self(16);
    /// How many there are.
    pub const COUNT: usize = 16;

    /// The title `number`; `None` outside 1 to 16.
    pub const fn new(number: u8) -> Option<Self> {
        if number >= Self::KING.0 && number <= Self::FOOLISH.0 {
            Some(Self(number))
        } else {
            None
        }
    }

    /// The stored number.
    pub fn from_stored(number: i16) -> Option<Self> {
        u8::try_from(number).ok().and_then(Self::new)
    }

    /// Its number.
    pub const fn get(self) -> u8 {
        self.0
    }

    /// Every title, in the order of the list.
    pub fn all() -> impl Iterator<Item = Self> {
        (Self::KING.0..=Self::FOOLISH.0).map(Self)
    }

    /// The client's tag; `None` for Foolish.
    pub fn tag(self) -> Option<EExternalTitleTag> {
        if self == Self::FOOLISH {
            None
        } else {
            EExternalTitleTag::try_from(self.0).ok()
        }
    }
}

/// `content.king_title` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KingTitleRow {
    /// `title_id`.
    pub title: i16,
    /// The operator's name of the title, for logs.
    pub name: String,
    /// `ClassType`, 1 to 4.
    pub required_class: Option<i16>,
    /// `ECharacterGender`, 1 or 2.
    pub required_gender: Option<i16>,
}

/// What is wrong with a row of the king's titles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum KingTitleProblem {
    /// No title of this number.
    #[error("a title is 1 to 16")]
    Number,
    /// The class is none of the four lines.
    #[error("required_class {0} is no class line (1 to 4)")]
    Class(i16),
    /// The gender is neither of the two.
    #[error("required_gender {0} is neither 1 nor 2")]
    Gender(i16),
}

/// A title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KingTitle {
    /// Its name, for logs.
    pub name: String,
    /// Only a character of this class line may hold it.
    pub required_class: Option<ClassType>,
    /// Only a character of this gender may hold it.
    pub required_gender: Option<ECharacterGender>,
    /// The numbers it gives, bounded.
    pub bonuses: Vec<TitleBonus>,
    /// The kinds that are no number.
    privileges: Vec<EExternalBonusTypes>,
}

impl KingTitle {
    /// Whether the title gives the privilege `kind`: no auction tax (`FreeAhTax`), no merchant tax
    /// (`FreeMerchantTax`), a free lucky draw ticket (`LuckyTicketBonus`). `FreeAllTax` includes both taxes.
    pub fn grants(&self, kind: EExternalBonusTypes) -> bool {
        use EExternalBonusTypes as Kind;
        self.privileges.contains(&kind)
            || (matches!(kind, Kind::FreeAhTax | Kind::FreeMerchantTax)
                && self.privileges.contains(&Kind::FreeAllTax))
    }
}

/// Whether `kind` is a privilege, not a number. The client's own bounds agree: the taxes go from 0 to 1 and
/// the ticket from 0 to 0 (`BONUS_CLAMPLIMIT`).
const fn is_privilege(kind: EExternalBonusTypes) -> bool {
    use EExternalBonusTypes as Kind;
    matches!(
        kind,
        Kind::FreeAhTax | Kind::FreeMerchantTax | Kind::FreeAllTax | Kind::LuckyTicketBonus
    )
}

/// The titles by number.
#[derive(Debug, Clone, Default)]
pub struct KingTitleTable {
    titles: BTreeMap<KingTitleId, KingTitle>,
}

impl KingTitleTable {
    /// Checks the rows. A bonus of a kind without a clamp row is dropped, as in the client's store; a
    /// bonus of a title without a row cannot be stored (foreign key) and is refused here.
    ///
    /// # Errors
    /// The number of the wrong row and its problem.
    pub fn new(
        rows: impl IntoIterator<Item = KingTitleRow>,
        bonuses: impl IntoIterator<Item = (i16, TitleBonus)>,
        clamps: impl IntoIterator<Item = (EExternalBonusTypes, BonusClamp)>,
    ) -> Result<Self, (i16, KingTitleProblem)> {
        let clamps = clamps_by_kind(clamps);
        let mut titles = BTreeMap::new();
        for row in rows {
            let id =
                KingTitleId::from_stored(row.title).ok_or((row.title, KingTitleProblem::Number))?;
            let required_class = row
                .required_class
                .map(|class| {
                    u8::try_from(class)
                        .ok()
                        .filter(|class| (1..=4).contains(class))
                        .and_then(|class| ClassType::try_from(class).ok())
                        .ok_or((row.title, KingTitleProblem::Class(class)))
                })
                .transpose()?;
            let required_gender = row
                .required_gender
                .map(|gender| {
                    u8::try_from(gender)
                        .ok()
                        .and_then(|gender| ECharacterGender::try_from(gender).ok())
                        .filter(|gender| *gender != ECharacterGender::None)
                        .ok_or((row.title, KingTitleProblem::Gender(gender)))
                })
                .transpose()?;
            titles.insert(
                id,
                KingTitle {
                    name: row.name,
                    required_class,
                    required_gender,
                    bonuses: Vec::new(),
                    privileges: Vec::new(),
                },
            );
        }
        for (number, bonus) in bonuses {
            let title = KingTitleId::from_stored(number)
                .and_then(|id| titles.get_mut(&id))
                .ok_or((number, KingTitleProblem::Number))?;
            if is_privilege(bonus.kind) {
                if bonus.value > 0 {
                    title.privileges.push(bonus.kind);
                }
            } else {
                title.bonuses.extend(bounded(bonus, &clamps));
            }
        }
        Ok(Self { titles })
    }

    /// The title `id`; `None` when it has no row: nobody can be given it.
    pub fn title(&self, id: KingTitleId) -> Option<&KingTitle> {
        self.titles.get(&id)
    }

    /// How many titles have a row.
    pub fn len(&self) -> usize {
        self.titles.len()
    }

    /// `true` without any title.
    pub fn is_empty(&self) -> bool {
        self.titles.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EExternalBonusTypes as Kind;

    fn row(title: i16) -> KingTitleRow {
        KingTitleRow {
            title,
            name: format!("title {title}"),
            required_class: None,
            required_gender: None,
        }
    }

    fn bonus(kind: Kind, value: i32, is_percent: bool) -> TitleBonus {
        TitleBonus {
            kind,
            value,
            is_percent,
        }
    }

    #[test]
    fn foolish_is_held_without_a_tag() {
        let tags: Vec<Option<u8>> = KingTitleId::all()
            .map(|id| id.tag().map(u8::from))
            .collect();
        assert_eq!(tags.len(), KingTitleId::COUNT);
        let expected: Vec<Option<u8>> = (1..=15).map(Some).chain([None]).collect();
        assert_eq!(tags, expected);
        assert_eq!(KingTitleId::new(16), Some(KingTitleId::FOOLISH));
        for number in [i16::MIN, -1, 0, 17, 256, 257] {
            assert_eq!(KingTitleId::from_stored(number), None, "{number}");
        }
    }

    #[test]
    fn wrong_rows_are_refused() {
        let new = |row: KingTitleRow| KingTitleTable::new([row], [], []).err();
        assert_eq!(new(row(17)), Some((17, KingTitleProblem::Number)));
        for class in [0, 5, -1] {
            let wrong = KingTitleRow {
                required_class: Some(class),
                ..row(5)
            };
            assert_eq!(new(wrong), Some((5, KingTitleProblem::Class(class))));
        }
        for gender in [0, 3, -1] {
            let wrong = KingTitleRow {
                required_gender: Some(gender),
                ..row(2)
            };
            assert_eq!(new(wrong), Some((2, KingTitleProblem::Gender(gender))));
        }
        let orphan = KingTitleTable::new([row(1)], [(2, bonus(Kind::MaxHpBonus, 1, false))], []);
        assert_eq!(orphan.err(), Some((2, KingTitleProblem::Number)));
    }

    #[test]
    fn numbers_are_bounded_and_privileges_are_not_numbers() {
        let clamp = |flat, percent| BonusClamp { flat, percent };
        let table = KingTitleTable::new(
            [row(3), row(4)],
            [
                (3, bonus(Kind::MaxHpBonus, 900, false)),
                (3, bonus(Kind::MonsterXp, 7, true)),
                (3, bonus(Kind::PhysicalDef, 7, false)),
                (3, bonus(Kind::LuckyTicketBonus, 1, false)),
                (3, bonus(Kind::FreeAhTax, 0, false)),
                (4, bonus(Kind::FreeAllTax, 1, false)),
            ],
            [
                (Kind::MaxHpBonus, clamp((-300, 300), (-50, 50))),
                (Kind::MonsterXp, clamp((0, 0), (-10, 100))),
                (Kind::LuckyTicketBonus, clamp((0, 0), (0, 0))),
            ],
        )
        .unwrap_or_default();
        let title = |number| {
            KingTitleId::new(number)
                .and_then(|id| table.title(id))
                .cloned()
        };
        let third = title(3).map(|t| {
            let kinds = [Kind::LuckyTicketBonus, Kind::FreeAhTax, Kind::MaxHpBonus];
            (t.bonuses.clone(), kinds.map(|kind| t.grants(kind)))
        });
        assert_eq!(
            third,
            Some((
                vec![
                    bonus(Kind::MaxHpBonus, 300, false),
                    bonus(Kind::MonsterXp, 7, true),
                ],
                [true, false, false]
            )),
            "physical defence has no bounds and is dropped"
        );
        let kinds = [
            Kind::FreeAhTax,
            Kind::FreeMerchantTax,
            Kind::LuckyTicketBonus,
        ];
        assert_eq!(
            title(4).map(|t| kinds.map(|kind| t.grants(kind))),
            Some([true, true, false])
        );
    }
}
