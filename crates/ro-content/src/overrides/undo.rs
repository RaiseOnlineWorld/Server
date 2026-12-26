//! Taking edits back. An undo is an edit like any other: planned here, checked by a full load, written
//! with its own row in the history, and it can be taken back itself.

use std::collections::BTreeMap;

use ro_util::AccountId;

use super::edit::{CellChange, CurrentCell, EditId, EditPlan, EditRefusal, Editor, check_reason};
use super::table::{Cell, EditTable};
use super::value::CellValue;

/// A row of `game.content_edit`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StoredEdit {
    /// `content_edit_id`: a later edit has a higher one.
    pub id: EditId,
    /// Who made it.
    pub account: AccountId,
    /// When, Unix milliseconds.
    pub at_ms: i64,
    /// Where.
    pub cell: Cell,
    /// The state before; `None` = no override, the imported value applied.
    pub old: Option<CellValue>,
    /// The state after.
    pub new: Option<CellValue>,
}

/// The change that brings `cell` from its present state to `target`; `Ok(None)` when it is there.
fn change_to(
    cell: Cell,
    target: Option<CellValue>,
    now: &CurrentCell,
    reverts: EditId,
) -> Result<Option<CellChange>, EditRefusal> {
    let store = cell.table.store();
    let old = now.state(store);
    // An override with the value the import brings by now is none.
    let becomes = target.unwrap_or(now.row_value);
    let new = now.state_for(store, becomes);
    if new == old {
        return Ok(None);
    }
    // What was allowed when it was written may be out of the bounds of this server.
    if let (Some(value), Some(column)) = (new, cell.table.column(cell.column)) {
        column.check(value).map_err(|problem| EditRefusal::Value {
            column: column.name,
            problem,
        })?;
    }
    Ok(Some(CellChange {
        cell,
        old,
        new,
        was: now.in_force(),
        becomes,
        reverts: Some(reverts),
    }))
}

/// Takes one edit back. `newest` is the last edit of the same value: if that is another one, the undo is
/// refused and names it, because putting the older state back would undo both without a word.
///
/// # Errors
/// [`EditRefusal`].
pub fn undo_one(
    edit: &StoredEdit,
    newest: &StoredEdit,
    editor: Editor,
    current: impl Fn(Cell) -> Option<CurrentCell>,
) -> Result<EditPlan, EditRefusal> {
    check_reason(&editor.reason)?;
    let column = edit.cell.column;
    if newest.id != edit.id {
        return Err(EditRefusal::NotTheLast {
            column,
            newer: newest.id,
        });
    }
    let now = current(edit.cell).ok_or(EditRefusal::NoRow { column })?;
    if now.state(edit.cell.table.store()) != edit.new {
        return Err(EditRefusal::HistoryBroken { column });
    }
    let change = change_to(edit.cell, edit.old, &now, edit.id)?;
    Ok(EditPlan {
        editor,
        changes: vec![change.ok_or(EditRefusal::NothingChanged)?],
        rows: Vec::new(),
    })
}

/// Which edits an [`undo_since`] takes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UndoFilter {
    /// Those made at this time or later, Unix milliseconds.
    pub from_ms: i64,
    /// Only those of this GM.
    pub account: Option<AccountId>,
    /// Only those of this table.
    pub table: Option<EditTable>,
}

/// Why a value keeps its state although an edit of it was asked back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeptBecause {
    /// Another GM, who was not asked for, changed it afterwards.
    ChangedBy(AccountId),
    /// The undo of this value alone would be refused.
    Refused(EditRefusal),
}

/// A value that stays as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptCell {
    /// Which.
    pub cell: Cell,
    /// Why.
    pub because: KeptBecause,
}

/// The undo of everything after a time.
#[derive(Debug, Clone, PartialEq)]
pub struct UndoAll {
    /// The changes; `None` when every value is as it was.
    pub plan: Option<EditPlan>,
    /// What it leaves, for the GM to look at.
    pub kept: Vec<KeptCell>,
}

/// Takes back every edit `filter` names: each value returns to the state before the first of them.
/// `history` is every edit since `filter.from_ms`, of every GM and table, in any order.
///
/// The changes are one plan: a load checks them together and they are written together, so no state in
/// between is ever in force.
///
/// # Errors
/// [`EditRefusal::Reason`].
pub fn undo_since(
    history: &[StoredEdit],
    filter: UndoFilter,
    editor: Editor,
    current: impl Fn(Cell) -> Option<CurrentCell>,
) -> Result<UndoAll, EditRefusal> {
    check_reason(&editor.reason)?;
    let mut by_cell: BTreeMap<Cell, BTreeMap<EditId, &StoredEdit>> = BTreeMap::new();
    for edit in history {
        if edit.at_ms >= filter.from_ms && filter.table.is_none_or(|t| t == edit.cell.table) {
            by_cell.entry(edit.cell).or_default().insert(edit.id, edit);
        }
    }
    let wanted = |edit: &StoredEdit| filter.account.is_none_or(|a| a == edit.account);
    let mut changes = Vec::new();
    let mut kept = Vec::new();
    for (cell, edits) in by_cell {
        let mut chain = edits.into_values().skip_while(|edit| !wanted(edit));
        let Some(first) = chain.next() else {
            continue;
        };
        let mut last = first;
        let mut other = None;
        for edit in chain {
            if !wanted(edit) {
                other = Some(edit.account);
            }
            last = edit;
        }
        let mut keep = |because| kept.push(KeptCell { cell, because });
        let column = cell.column;
        let Some(now) = current(cell) else {
            keep(KeptBecause::Refused(EditRefusal::NoRow { column }));
            continue;
        };
        match change_to(cell, first.old, &now, first.id) {
            Ok(None) => {}
            Err(refusal) => keep(KeptBecause::Refused(refusal)),
            Ok(Some(change)) => {
                if let Some(account) = other {
                    keep(KeptBecause::ChangedBy(account));
                } else if change.old != last.new {
                    keep(KeptBecause::Refused(EditRefusal::HistoryBroken { column }));
                } else {
                    changes.push(change);
                }
            }
        }
    }
    Ok(UndoAll {
        plan: (!changes.is_empty()).then_some(EditPlan {
            editor,
            changes,
            rows: Vec::new(),
        }),
        kept,
    })
}

#[cfg(test)]
mod tests {
    use super::super::table::RowKey;
    use super::*;

    const ALICE: AccountId = AccountId(1);
    const BOB: AccountId = AccountId(2);

    fn int(n: i64) -> CellValue {
        CellValue::Integer(n)
    }

    fn cell(column: &'static str) -> Cell {
        Cell {
            table: EditTable::Item,
            row: RowKey::one(110_010_041),
            column,
        }
    }

    fn editor() -> Editor {
        Editor {
            account: ALICE,
            at_ms: 9_000,
            reason: "wrong evening".to_owned(),
        }
    }

    fn edit(
        id: i64,
        account: AccountId,
        column: &'static str,
        old: Option<i64>,
        new: Option<i64>,
    ) -> StoredEdit {
        StoredEdit {
            id: EditId(id),
            account,
            at_ms: id * 1000,
            cell: cell(column),
            old: old.map(int),
            new: new.map(int),
        }
    }

    /// Every item column holds `imported` with `over` on top.
    fn state(imported: i64, over: Option<i64>) -> Option<CurrentCell> {
        Some(CurrentCell {
            row_value: int(imported),
            overridden: over.map(int),
            last: None,
        })
    }

    fn since(from_ms: i64, account: Option<AccountId>) -> UndoFilter {
        UndoFilter {
            from_ms,
            account,
            table: None,
        }
    }

    #[test]
    fn a_reverted_edit_gives_the_old_value_back() {
        let second = edit(2, BOB, "damage", Some(12), Some(15));
        let plan = undo_one(&second, &second, editor(), |_| state(8, Some(15))).unwrap();
        assert_eq!(
            plan.changes,
            [CellChange {
                cell: cell("damage"),
                old: Some(int(15)),
                new: Some(int(12)),
                was: int(15),
                becomes: int(12),
                reverts: Some(EditId(2)),
            }]
        );
    }

    /// The first edit of a value: its undo follows the import, also one that came in between.
    #[test]
    fn the_undo_of_a_first_edit_follows_the_import() {
        let first = edit(1, ALICE, "damage", None, Some(12));
        let plan = undo_one(&first, &first, editor(), |_| state(9, Some(12))).unwrap();
        assert_eq!(plan.changes[0].new, None);
        assert_eq!(plan.changes[0].becomes, int(9), "the new import, not 8");
    }

    #[test]
    fn an_edit_under_a_later_one_is_not_taken_back_alone() {
        let first = edit(1, ALICE, "damage", None, Some(12));
        let second = edit(2, BOB, "damage", Some(12), Some(15));
        assert_eq!(
            undo_one(&first, &second, editor(), |_| state(8, Some(15))),
            Err(EditRefusal::NotTheLast {
                column: "damage",
                newer: EditId(2)
            })
        );
        assert_eq!(
            undo_one(&second, &second, editor(), |_| state(8, Some(99))),
            Err(EditRefusal::HistoryBroken { column: "damage" })
        );
    }

    #[test]
    fn everything_after_a_time_goes_back_at_once() {
        let history = [
            edit(1, ALICE, "damage", None, Some(12)),
            edit(2, BOB, "damage", Some(12), Some(15)),
            edit(3, ALICE, "weight", None, Some(1)),
            edit(4, ALICE, "damage", Some(15), Some(20)),
        ];
        let now = |c: Cell| match c.column {
            "damage" => state(8, Some(20)),
            _ => state(12, Some(1)),
        };
        // From the second edit on: the damage returns to the first edit's value, the weight to the import.
        let undo = undo_since(&history, since(2_000, None), editor(), now).unwrap();
        assert!(undo.kept.is_empty(), "{:?}", undo.kept);
        let changes: Vec<_> = undo
            .plan
            .unwrap()
            .changes
            .iter()
            .map(|c| (c.cell.column, c.old, c.new, c.reverts))
            .collect();
        assert_eq!(
            changes,
            [
                ("damage", Some(int(20)), Some(int(12)), Some(EditId(2))),
                ("weight", Some(int(1)), None, Some(EditId(3))),
            ]
        );
        // From after the last one: nothing.
        let undo = undo_since(&history, since(4_001, None), editor(), now).unwrap();
        assert_eq!(undo.plan, None);
    }

    /// A stolen GM account: everything it did goes back, what others did afterwards stays and is named.
    #[test]
    fn the_edits_of_one_gm_go_back_without_those_of_the_others() {
        let history = [
            edit(1, BOB, "damage", None, Some(12)),
            edit(2, ALICE, "damage", Some(12), Some(15)),
            edit(3, BOB, "weight", None, Some(1)),
            edit(4, BOB, "defense", Some(3), Some(4)),
        ];
        let now = |c: Cell| match c.column {
            "damage" => state(8, Some(15)),
            "weight" => state(12, Some(1)),
            _ => state(2, Some(4)),
        };
        let undo = undo_since(&history, since(0, Some(BOB)), editor(), now).unwrap();
        assert_eq!(
            undo.kept,
            [KeptCell {
                cell: cell("damage"),
                because: KeptBecause::ChangedBy(ALICE)
            }]
        );
        let columns: Vec<_> = undo
            .plan
            .unwrap()
            .changes
            .iter()
            .map(|c| (c.cell.column, c.new))
            .collect();
        assert_eq!(columns, [("defense", Some(int(3))), ("weight", None)]);
    }

    #[test]
    fn what_was_taken_back_already_is_left_alone() {
        let history = [
            edit(1, BOB, "damage", None, Some(12)),
            edit(2, ALICE, "damage", Some(12), None),
        ];
        let undo = undo_since(&history, since(0, Some(BOB)), editor(), |_| state(8, None)).unwrap();
        assert_eq!(
            undo,
            UndoAll {
                plan: None,
                kept: vec![]
            }
        );
    }

    /// One value that cannot go back does not hold the others.
    #[test]
    fn a_row_that_is_gone_keeps_only_itself() {
        let history = [
            edit(1, BOB, "damage", None, Some(12)),
            edit(2, BOB, "weight", None, Some(1)),
        ];
        let undo = undo_since(&history, since(0, None), editor(), |c| {
            if c.column == "damage" {
                None
            } else {
                state(12, Some(1))
            }
        })
        .unwrap();
        assert_eq!(undo.kept.len(), 1);
        assert_eq!(undo.plan.unwrap().changes.len(), 1);
    }
}
