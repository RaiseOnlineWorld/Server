//! One edit of a GM: from the form to the changes that are written.

use ro_util::AccountId;

use super::rows::RowChange;
use super::table::{Cell, EditTable, RowKey, Store};
use super::value::{CellValue, ValueProblem};

/// `game.content_edit.content_edit_id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EditId(pub i64);

/// The longest reason of an edit, in characters.
pub const MAX_REASON_CHARS: usize = 200;

/// How long another GM's change of a column makes a form suspect that was never loaded from the server,
/// in milliseconds. Guessed: nobody works longer on one skill.
pub const STALE_FORM_MS: i64 = 10 * 60 * 1000;

/// Who edits, when and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editor {
    /// The GM.
    pub account: AccountId,
    /// The server's time, Unix milliseconds.
    pub at_ms: i64,
    /// Why: never empty. An edit from the client's panel, which has no field for it, says that.
    pub reason: String,
}

/// Where the values come from that the GM's form showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// The server sent them when the GM pressed "Load", and remembers them.
    Loaded,
    /// The client filled the form from its own tables (the skill and trigger pages have no "Load"): the
    /// caller gives the values in force as the ones shown.
    Assumed,
}

/// One field of the form.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnEdit {
    /// The column.
    pub column: String,
    /// What the form showed.
    pub seen: CellValue,
    /// What it holds now.
    pub wanted: CellValue,
}

/// A form that a GM sends.
#[derive(Debug, Clone, PartialEq)]
pub struct EditRequest {
    /// Who, when, why.
    pub editor: Editor,
    /// The table.
    pub table: EditTable,
    /// The row.
    pub row: RowKey,
    /// Where the shown values come from.
    pub form: Form,
    /// The fields, changed or not.
    pub columns: Vec<ColumnEdit>,
}

/// The last change of a value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LastChange {
    /// The edit.
    pub edit: EditId,
    /// Who made it.
    pub account: AccountId,
    /// When, Unix milliseconds.
    pub at_ms: i64,
    /// The value that was in force before it.
    pub replaced: CellValue,
}

/// A value as it stands now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurrentCell {
    /// The value of the row itself: the imported one, or the present one of an operator's own table.
    pub row_value: CellValue,
    /// The value that lies over it.
    pub overridden: Option<CellValue>,
    /// The last edit of it.
    pub last: Option<LastChange>,
}

impl CurrentCell {
    /// The value in force.
    pub fn in_force(&self) -> CellValue {
        self.overridden.unwrap_or(self.row_value)
    }

    /// What the history calls the present state: the override, `None` without one; for an operator's own
    /// table the row's value.
    pub(super) fn state(&self, store: Store) -> Option<CellValue> {
        match store {
            Store::Override => self.overridden,
            Store::OwnRow => Some(self.row_value),
        }
    }

    /// The state that puts `value` in force. The imported value needs no override: it is followed again
    /// when the next import changes it.
    pub(super) fn state_for(&self, store: Store, value: CellValue) -> Option<CellValue> {
        match store {
            Store::Override => (value != self.row_value).then_some(value),
            Store::OwnRow => Some(value),
        }
    }
}

/// One changed value. `old` and `new` are the states of `game.content_edit`: `None` = no override, the
/// imported value applies. A write is made on the condition that `old` still stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellChange {
    /// Where.
    pub cell: Cell,
    /// The state before.
    pub old: Option<CellValue>,
    /// The state after.
    pub new: Option<CellValue>,
    /// The value that was in force before, for the line that tells the GM.
    pub was: CellValue,
    /// The value in force afterwards.
    pub becomes: CellValue,
    /// The edit this one takes back.
    pub reverts: Option<EditId>,
}

/// The changes of one edit or undo: all of them are written, or none.
#[derive(Debug, Clone, PartialEq)]
pub struct EditPlan {
    /// Who, when, why.
    pub editor: Editor,
    /// The changed values. With [`Self::rows`] at least one change; never two of one row.
    pub changes: Vec<CellChange>,
    /// The rows added, removed or put back whole (the operator's drop tables, P9-289).
    pub rows: Vec<RowChange>,
}

/// Why an edit or an undo is refused. Nothing is changed then; the text is for the GM.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditRefusal {
    /// No reason was given, or one that is too long or holds control characters.
    #[error("an edit needs a reason of at most {MAX_REASON_CHARS} characters")]
    Reason,
    /// Nothing differs from what is in force.
    #[error("nothing to change")]
    NothingChanged,
    /// The table has no such row, or not this value.
    #[error("{column}: the table has no such row")]
    NoRow {
        /// The first column asked for.
        column: &'static str,
    },
    /// The form changes a column that cannot be edited.
    #[error("{column} cannot be edited")]
    NotEditable {
        /// The column.
        column: String,
    },
    /// The form names a column twice.
    #[error("{column} is named twice")]
    Twice {
        /// The column.
        column: &'static str,
    },
    /// The column does not take the value.
    #[error("{column}: {problem}")]
    Value {
        /// The column.
        column: &'static str,
        /// What is wrong.
        problem: ValueProblem,
    },
    /// The row has no value there (not observed yet): that is a gap in the data, not a balance question.
    #[error("{column} has no value to change")]
    NoValue {
        /// The column.
        column: &'static str,
    },
    /// Somebody changed the column after the form was filled. The GM loads the row again.
    #[error("{column} was changed meanwhile: load the row again")]
    ChangedMeanwhile {
        /// The column.
        column: &'static str,
        /// Who changed it, if the history knows.
        by: Option<AccountId>,
    },
    /// The edit to take back is not the last one of its value.
    #[error("{column} was changed again by edit {}: take that one back first", newer.0)]
    NotTheLast {
        /// The column.
        column: &'static str,
        /// The last edit of the value.
        newer: EditId,
    },
    /// The value in force is not the one the history left: somebody changed it past the editor.
    #[error("{column} does not hold what its last edit wrote")]
    HistoryBroken {
        /// The column.
        column: &'static str,
    },
    /// A row to add is there already.
    #[error("the row is there already: open it to change it")]
    RowExists,
    /// What a new row names does not exist.
    #[error("there is no {what} {id}")]
    Missing {
        /// A drop table, a drop group, an item.
        what: &'static str,
        /// Its number.
        id: i64,
    },
    /// A slot gives one item or one group, not both and not neither.
    #[error("a slot gives either an item or a group")]
    OneGives,
}

/// Plans the changes of `request`. `current` gives a value as it stands, `None` when its row does not
/// exist. The caller runs the edits one after the other and has checked that the account is a full GM.
///
/// # Errors
/// [`EditRefusal`]: the whole form is refused, whichever column it is about.
pub fn plan_edit(
    request: &EditRequest,
    current: impl Fn(Cell) -> Option<CurrentCell>,
) -> Result<EditPlan, EditRefusal> {
    check_reason(&request.editor.reason)?;
    let store = request.table.store();
    let mut changes: Vec<CellChange> = Vec::new();
    for field in &request.columns {
        // Before anything else: a form carries every column of its row, also those nobody may edit.
        if field.wanted == field.seen {
            continue;
        }
        let Some(column) = request.table.column(&field.column) else {
            return Err(EditRefusal::NotEditable {
                column: field.column.clone(),
            });
        };
        let name = column.name;
        if changes.iter().any(|change| change.cell.column == name) {
            return Err(EditRefusal::Twice { column: name });
        }
        column
            .check(field.wanted)
            .map_err(|problem| EditRefusal::Value {
                column: name,
                problem,
            })?;
        let cell = Cell {
            table: request.table,
            row: request.row,
            column: name,
        };
        let now = current(cell).ok_or(EditRefusal::NoRow { column: name })?;
        if now.row_value == CellValue::Null && !column.nullable {
            return Err(EditRefusal::NoValue { column: name });
        }
        let was = now.in_force();
        if was == field.wanted {
            // Another GM has done the same.
            continue;
        }
        if was != field.seen || is_stale(request, field.wanted, now.last) {
            return Err(EditRefusal::ChangedMeanwhile {
                column: name,
                by: now.last.map(|last| last.account),
            });
        }
        changes.push(CellChange {
            cell,
            old: now.state(store),
            new: now.state_for(store, field.wanted),
            was,
            becomes: field.wanted,
            reverts: None,
        });
    }
    if changes.is_empty() {
        return Err(EditRefusal::NothingChanged);
    }
    Ok(EditPlan {
        editor: request.editor.clone(),
        changes,
        rows: Vec::new(),
    })
}

/// A form that was never loaded and would put back exactly what another GM has just replaced: it was
/// opened before that change and still shows the old value. The GM who means it sends it again later or
/// takes the other edit back.
fn is_stale(request: &EditRequest, wanted: CellValue, last: Option<LastChange>) -> bool {
    request.form == Form::Assumed
        && last.is_some_and(|last| {
            last.account != request.editor.account
                && last.replaced == wanted
                && request.editor.at_ms.saturating_sub(last.at_ms) < STALE_FORM_MS
        })
}

pub(super) fn check_reason(reason: &str) -> Result<(), EditRefusal> {
    let good = !reason.trim().is_empty()
        && reason.chars().count() <= MAX_REASON_CHARS
        && !reason.chars().any(char::is_control);
    if good {
        Ok(())
    } else {
        Err(EditRefusal::Reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const ALICE: AccountId = AccountId(1);
    const BOB: AccountId = AccountId(2);
    const KNIFE: RowKey = RowKey::one(110_010_041);
    const NOW: i64 = 1_800_000_000_000;

    fn int(n: i64) -> CellValue {
        CellValue::Integer(n)
    }

    fn editor(account: AccountId) -> Editor {
        Editor {
            account,
            at_ms: NOW,
            reason: "too weak".to_owned(),
        }
    }

    fn field(column: &str, seen: i64, wanted: i64) -> ColumnEdit {
        ColumnEdit {
            column: column.to_owned(),
            seen: int(seen),
            wanted: int(wanted),
        }
    }

    fn request(account: AccountId, columns: Vec<ColumnEdit>) -> EditRequest {
        EditRequest {
            editor: editor(account),
            table: EditTable::Item,
            row: KNIFE,
            form: Form::Loaded,
            columns,
        }
    }

    /// The knife: damage 8, weight 12, and what lies over them.
    #[derive(Default)]
    struct World(BTreeMap<&'static str, (CellValue, LastChange)>);

    impl World {
        fn edited(column: &'static str, to: i64, by: AccountId, at_ms: i64, from: i64) -> Self {
            let last = LastChange {
                edit: EditId(7),
                account: by,
                at_ms,
                replaced: int(from),
            };
            Self(BTreeMap::from([(column, (int(to), last))]))
        }

        fn cell(&self, cell: Cell) -> Option<CurrentCell> {
            let row_value = match cell.column {
                _ if cell.row != KNIFE => return None,
                "damage" => int(8),
                "weight" => int(12),
                _ => return None,
            };
            let over = self.0.get(cell.column);
            Some(CurrentCell {
                row_value,
                overridden: over.map(|o| o.0),
                last: over.map(|o| o.1),
            })
        }
    }

    fn plan(world: &World, request: &EditRequest) -> Result<EditPlan, EditRefusal> {
        plan_edit(request, |cell| world.cell(cell))
    }

    /// The panel sends the whole row, the forbidden columns too: only what the GM changed counts.
    #[test]
    fn a_form_changes_only_the_fields_that_were_changed() {
        let form = request(
            ALICE,
            vec![
                field("item_id", 110_010_041, 110_010_041),
                field("kind", 11, 11),
                field("damage", 8, 12),
                field("weight", 12, 12),
            ],
        );
        let plan = plan(&World::default(), &form).unwrap();
        assert_eq!(plan.editor, editor(ALICE));
        assert_eq!(
            plan.changes,
            [CellChange {
                cell: Cell {
                    table: EditTable::Item,
                    row: KNIFE,
                    column: "damage",
                },
                old: None,
                new: Some(int(12)),
                was: int(8),
                becomes: int(12),
                reverts: None,
            }]
        );
    }

    #[test]
    fn a_bad_edit_changes_nothing() {
        let world = World::default();
        let refused = |columns| plan(&world, &request(ALICE, columns)).unwrap_err();
        // One good field beside a bad one does not save the form.
        assert_eq!(
            refused(vec![field("damage", 8, 9), field("kind", 11, 12)]),
            EditRefusal::NotEditable {
                column: "kind".to_owned()
            }
        );
        assert_eq!(
            refused(vec![field("damage", 8, -1)]),
            EditRefusal::Value {
                column: "damage",
                problem: ValueProblem::OutOfRange
            }
        );
        assert_eq!(
            refused(vec![field("damage", 8, 9), field("damage", 8, 10)]),
            EditRefusal::Twice { column: "damage" }
        );
        assert_eq!(
            refused(vec![field("damage", 8, 8)]),
            EditRefusal::NothingChanged
        );
        let mut gone = request(ALICE, vec![field("damage", 8, 9)]);
        gone.row = RowKey::one(1);
        assert_eq!(
            plan(&world, &gone),
            Err(EditRefusal::NoRow { column: "damage" })
        );
        for reason in ["", "  ", "a\nb", &"x".repeat(201)] {
            let mut form = request(ALICE, vec![field("damage", 8, 9)]);
            form.editor.reason = reason.to_owned();
            assert_eq!(plan(&world, &form), Err(EditRefusal::Reason), "{reason:?}");
        }
    }

    /// Both loaded the row; Alice saved a new damage. Bob's form still shows the old one.
    #[test]
    fn two_gms_at_one_row_do_not_undo_each_other() {
        let world = World::edited("damage", 12, ALICE, NOW - 1000, 8);
        // Bob changes another column: his old damage is not a change of his.
        let weight = plan(
            &world,
            &request(BOB, vec![field("damage", 8, 8), field("weight", 12, 10)]),
        )
        .unwrap();
        assert_eq!(weight.changes.len(), 1);
        assert_eq!(weight.changes[0].cell.column, "weight");
        // Bob changes the same one: refused as a whole, with who was faster.
        assert_eq!(
            plan(
                &world,
                &request(BOB, vec![field("weight", 12, 10), field("damage", 8, 15)])
            ),
            Err(EditRefusal::ChangedMeanwhile {
                column: "damage",
                by: Some(ALICE)
            })
        );
        // Both wanted the same: nothing is left to do.
        assert_eq!(
            plan(&world, &request(BOB, vec![field("damage", 8, 12)])),
            Err(EditRefusal::NothingChanged)
        );
        // After a new "Load" Bob may change it.
        let again = plan(&world, &request(BOB, vec![field("damage", 12, 15)])).unwrap();
        assert_eq!(again.changes[0].old, Some(int(12)));
        assert_eq!(again.changes[0].new, Some(int(15)));
    }

    /// The skill page has no "Load": a form that was open during Alice's edit sends her old value back.
    #[test]
    fn an_old_form_does_not_put_an_old_value_back() {
        let mut form = request(BOB, vec![field("damage", 12, 8)]);
        form.form = Form::Assumed;
        let refused = Err(EditRefusal::ChangedMeanwhile {
            column: "damage",
            by: Some(ALICE),
        });
        let fresh = World::edited("damage", 12, ALICE, NOW - STALE_FORM_MS + 1, 8);
        assert_eq!(plan(&fresh, &form), refused);
        // Later, or by the GM who made the edit, or to another value: meant.
        let old = World::edited("damage", 12, ALICE, NOW - STALE_FORM_MS, 8);
        assert!(plan(&old, &form).is_ok());
        let own = World::edited("damage", 12, BOB, NOW - 1000, 8);
        assert!(plan(&own, &form).is_ok());
        form.columns = vec![field("damage", 12, 9)];
        assert!(plan(&fresh, &form).is_ok());
    }

    /// The imported value typed in again ends the override: the next import is followed.
    #[test]
    fn the_imported_value_needs_no_override() {
        let world = World::edited("damage", 12, ALICE, 0, 8);
        let plan = plan(&world, &request(ALICE, vec![field("damage", 12, 8)])).unwrap();
        assert_eq!(plan.changes[0].old, Some(int(12)));
        assert_eq!(plan.changes[0].new, None);
        assert_eq!(plan.changes[0].becomes, int(8));
    }

    #[test]
    fn a_drop_edit_writes_the_row_itself() {
        let mut form = request(ALICE, vec![field("drop_rate", 500, 600)]);
        form.table = EditTable::MonsterDropSlot;
        form.row = RowKey::two(750, 1);
        let slot = |rate| CurrentCell {
            row_value: rate,
            overridden: None,
            last: None,
        };
        let plan = plan_edit(&form, |_| Some(slot(int(500)))).unwrap();
        assert_eq!(plan.changes[0].old, Some(int(500)));
        assert_eq!(plan.changes[0].new, Some(int(600)));
        // A slot without a chance may get one; a loaded table written back changes nothing.
        form.columns[0].seen = CellValue::Null;
        assert!(plan_edit(&form, |_| Some(slot(CellValue::Null))).is_ok());
        form.columns[0].wanted = CellValue::Null;
        assert_eq!(
            plan_edit(&form, |_| Some(slot(CellValue::Null))),
            Err(EditRefusal::NothingChanged)
        );
    }

    #[test]
    fn a_value_that_was_never_observed_cannot_be_edited() {
        let mut form = request(ALICE, vec![field("maximum_health", 0, 500)]);
        form.table = EditTable::NpcStat;
        form.columns[0].seen = CellValue::Null;
        let empty = CurrentCell {
            row_value: CellValue::Null,
            overridden: None,
            last: None,
        };
        assert_eq!(
            plan_edit(&form, |_| Some(empty)),
            Err(EditRefusal::NoValue {
                column: "maximum_health"
            })
        );
    }
}
