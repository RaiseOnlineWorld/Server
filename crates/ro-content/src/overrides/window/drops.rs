//! The drop page of the game's GM window: a monster's drop table as three lists of twelve.
//!
//! The one `Client_GetItemDropInfoOnServer` of the captures (monster 50036, `docs/phase-3/blockers.md`) holds
//! three lists of [`DROP_SLOTS`]: an empty slot is 0 in all three, a number up to 1,000,000 in the first list
//! names a group, and the chances are parts of 10,000. That is our row by row (`monster_drop_slot.md`).

use ro_protocol::structs::Kmonsteritemtable;

use super::super::edit::{ColumnEdit, EditRefusal};
use super::super::table::RowKey;
use super::super::value::CellValue;

/// The slots of a drop table: the length of the client's native lists.
pub const DROP_SLOTS: usize = 12;

/// One row of `content.monster_drop_slot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropSlot {
    /// `slot_number`, 1 to [`DROP_SLOTS`].
    pub number: i16,
    /// `item_id` or `drop_group_id`: the client's list holds either.
    pub gives: i32,
    /// `drop_rate` of 10,000; `None`: not known, the slot never fires.
    pub rate: Option<i32>,
    /// `rune_type`.
    pub runes: i32,
}

/// The page of the drop table `index`. `None` when a slot number is not one of the client's.
pub fn drop_page(index: i32, slots: &[DropSlot]) -> Option<Kmonsteritemtable> {
    let mut page = Kmonsteritemtable {
        s_index: index,
        i_item: vec![0; DROP_SLOTS],
        s_percent: vec![0; DROP_SLOTS],
        ruin_type: vec![0; DROP_SLOTS],
    };
    for slot in slots {
        let at = usize::try_from(slot.number).ok()?.checked_sub(1)?;
        *page.i_item.get_mut(at)? = slot.gives;
        *page.s_percent.get_mut(at)? = slot.rate.unwrap_or(0);
        *page.ruin_type.get_mut(at)? = slot.runes;
    }
    Some(page)
}

/// The edits of the slots that differ between the page `shown` and the page `wanted`, by the slot's row. What
/// a slot gives is not the window's to change: a server role may write a slot's chance and runes only.
///
/// # Errors
/// [`EditRefusal`]: another table, lists of another length, or another item in a slot.
pub fn drop_edits(
    shown: &Kmonsteritemtable,
    wanted: &Kmonsteritemtable,
) -> Result<Vec<(RowKey, Vec<ColumnEdit>)>, EditRefusal> {
    let refused = |column: &str| EditRefusal::NotEditable {
        column: column.to_owned(),
    };
    if shown.s_index != wanted.s_index {
        return Err(refused("the monster of the table"));
    }
    let lengths = [
        wanted.i_item.len(),
        wanted.s_percent.len(),
        wanted.ruin_type.len(),
    ];
    if lengths != [DROP_SLOTS; 3] {
        return Err(refused("the number of slots"));
    }
    if shown.i_item != wanted.i_item {
        return Err(refused("what a slot gives"));
    }
    let mut edits = Vec::new();
    let rates = shown.s_percent.iter().zip(&wanted.s_percent);
    let runes = shown.ruin_type.iter().zip(&wanted.ruin_type);
    for (number, ((rate, new_rate), (rune, new_rune))) in (1_i32..).zip(rates.zip(runes)) {
        let mut columns = Vec::new();
        if rate != new_rate {
            columns.push(ColumnEdit {
                column: "drop_rate".to_owned(),
                seen: rate_cell(*rate),
                wanted: rate_cell(*new_rate),
            });
        }
        if rune != new_rune {
            columns.push(ColumnEdit {
                column: "rune_type".to_owned(),
                seen: CellValue::Integer(i64::from(*rune)),
                wanted: CellValue::Integer(i64::from(*new_rune)),
            });
        }
        if !columns.is_empty() {
            edits.push((RowKey::two(shown.s_index, number), columns));
        }
    }
    Ok(edits)
}

/// The client's 0 is our NULL: a slot without a chance.
fn rate_cell(rate: i32) -> CellValue {
    if rate == 0 {
        CellValue::Null
    } else {
        CellValue::Integer(i64::from(rate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page of the capture: monster 50036 with a group, an item and another group.
    fn captured() -> Kmonsteritemtable {
        let slot = |number, gives, rate| DropSlot {
            number,
            gives,
            rate: Some(rate),
            runes: 0,
        };
        let slots = [
            slot(1, 3, 300),
            slot(5, 614_200_000, 1_500),
            slot(8, 8_001, 30),
        ];
        drop_page(50_036, &slots).unwrap()
    }

    #[test]
    fn the_page_has_twelve_slots_like_the_official_one() {
        let page = captured();
        assert_eq!(
            page.i_item,
            [3, 0, 0, 0, 614_200_000, 0, 0, 8_001, 0, 0, 0, 0]
        );
        assert_eq!(page.s_percent, [300, 0, 0, 0, 1_500, 0, 0, 30, 0, 0, 0, 0]);
        assert_eq!(page.ruin_type, [0; 12]);
        let beyond = DropSlot {
            number: 13,
            gives: 1,
            rate: None,
            runes: 0,
        };
        assert_eq!(drop_page(1, &[beyond]), None);
        assert_eq!(
            drop_page(
                1,
                &[DropSlot {
                    number: 0,
                    ..beyond
                }]
            ),
            None
        );
    }

    #[test]
    fn a_changed_chance_is_one_edit_of_its_slot() {
        let shown = captured();
        let mut wanted = shown.clone();
        wanted.s_percent[4] = 2_000;
        wanted.s_percent[7] = 0;
        wanted.ruin_type[7] = 5;
        let edits = drop_edits(&shown, &wanted).unwrap();
        assert_eq!(
            edits,
            [
                (
                    RowKey::two(50_036, 5),
                    vec![ColumnEdit {
                        column: "drop_rate".to_owned(),
                        seen: CellValue::Integer(1_500),
                        wanted: CellValue::Integer(2_000),
                    }]
                ),
                (
                    RowKey::two(50_036, 8),
                    vec![
                        ColumnEdit {
                            column: "drop_rate".to_owned(),
                            seen: CellValue::Integer(30),
                            wanted: CellValue::Null,
                        },
                        ColumnEdit {
                            column: "rune_type".to_owned(),
                            seen: CellValue::Integer(0),
                            wanted: CellValue::Integer(5),
                        },
                    ]
                ),
            ]
        );
        assert_eq!(drop_edits(&shown, &shown), Ok(Vec::new()));
    }

    #[test]
    fn another_item_table_or_length_is_refused() {
        let shown = captured();
        let mut item = shown.clone();
        item.i_item[0] = 4;
        let mut other = shown.clone();
        other.s_index = 50_037;
        let mut short = shown.clone();
        short.s_percent.pop();
        for wanted in [item, other, short] {
            let refused = drop_edits(&shown, &wanted);
            assert!(
                matches!(refused, Err(EditRefusal::NotEditable { .. })),
                "{refused:?}"
            );
        }
    }
}
