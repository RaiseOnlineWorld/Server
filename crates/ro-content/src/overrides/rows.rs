//! Adding and removing a row of the operator's own drop tables (Phase 8 Task 22b, P9-289; K51): a new slot of a
//! monster's drop table, a new member of a drop group, and each of them taken away again.
//!
//! **The history keeps the whole row.** One line of `game.content_edit` per added, removed or put back row, with
//! the column [`WHOLE_ROW`]: the row before (`old_value`; SQL NULL = there was none) and after (`new_value`;
//! SQL NULL = there is none), each as `to_jsonb` of the row gives it. So an undo puts back exactly the row that
//! was there, its conditions, measurement and all, and a row added once and changed later is taken back only
//! together with the later changes.
//!
//! **What a new row is not given** stays as the table's defaults: a member's ten conditions (none), the
//! measurement of a slot (none: a GM's row is a decision, K239). What already exists (the drop table, the group,
//! the item) is looked at by the caller before the plan (`store::missing_reference`); everything else is
//! the full load's to judge, as with every edit.

use std::collections::{BTreeMap, BTreeSet};

use ro_util::AccountId;
use serde_json::Value;

use super::edit::{EditId, EditPlan, EditRefusal, Editor, check_reason};
use super::table::{Cell, EditTable, RowKey};
use super::undo::{KeptBecause, KeptCell, StoredEdit, UndoFilter};
use super::value::{CellValue, ValueProblem};

/// The column name of a history line that is about a whole row.
pub const WHOLE_ROW: &str = "*";

/// A row a GM adds.
#[derive(Debug, Clone, PartialEq)]
pub struct NewRow {
    /// The table: one whose [`EditTable::adds_rows`].
    pub table: EditTable,
    /// Its key.
    pub row: RowKey,
    /// One value for each of [`EditTable::new_row_columns`], in their order.
    pub values: Vec<(&'static str, CellValue)>,
}

/// A row after a [`RowChange`].
#[derive(Debug, Clone, PartialEq)]
pub enum RowAfter {
    /// A new row: its key and these columns; the others take the table's defaults.
    New(Vec<(&'static str, CellValue)>),
    /// A row as the history holds it, put back whole.
    Whole(Value),
}

/// A row that comes, goes or is put back. Written on the condition that `old` still stands, exactly.
#[derive(Debug, Clone, PartialEq)]
pub struct RowChange {
    /// The table.
    pub table: EditTable,
    /// The row.
    pub row: RowKey,
    /// The whole row before, as `to_jsonb` gives it; `None`: there is none.
    pub old: Option<Value>,
    /// The row after; `None`: it is removed.
    pub new: Option<RowAfter>,
    /// The edit this one takes back.
    pub reverts: Option<EditId>,
}

/// A history line about a whole row ([`WHOLE_ROW`]).
#[derive(Debug, Clone, PartialEq)]
pub struct StoredRowEdit {
    /// `content_edit_id`.
    pub id: EditId,
    /// Who made it.
    pub account: AccountId,
    /// When, Unix milliseconds.
    pub at_ms: i64,
    /// The table.
    pub table: EditTable,
    /// The row.
    pub row: RowKey,
    /// The whole row before; `None`: there was none.
    pub old: Option<Value>,
    /// The whole row after; `None`: there was none.
    pub new: Option<Value>,
}

/// The columns of `table` that only a measurement writes ([`EditTable::measured_with`]).
fn measurement(table: EditTable) -> BTreeSet<&'static str> {
    table
        .columns()
        .iter()
        .flat_map(|column| table.measured_with(column.name))
        .copied()
        .collect()
}

/// Whether two states of a row of `table` are the same but for their measurement: a changed chance empties
/// it ([`EditTable::measured_with`]), and an undo does not bring it back.
pub fn same_row(table: EditTable, a: Option<&Value>, b: Option<&Value>) -> bool {
    let measured = measurement(table);
    let without = |row: Option<&Value>| {
        row.map(|row| match row {
            Value::Object(columns) => {
                let mut columns = columns.clone();
                columns.retain(|name, _| !measured.contains(name.as_str()));
                Value::Object(columns)
            }
            other => other.clone(),
        })
    };
    without(a) == without(b)
}

fn out_of_range(column: &'static str) -> EditRefusal {
    EditRefusal::Value {
        column,
        problem: ValueProblem::OutOfRange,
    }
}

fn whole_row_refused() -> EditRefusal {
    EditRefusal::NotEditable {
        column: WHOLE_ROW.to_owned(),
    }
}

/// Plans the new row `new`. `current` is the row of its key as it stands.
///
/// # Errors
/// [`EditRefusal`]: no reason; a table without new rows; a key or a value out of its bounds; a slot that gives
/// both or neither; a row that is there already.
pub fn plan_add(
    editor: Editor,
    new: &NewRow,
    current: Option<&Value>,
) -> Result<EditPlan, EditRefusal> {
    check_reason(&editor.reason)?;
    let table = new.table;
    let columns = table.new_row_columns();
    if columns.is_empty() {
        return Err(whole_row_refused());
    }
    let parts = [Some(new.row.first), new.row.second];
    for ((name, (minimum, maximum)), part) in table
        .key_columns()
        .iter()
        .zip(table.new_key_bounds())
        .zip(parts)
    {
        let inside = part.is_some_and(|n| (minimum..=maximum).contains(&i64::from(n)));
        if !inside {
            return Err(out_of_range(name));
        }
    }
    if new.values.len() != columns.len() {
        return Err(whole_row_refused());
    }
    for (column, (name, value)) in columns.iter().zip(&new.values) {
        if column.name != *name {
            return Err(EditRefusal::NotEditable {
                column: (*name).to_owned(),
            });
        }
        column.check(*value).map_err(|problem| EditRefusal::Value {
            column: column.name,
            problem,
        })?;
    }
    if table == EditTable::MonsterDropSlot {
        let gives = new
            .values
            .iter()
            .filter(|(name, value)| {
                matches!(*name, "item_id" | "drop_group_id") && *value != CellValue::Null
            })
            .count();
        if gives != 1 {
            return Err(EditRefusal::OneGives);
        }
    }
    if current.is_some() {
        return Err(EditRefusal::RowExists);
    }
    Ok(EditPlan {
        editor,
        changes: Vec::new(),
        rows: vec![RowChange {
            table,
            row: new.row,
            old: None,
            new: Some(RowAfter::New(new.values.clone())),
            reverts: None,
        }],
    })
}

/// Plans the removal of the row `row` of `table`. `current` is the row as it stands, `seen` the row as the form
/// showed it (the page before the button), exactly.
///
/// # Errors
/// [`EditRefusal`]: no reason; a table without new rows; no such row; a row that changed since it was shown.
pub fn plan_remove(
    editor: Editor,
    table: EditTable,
    row: RowKey,
    current: Option<&Value>,
    seen: Option<&Value>,
) -> Result<EditPlan, EditRefusal> {
    check_reason(&editor.reason)?;
    if !table.adds_rows() {
        return Err(whole_row_refused());
    }
    let current = current.ok_or(EditRefusal::NoRow { column: WHOLE_ROW })?;
    if seen.is_some_and(|seen| seen != current) {
        return Err(EditRefusal::ChangedMeanwhile {
            column: WHOLE_ROW,
            by: None,
        });
    }
    Ok(EditPlan {
        editor,
        changes: Vec::new(),
        rows: vec![RowChange {
            table,
            row,
            old: Some(current.clone()),
            new: None,
            reverts: None,
        }],
    })
}

/// Takes back the row edit `edit`. `newest` is the last edit of any column of its row: a later one is taken
/// back first. `current` is the row as it stands.
///
/// # Errors
/// [`EditRefusal`]: no reason; a later edit of the row; a row that does not hold what the edit left.
pub fn undo_row_one(
    edit: &StoredRowEdit,
    newest: EditId,
    editor: Editor,
    current: Option<&Value>,
) -> Result<EditPlan, EditRefusal> {
    check_reason(&editor.reason)?;
    if newest != edit.id {
        return Err(EditRefusal::NotTheLast {
            column: WHOLE_ROW,
            newer: newest,
        });
    }
    if !same_row(edit.table, current, edit.new.as_ref()) {
        return Err(EditRefusal::HistoryBroken { column: WHOLE_ROW });
    }
    if current.is_none() && edit.old.is_none() {
        return Err(EditRefusal::NothingChanged);
    }
    Ok(EditPlan {
        editor,
        changes: Vec::new(),
        rows: vec![RowChange {
            table: edit.table,
            row: edit.row,
            old: current.cloned(),
            new: edit.old.clone().map(RowAfter::Whole),
            reverts: Some(edit.id),
        }],
    })
}

/// What [`undo_rows_since`] does.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RowsUndone {
    /// The rows put back.
    pub changes: Vec<RowChange>,
    /// What stays, for the GM to look at.
    pub kept: Vec<KeptCell>,
    /// The rows it is about: their values are not the undo of single values (`undo_since`).
    pub handled: BTreeSet<(EditTable, RowKey)>,
}

/// One line of a row's history.
#[derive(Clone, Copy)]
enum Line<'a> {
    Row(&'a StoredRowEdit),
    Value(&'a StoredEdit),
}

impl Line<'_> {
    fn id(self) -> EditId {
        match self {
            Self::Row(edit) => edit.id,
            Self::Value(edit) => edit.id,
        }
    }

    fn account(self) -> AccountId {
        match self {
            Self::Row(edit) => edit.account,
            Self::Value(edit) => edit.account,
        }
    }
}

/// The row as it was before `lines` (the oldest first), from the row `now` after them; `None` when a line does
/// not fit what follows it.
fn before(lines: &[Line<'_>], now: Option<&Value>, table: EditTable) -> Option<Option<Value>> {
    let mut state = now.cloned();
    for line in lines.iter().rev() {
        match line {
            Line::Row(edit) => {
                if !same_row(table, state.as_ref(), edit.new.as_ref()) {
                    return None;
                }
                state.clone_from(&edit.old);
            }
            Line::Value(edit) => {
                let Some(Value::Object(columns)) = state.as_mut() else {
                    return None;
                };
                let new = edit.new.and_then(CellValue::to_json)?;
                let old = edit.old.and_then(CellValue::to_json)?;
                if columns.get(edit.cell.column) != Some(&new) {
                    return None;
                }
                columns.insert(edit.cell.column.to_owned(), old);
            }
        }
    }
    Some(state)
}

/// Takes back, row by row, every row that `filter` names and that was added, removed or put back since
/// `filter.from_ms`: each returns to what it was before the first of these edits, the edits of its values
/// included. `rows` and `values` are every edit since then, of every GM and table; `current` gives a row as it
/// stands. A row that another GM, who was not asked for, changed afterwards stays as it is.
pub fn undo_rows_since(
    rows: &[StoredRowEdit],
    values: &[StoredEdit],
    filter: UndoFilter,
    current: impl Fn(EditTable, RowKey) -> Option<Value>,
) -> RowsUndone {
    let asked = |table: EditTable, at_ms: i64| {
        at_ms >= filter.from_ms && filter.table.is_none_or(|t| t == table)
    };
    let mut lines: BTreeMap<(EditTable, RowKey), Vec<Line<'_>>> = BTreeMap::new();
    for edit in rows.iter().filter(|edit| asked(edit.table, edit.at_ms)) {
        lines
            .entry((edit.table, edit.row))
            .or_default()
            .push(Line::Row(edit));
    }
    for edit in values {
        let key = (edit.cell.table, edit.cell.row);
        if !asked(edit.cell.table, edit.at_ms) {
            continue;
        }
        if let Some(of_row) = lines.get_mut(&key) {
            of_row.push(Line::Value(edit));
        }
    }
    let wanted = |line: Line<'_>| filter.account.is_none_or(|a| a == line.account());
    let mut out = RowsUndone::default();
    for ((table, row), mut of_row) in lines {
        out.handled.insert((table, row));
        of_row.sort_by_key(|line| line.id());
        let Some(first) = of_row.iter().position(|line| wanted(*line)) else {
            continue;
        };
        let asked_back = of_row.get(first..).unwrap_or_default();
        let cell = Cell {
            table,
            row,
            column: WHOLE_ROW,
        };
        if let Some(other) = asked_back.iter().find(|line| !wanted(**line)) {
            out.kept.push(KeptCell {
                cell,
                because: KeptBecause::ChangedBy(other.account()),
            });
            continue;
        }
        let now = current(table, row);
        let Some(target) = before(asked_back, now.as_ref(), table) else {
            out.kept.push(KeptCell {
                cell,
                because: KeptBecause::Refused(EditRefusal::HistoryBroken { column: WHOLE_ROW }),
            });
            continue;
        };
        if same_row(table, now.as_ref(), target.as_ref()) {
            continue;
        }
        let reverts = asked_back.first().map(|line| line.id());
        out.changes.push(RowChange {
            table,
            row,
            old: now,
            new: target.map(RowAfter::Whole),
            reverts,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ALICE: AccountId = AccountId(1);
    const BOB: AccountId = AccountId(2);
    const SLOT: RowKey = RowKey::two(750, 2);
    const KNIFE: i64 = 110_010_041;

    fn editor() -> Editor {
        Editor {
            account: ALICE,
            at_ms: 9_000,
            reason: "a quest item".to_owned(),
        }
    }

    fn int(n: i64) -> CellValue {
        CellValue::Integer(n)
    }

    fn new_slot(item: CellValue, group: CellValue) -> NewRow {
        NewRow {
            table: EditTable::MonsterDropSlot,
            row: SLOT,
            values: vec![
                ("item_id", item),
                ("drop_group_id", group),
                ("drop_rate", int(500)),
                ("rune_type", int(0)),
            ],
        }
    }

    /// The slot as `to_jsonb` gives it, with a chance and its measurement.
    fn slot_row(rate: i64, verified_on: Option<&str>) -> Value {
        json!({
            "drop_table_id": 750, "slot_number": 2, "item_id": KNIFE, "drop_group_id": null,
            "drop_rate": rate, "rune_type": 0, "verified_on": verified_on,
            "measured_kills": null, "measured_boxes": null, "measured_finds": null,
        })
    }

    #[test]
    fn a_new_slot_gives_one_thing_inside_its_bounds() {
        let slot = new_slot(int(KNIFE), CellValue::Null);
        let plan = plan_add(editor(), &slot, None).unwrap();
        assert_eq!(plan.changes, []);
        assert_eq!(
            plan.rows,
            [RowChange {
                table: EditTable::MonsterDropSlot,
                row: SLOT,
                old: None,
                new: Some(RowAfter::New(slot.values.clone())),
                reverts: None,
            }]
        );
        let both = new_slot(int(KNIFE), int(3));
        let neither = new_slot(CellValue::Null, CellValue::Null);
        for refused in [&both, &neither] {
            assert_eq!(
                plan_add(editor(), refused, None),
                Err(EditRefusal::OneGives)
            );
        }
        let there = slot_row(300, None);
        assert_eq!(
            plan_add(editor(), &slot, Some(&there)),
            Err(EditRefusal::RowExists)
        );
        let thirteenth = NewRow {
            row: RowKey::two(750, 13),
            ..slot.clone()
        };
        assert_eq!(
            plan_add(editor(), &thirteenth, None),
            Err(out_of_range("slot_number"))
        );
        // A number up to 1,000,000 in a slot names a group, never an item.
        let low = new_slot(int(1_000_000), CellValue::Null);
        assert_eq!(plan_add(editor(), &low, None), Err(out_of_range("item_id")));
        let mut runes = slot.clone();
        runes.values[3].1 = int(4);
        assert_eq!(
            plan_add(editor(), &runes, None),
            Err(out_of_range("rune_type"))
        );
        let mut reordered = slot.clone();
        reordered.values.swap(2, 3);
        assert!(matches!(
            plan_add(editor(), &reordered, None),
            Err(EditRefusal::NotEditable { .. })
        ));
        let silent = Editor {
            reason: " ".to_owned(),
            ..editor()
        };
        assert_eq!(plan_add(silent, &slot, None), Err(EditRefusal::Reason));
    }

    #[test]
    fn only_the_drop_tables_get_rows_from_here() {
        let item = NewRow {
            table: EditTable::Item,
            row: RowKey::one(1),
            values: Vec::new(),
        };
        assert!(matches!(
            plan_add(editor(), &item, None),
            Err(EditRefusal::NotEditable { .. })
        ));
        let row = json!({"item_id": 1});
        assert!(matches!(
            plan_remove(editor(), EditTable::Item, RowKey::one(1), Some(&row), None),
            Err(EditRefusal::NotEditable { .. })
        ));
    }

    #[test]
    fn a_row_is_removed_as_it_was_shown() {
        let row = slot_row(300, Some("2026-12-20"));
        let plan =
            plan_remove(editor(), EditTable::MonsterDropSlot, SLOT, Some(&row), None).unwrap();
        assert_eq!(plan.rows[0].old, Some(row.clone()));
        assert_eq!(plan.rows[0].new, None);
        let shown = slot_row(250, Some("2026-12-20"));
        assert_eq!(
            plan_remove(
                editor(),
                EditTable::MonsterDropSlot,
                SLOT,
                Some(&row),
                Some(&shown)
            ),
            Err(EditRefusal::ChangedMeanwhile {
                column: WHOLE_ROW,
                by: None
            })
        );
        assert_eq!(
            plan_remove(editor(), EditTable::MonsterDropSlot, SLOT, None, None),
            Err(EditRefusal::NoRow { column: WHOLE_ROW })
        );
    }

    fn row_edit(
        id: i64,
        account: AccountId,
        old: Option<Value>,
        new: Option<Value>,
    ) -> StoredRowEdit {
        StoredRowEdit {
            id: EditId(id),
            account,
            at_ms: id * 1_000,
            table: EditTable::MonsterDropSlot,
            row: SLOT,
            old,
            new,
        }
    }

    fn rate_edit(id: i64, account: AccountId, old: i64, new: i64) -> StoredEdit {
        StoredEdit {
            id: EditId(id),
            account,
            at_ms: id * 1_000,
            cell: Cell {
                table: EditTable::MonsterDropSlot,
                row: SLOT,
                column: "drop_rate",
            },
            old: Some(int(old)),
            new: Some(int(new)),
        }
    }

    #[test]
    fn an_undo_puts_back_the_whole_row_it_removed() {
        let measured = slot_row(300, Some("2026-12-20"));
        let removed = row_edit(5, BOB, Some(measured.clone()), None);
        let plan = undo_row_one(&removed, EditId(5), editor(), None).unwrap();
        assert_eq!(
            plan.rows,
            [RowChange {
                table: EditTable::MonsterDropSlot,
                row: SLOT,
                old: None,
                new: Some(RowAfter::Whole(measured.clone())),
                reverts: Some(EditId(5)),
            }]
        );
        // Added again meanwhile: the newer edit goes first.
        assert_eq!(
            undo_row_one(&removed, EditId(6), editor(), Some(&measured)),
            Err(EditRefusal::NotTheLast {
                column: WHOLE_ROW,
                newer: EditId(6)
            })
        );
        assert_eq!(
            undo_row_one(&removed, EditId(5), editor(), Some(&measured)),
            Err(EditRefusal::HistoryBroken { column: WHOLE_ROW })
        );
        // An added row whose chance a GM changed afterwards carries no measurement either way.
        let added = row_edit(7, ALICE, None, Some(slot_row(300, None)));
        let now = slot_row(300, None);
        let plan = undo_row_one(&added, EditId(7), editor(), Some(&now)).unwrap();
        assert_eq!(plan.rows[0].new, None);
        assert_eq!(plan.rows[0].old, Some(now));
    }

    #[test]
    fn everything_since_a_time_takes_a_row_back_with_its_values() {
        let added = row_edit(2, ALICE, None, Some(slot_row(300, None)));
        let changed = rate_edit(3, ALICE, 300, 450);
        let now = slot_row(450, None);
        let filter = |account| UndoFilter {
            from_ms: 1_000,
            account,
            table: None,
        };
        let undone = undo_rows_since(
            std::slice::from_ref(&added),
            std::slice::from_ref(&changed),
            filter(None),
            |_, _| Some(now.clone()),
        );
        assert_eq!(
            undone.changes,
            [RowChange {
                table: EditTable::MonsterDropSlot,
                row: SLOT,
                old: Some(now.clone()),
                new: None,
                reverts: Some(EditId(2)),
            }]
        );
        assert_eq!(undone.kept, []);
        assert_eq!(
            undone.handled,
            BTreeSet::from([(EditTable::MonsterDropSlot, SLOT)])
        );

        // Bob changed the chance after Alice added the row: Alice's undo leaves it.
        let bobs = rate_edit(3, BOB, 300, 450);
        let undone = undo_rows_since(
            std::slice::from_ref(&added),
            std::slice::from_ref(&bobs),
            filter(Some(ALICE)),
            |_, _| Some(now.clone()),
        );
        assert_eq!(undone.changes, []);
        assert_eq!(
            undone.kept,
            [KeptCell {
                cell: Cell {
                    table: EditTable::MonsterDropSlot,
                    row: SLOT,
                    column: WHOLE_ROW
                },
                because: KeptBecause::ChangedBy(BOB),
            }]
        );

        // Somebody changed the row past the editor.
        let undone = undo_rows_since(
            std::slice::from_ref(&added),
            std::slice::from_ref(&changed),
            filter(None),
            |_, _| Some(slot_row(999, None)),
        );
        assert_eq!(undone.changes, []);
        assert!(matches!(
            undone.kept[0].because,
            KeptBecause::Refused(EditRefusal::HistoryBroken { .. })
        ));

        // A row removed and its chance changed before: both come back.
        let measured = slot_row(300, Some("2026-12-20"));
        let before_removal = rate_edit(2, ALICE, 300, 250);
        let removed = row_edit(3, ALICE, Some(slot_row(250, None)), None);
        let undone = undo_rows_since(
            std::slice::from_ref(&removed),
            std::slice::from_ref(&before_removal),
            filter(None),
            |_, _| None,
        );
        // The chance comes back; its measurement does not.
        assert_eq!(
            undone.changes[0].new,
            Some(RowAfter::Whole(slot_row(300, None)))
        );
        assert!(same_row(
            EditTable::MonsterDropSlot,
            Some(&measured),
            Some(&slot_row(300, None))
        ));
        assert!(!same_row(
            EditTable::MonsterDropSlot,
            Some(&measured),
            Some(&slot_row(301, Some("2026-12-20")))
        ));
    }
}
