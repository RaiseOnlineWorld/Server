//! What the client's own drop generator reads of the monster drop tables (`GiveNpcHaveItem` thunk
//! 0x14553E2C0, body 0x1457921B0; `docs/phase-3/formulas-progression-loot.md` = `fpl` §5.3, §5.4;
//! K141, K143): the bounds of its native row, the rune layout codes, and the boot error that names a
//! row outside them. The generator itself (the rolls, the lottery, the caps' counters) is Task 30.

use std::fmt;

use ro_protocol::enums::ERuinType;

/// Slots in the client's native `KMONSTERITEMTABLE` row: `iItem[12]`, `sPercent[12]`, `RuinType[12]`
/// (`fpl` §5.3). A drop table holds at most this many slots.
pub const DROP_SLOTS: usize = 12;

/// The largest slot value the client reads as a drop group; a larger value is a direct item
/// (`item <= 1_000_000: group_pick(item)`, `fpl` §5.3).
pub const GROUP_ID_MAXIMUM: i32 = 1_000_000;

/// The scale of a slot's chance: a roll of 1..=10_000 fires the slot when it is at most the chance
/// (`roll = trunc(frac × 10000.0f) + 1`, `fpl` §5.3).
pub const DROP_ROLL_SCALE: u16 = 10_000;

/// The largest amount of a group member the generator gives; a member outside 1..=9999 is skipped
/// (`fpl` §5.3, `group_pick`).
pub const MEMBER_AMOUNT_MAXIMUM: i32 = 9_999;

/// Members of a group that take part in its lottery: the loop runs over indexes 0..=250 (`fpl` §5.3).
pub const GROUP_MEMBER_LIMIT: usize = 251;

/// Cells of a group's lottery; the weights of the members fill them in member order (`fpl` §5.3).
pub const LOTTERY_CELLS: u32 = 10_000;

/// The rune layout of a dropped item: which of its four rune slots open, and how (rune slots
/// 0x14579D730, `(npc, RuinType)`, `fpl` §5.4). The draws use the NPC's stream A (Task 30). An open
/// slot has `SlotType` [`ERuinType::Unlock`] ("open U") or [`ERuinType::Lock`] ("open L").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuneLayout {
    /// No rune slot: code 0 and every code the client does not list.
    None,
    /// `r = RandRange(1, maximum)`: slots 1..=r open with `state` (codes 1, 2, 3 unlocked; 11, 21, 31
    /// locked).
    RandomCount {
        /// The largest number of open slots (2, 3 or 4).
        maximum: u8,
        /// `SlotType` of the open slots.
        state: ERuinType,
    },
    /// The four slots as the code fixes them, slot 1 first: `None` stays closed (codes 5–8, 10, 20,
    /// 30, 40, 12, 22, 32, 51, 52, 53).
    Fixed([Option<ERuinType>; 4]),
    /// Code 41: `r = RandRange(1, 4)`; r = 1 opens all four unlocked; otherwise slot 1 unlocked, slot 2
    /// locked, slot 3 unlocked when r = 2 and locked otherwise, slot 4 unlocked.
    Mixed,
}

const U: Option<ERuinType> = Some(ERuinType::Unlock);
const L: Option<ERuinType> = Some(ERuinType::Lock);

impl RuneLayout {
    /// The layout of a stored `RuinType` code. Total, as the client's switch: an unlisted code gives
    /// no slot. The match is the client's table (`fpl` §5.4), so its arms are the codes themselves.
    pub fn from_code(code: i32) -> Self {
        let random = |maximum, state| Self::RandomCount { maximum, state };
        match code {
            1 => random(2, ERuinType::Unlock),
            2 => random(3, ERuinType::Unlock),
            3 => random(4, ERuinType::Unlock),
            11 => random(2, ERuinType::Lock),
            21 => random(3, ERuinType::Lock),
            31 => random(4, ERuinType::Lock),
            5 => Self::Fixed([U, None, None, None]),
            6 => Self::Fixed([U, U, None, None]),
            7 => Self::Fixed([U, U, U, None]),
            8 => Self::Fixed([U, U, U, U]),
            10 => Self::Fixed([L, None, None, None]),
            20 => Self::Fixed([L, L, None, None]),
            30 => Self::Fixed([L, L, L, None]),
            40 => Self::Fixed([L, L, L, L]),
            12 => Self::Fixed([L, U, U, U]),
            22 => Self::Fixed([L, L, U, U]),
            32 => Self::Fixed([L, L, L, U]),
            51 => Self::Fixed([U, L, L, L]),
            52 => Self::Fixed([U, U, L, L]),
            53 => Self::Fixed([U, U, U, L]),
            41 => Self::Mixed,
            _ => Self::None,
        }
    }

    /// `true` if the item gets at least one open rune slot.
    pub fn opens_slots(self) -> bool {
        self != Self::None
    }
}

/// The row of a monster drop table that stopped the boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropRowKey {
    /// `content.monster_drop_table`, by `npc_id`.
    Monster(i32),
    /// `content.monster_drop_slot`, by `(drop_table_id, slot_number)`.
    Slot {
        /// The drop table.
        drop_table_id: i32,
        /// The slot's position.
        slot_number: i32,
    },
    /// `content.monster_drop_group`, by `drop_group_id`.
    Group(i32),
    /// `content.monster_drop_group_item`, by `(drop_group_id, member_number)`.
    Member {
        /// The group.
        drop_group_id: i32,
        /// The member's position.
        member_number: i32,
    },
}

impl DropRowKey {
    /// The table of the row, in the `content` schema.
    pub fn table(self) -> &'static str {
        match self {
            Self::Monster(_) => "monster_drop_table",
            Self::Slot { .. } => "monster_drop_slot",
            Self::Group(_) => "monster_drop_group",
            Self::Member { .. } => "monster_drop_group_item",
        }
    }
}

impl fmt::Display for DropRowKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Monster(npc) => write!(f, "npc {npc}"),
            Self::Slot {
                drop_table_id,
                slot_number,
            } => write!(f, "drop table {drop_table_id} slot {slot_number}"),
            Self::Group(group) => write!(f, "group {group}"),
            Self::Member {
                drop_group_id,
                member_number,
            } => write!(f, "group {drop_group_id} member {member_number}"),
        }
    }
}

/// Why a monster drop row stops the boot: the client's generator could not hold it (K143).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropRowProblem {
    /// The monster links to another drop table than its own number; the client finds a monster's
    /// table by the monster number alone (`fpl` §5.3, K143).
    LinkedTable(i32),
    /// The slot position lies outside 1..=12, the native row's slots.
    SlotPosition(i32),
    /// The group number lies outside 1..=1,000,000: the client would read a larger value as an item.
    GroupNumber(i32),
    /// The direct item is at most 1,000,000: the client would read it as a group.
    DirectItem(i32),
    /// The chance does not fit the native row's `u16`.
    Rate(i32),
    /// The member amount lies outside 1..=9999: the client skips such a member.
    Amount(i32),
    /// The member's zone condition names no `content.zone_definition` row.
    UnknownZone(i32),
    /// A member condition outside the range or the enum of its column.
    Value {
        /// The column.
        column: &'static str,
        /// The value found.
        value: i64,
    },
}

impl fmt::Display for DropRowProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LinkedTable(table) => write!(
                f,
                "links to drop table {table}; the client finds a monster's drop table by the monster number (K143)"
            ),
            Self::SlotPosition(position) => write!(
                f,
                "slot position {position} is outside 1..={DROP_SLOTS} (the client's row holds {DROP_SLOTS} slots)"
            ),
            Self::GroupNumber(group) => write!(
                f,
                "group {group} is outside 1..={GROUP_ID_MAXIMUM} (the client reads a larger value as an item)"
            ),
            Self::DirectItem(item) => write!(
                f,
                "direct item {item} is at most {GROUP_ID_MAXIMUM} (the client reads it as a group)"
            ),
            Self::Rate(rate) => write!(f, "drop rate {rate} does not fit the client's u16 chance"),
            Self::Amount(amount) => write!(
                f,
                "amount {amount} is outside 1..={MEMBER_AMOUNT_MAXIMUM} (the client skips the member)"
            ),
            Self::UnknownZone(zone) => {
                write!(f, "zone {zone} is not a content.zone_definition row")
            }
            Self::Value { column, value } => write!(f, "{column} {value} is outside its range"),
        }
    }
}

/// A slot's stored position as checked against the native row.
pub(crate) fn slot_position(
    drop_table_id: i32,
    slot_number: i32,
) -> Result<(), crate::ContentError> {
    let fits = usize::try_from(slot_number).is_ok_and(|n| (1..=DROP_SLOTS).contains(&n));
    if fits {
        Ok(())
    } else {
        Err(crate::ContentError::DropRow {
            row: DropRowKey::Slot {
                drop_table_id,
                slot_number,
            },
            problem: DropRowProblem::SlotPosition(slot_number),
        })
    }
}

/// `true` if `group` is a number the client reads as a group.
pub(crate) fn is_group_number(group: i32) -> bool {
    (1..=GROUP_ID_MAXIMUM).contains(&group)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rune_layout_codes_follow_the_client_table() {
        // fpl 5.4, every listed code.
        let random = |maximum, state| RuneLayout::RandomCount { maximum, state };
        let cases = [
            (1, random(2, ERuinType::Unlock)),
            (2, random(3, ERuinType::Unlock)),
            (3, random(4, ERuinType::Unlock)),
            (5, RuneLayout::Fixed([U, None, None, None])),
            (6, RuneLayout::Fixed([U, U, None, None])),
            (7, RuneLayout::Fixed([U, U, U, None])),
            (8, RuneLayout::Fixed([U, U, U, U])),
            (10, RuneLayout::Fixed([L, None, None, None])),
            (20, RuneLayout::Fixed([L, L, None, None])),
            (30, RuneLayout::Fixed([L, L, L, None])),
            (40, RuneLayout::Fixed([L, L, L, L])),
            (11, random(2, ERuinType::Lock)),
            (21, random(3, ERuinType::Lock)),
            (31, random(4, ERuinType::Lock)),
            (12, RuneLayout::Fixed([L, U, U, U])),
            (22, RuneLayout::Fixed([L, L, U, U])),
            (32, RuneLayout::Fixed([L, L, L, U])),
            (41, RuneLayout::Mixed),
            (51, RuneLayout::Fixed([U, L, L, L])),
            (52, RuneLayout::Fixed([U, U, L, L])),
            (53, RuneLayout::Fixed([U, U, U, L])),
        ];
        // vacuum guard: the 21 codes of the client's switch
        assert_eq!(cases.len(), 21);
        for (code, layout) in cases {
            assert_eq!(RuneLayout::from_code(code), layout, "code {code}");
            assert!(layout.opens_slots(), "code {code}");
        }
        // Every other code, 0 included, gives no slot.
        for code in [0, 4, 9, 13, 42, 50, 54, -1, i32::MAX, i32::MIN] {
            assert_eq!(RuneLayout::from_code(code), RuneLayout::None, "code {code}");
        }
        let listed: Vec<i32> = cases.iter().map(|(code, _)| *code).collect();
        let unlisted = (-5..=100)
            .filter(|code| !listed.contains(code))
            .filter(|code| RuneLayout::from_code(*code) != RuneLayout::None)
            .count();
        assert_eq!(unlisted, 0);
        assert!(!RuneLayout::None.opens_slots());
    }

    #[test]
    fn a_slot_position_outside_the_native_row_names_the_slot() {
        assert!(slot_position(1001, 1).is_ok());
        assert!(slot_position(1001, 12).is_ok());
        for bad in [0, 13, -1] {
            match slot_position(1001, bad).unwrap_err() {
                crate::ContentError::DropRow { row, problem } => {
                    assert_eq!(
                        row,
                        DropRowKey::Slot {
                            drop_table_id: 1001,
                            slot_number: bad
                        }
                    );
                    assert_eq!(problem, DropRowProblem::SlotPosition(bad));
                }
                other => panic!("{other}"),
            }
        }
    }

    #[test]
    fn group_numbers_end_at_one_million() {
        assert!(is_group_number(1) && is_group_number(GROUP_ID_MAXIMUM));
        assert!(!is_group_number(0) && !is_group_number(GROUP_ID_MAXIMUM + 1));
    }

    #[test]
    fn a_drop_row_error_names_table_row_and_problem() {
        let e = crate::ContentError::DropRow {
            row: DropRowKey::Monster(1001),
            problem: DropRowProblem::LinkedTable(1002),
        };
        assert_eq!(
            e.to_string(),
            "content.monster_drop_table: npc 1001: links to drop table 1002; the client finds a monster's drop table by the monster number (K143)"
        );
    }
}
