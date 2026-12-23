//! The awake levels as the awakening reads them (Phase 4 Task 27, G-P4-70): `content.awake_level`,
//! `content.awake_level_required_item` and `content.awake_level_bonus`, the three tables of the
//! client's `DT_PlayerAwakening` (`docs/data/tables/awake_level*.md`).
//!
//! - **The highest level** the client is told (`Client_CanAwakeLevelcHange.MaxAwakeLevel`) is the
//!   highest active row (`docs/phase-4/re-item-services.md` B6, A7: rows 1 … 10 are active in the
//!   build, the live table agrees).
//! - **The bonus row** is the client's lookup `0x1455C5AF0`: a row counts only when it is active and its
//!   `BonusData` (the list of every class) is not empty (`formulas-progression-loot.md`, "Awake-level
//!   bonuses 0x145777DA0").
//! - The experience maximum of an awake level stays in [`crate::LevelTable`] (`InitMaxExpValue`).

use std::collections::BTreeMap;

use ro_protocol::enums::ERuinType;
use ro_util::ItemId;

/// The list of `CharacterAwakeData` a bonus row comes from (`content.awake_level_bonus.bonus_list`,
/// the Rise struct member).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AwakeBonusList {
    /// `BonusData`: every class.
    Every,
    /// `WarriorBonusData`.
    Warrior,
    /// `RogueBonusData`.
    Rogue,
    /// `MageBonusData`.
    Mage,
    /// `PriestBonusData`.
    Priest,
}

impl AwakeBonusList {
    /// Parses the stored struct member path.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "CharacterAwakeData.BonusData" => Some(Self::Every),
            "CharacterAwakeData.WarriorBonusData" => Some(Self::Warrior),
            "CharacterAwakeData.RogueBonusData" => Some(Self::Rogue),
            "CharacterAwakeData.MageBonusData" => Some(Self::Mage),
            "CharacterAwakeData.PriestBonusData" => Some(Self::Priest),
            _ => None,
        }
    }

    /// The class list of the client's base class index (`0x1457C6940`: 0 … 3 = warrior … priest);
    /// `None` for any other index (no class list).
    pub fn of_base_class(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Warrior),
            1 => Some(Self::Rogue),
            2 => Some(Self::Mage),
            3 => Some(Self::Priest),
            _ => None,
        }
    }
}

/// One `BonusKeyValue` of a row: the rune-line kind and its amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AwakeBonus {
    /// `BonusType`.
    pub kind: ERuinType,
    /// `BonusValue`.
    pub value: i32,
}

/// One entry of `RequiredItemList`: an item (or a pseudo item naming a character value) and its
/// amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AwakeRequirement {
    /// `ItemNum`.
    pub item: ItemId,
    /// `Amount`.
    pub amount: i64,
}

/// One awake level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwakeRow {
    /// `MainCharacterLevel`: the character level the row belongs to (85 in every row).
    pub main_character_level: i32,
    /// `IsActive`.
    pub is_active: bool,
    /// `RequiredItemList`, in its order.
    pub required: Vec<AwakeRequirement>,
    /// The bonus lists, each in its order.
    pub bonuses: BTreeMap<AwakeBonusList, Vec<AwakeBonus>>,
}

impl AwakeRow {
    /// The bonuses of `list`, in their order; empty when the row has none.
    pub fn bonuses(&self, list: AwakeBonusList) -> &[AwakeBonus] {
        self.bonuses.get(&list).map_or(&[], Vec::as_slice)
    }
}

/// The awake levels by level (1 … 30 in the build).
#[derive(Debug, Default, Clone)]
pub struct AwakeTable {
    rows: BTreeMap<i32, AwakeRow>,
}

impl AwakeTable {
    /// The table of `rows` (awake level, row).
    pub fn new(rows: impl IntoIterator<Item = (i32, AwakeRow)>) -> Self {
        Self {
            rows: rows.into_iter().collect(),
        }
    }

    /// The row of awake level `level`.
    pub fn row(&self, level: i32) -> Option<&AwakeRow> {
        self.rows.get(&level)
    }

    /// The highest active awake level; 0 when no row is active.
    pub fn max_active_level(&self) -> i32 {
        self.rows
            .iter()
            .rev()
            .find(|(_, row)| row.is_active)
            .map_or(0, |(level, _)| *level)
    }

    /// The row whose bonuses a character of awake level `level` gets (`0x1455C5AF0`): active, with a
    /// `BonusData` that is not empty.
    pub fn bonus_row(&self, level: i32) -> Option<&AwakeRow> {
        self.row(level)
            .filter(|row| row.is_active && !row.bonuses(AwakeBonusList::Every).is_empty())
    }

    /// Number of rows.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// `true` if no row is loaded.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(is_active: bool, every: &[(ERuinType, i32)]) -> AwakeRow {
        let mut bonuses = BTreeMap::new();
        if !every.is_empty() {
            bonuses.insert(
                AwakeBonusList::Every,
                every
                    .iter()
                    .map(|&(kind, value)| AwakeBonus { kind, value })
                    .collect(),
            );
        }
        AwakeRow {
            main_character_level: 85,
            is_active,
            required: Vec::new(),
            bonuses,
        }
    }

    #[test]
    fn the_highest_level_is_the_highest_active_row() {
        let bonus = [(ERuinType::Acbonus, 5)];
        let table = AwakeTable::new([
            (1, row(true, &bonus)),
            (2, row(true, &bonus)),
            (3, row(false, &bonus)),
        ]);
        assert_eq!(table.len(), 3, "vacuum guard");
        assert_eq!(table.max_active_level(), 2);
        assert_eq!(AwakeTable::default().max_active_level(), 0);
    }

    #[test]
    fn a_bonus_row_needs_the_active_flag_and_a_list_of_every_class() {
        let bonus = [(ERuinType::Acbonus, 5)];
        let table = AwakeTable::new([
            (1, row(true, &bonus)),
            (2, row(false, &bonus)),
            (3, row(true, &[])),
        ]);
        assert!(table.bonus_row(1).is_some());
        assert!(table.bonus_row(2).is_none(), "inactive");
        assert!(table.bonus_row(3).is_none(), "no BonusData");
        assert!(table.bonus_row(4).is_none(), "no row");
    }

    #[test]
    fn the_class_lists_follow_the_base_class_index() {
        assert_eq!(
            (0..5)
                .map(AwakeBonusList::of_base_class)
                .collect::<Vec<_>>(),
            [
                Some(AwakeBonusList::Warrior),
                Some(AwakeBonusList::Rogue),
                Some(AwakeBonusList::Mage),
                Some(AwakeBonusList::Priest),
                None
            ]
        );
        assert_eq!(
            AwakeBonusList::parse("CharacterAwakeData.MageBonusData"),
            Some(AwakeBonusList::Mage)
        );
        assert_eq!(AwakeBonusList::parse("BonusData"), None);
    }
}
