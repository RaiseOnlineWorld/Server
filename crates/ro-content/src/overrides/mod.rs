//! Values a GM edits (Phase 8 Task 22c, K52): rules only, without a database and without a running game.
//!
//! **Over the import.** An edit of an imported value never touches the imported row. It is a row of
//! `content.imported_value_override`, which no import writes, and the loader lays it over the value it
//! has just read ([`OverrideLayer`]), before it converts and checks it. So an edited value passes the
//! same conversions and the same checks across tables as an imported one, everything computed from it
//! while loading is right, and the next import keeps it. The drop tables are the operator's own (K51): an
//! edit writes the row itself ([`Store::OwnRow`]).
//!
//! **An edit** goes through these steps; the first four are here.
//! 1. The GM's form names what it showed and what it wants ([`ColumnEdit`]). [`plan_edit`] compares only
//!    these two, so a form with fifty fields changes one column, and refuses the whole edit when another
//!    GM has changed that column meanwhile.
//! 2. Only the columns of [`EditTable::columns`] can change, inside their bounds.
//! 3. The result is an [`EditPlan`]: per column the old and the new value. One row of
//!    `game.content_edit` for each says who, when, why, what was there and what is there now.
//! 4. [`Overrides::with`] is the store as it would be afterwards.
//! 5. In one database transaction ([`store`]; `ro-server`, `content_editor.rs`): write the plan (each write on the condition that the old value still
//!    stands), load the whole content over it as at a start ([`crate::load_content_in`]), and commit only
//!    if that load succeeds with an [`ApplyReport`] that sets nothing aside that was in force before. Then the new content replaces
//!    the old one ([`crate::ContentHandle::replace`]; [`crate::ContentHandle::check`] before the commit) and every
//!    instance takes it at its next tick and counts its players again (`ro-game`, `instance/content.rs`).
//!    [`Affected`] says whom the edit reaches, for the GM's answer and the rows sent to the clients.
//!
//! **Undo** is an edit too and stays in the history: [`undo_one`] for one, [`undo_since`] for everything
//! after a time.
//!
//! **At a start** an override that no longer fits (its row is gone after a new client build, its column
//! is no longer allowed) is set aside with its reason, and the imported value applies: a server must not
//! stay down for it. The same goes for one that fits and breaks a rule, inside its row or across tables,
//! which can happen after an import or a new check: only that edit is set aside (`load/edits.rs`). What
//! became of every override is in [`crate::Content::edits`].

mod affected;
mod edit;
mod layer;
mod rows;
mod sieve;
pub mod store;
mod table;
mod undo;
mod value;
pub mod window;

pub use affected::Affected;
pub use edit::{
    CellChange, ColumnEdit, CurrentCell, EditId, EditPlan, EditRefusal, EditRequest, Editor, Form,
    LastChange, MAX_REASON_CHARS, STALE_FORM_MS, plan_edit,
};
pub use layer::{
    Applied, ApplyReport, AsideReason, OverrideLayer, Overrides, RowLayer, SetAside, StoredOverride,
};
pub use rows::{
    NewRow, RowAfter, RowChange, RowsUndone, StoredRowEdit, WHOLE_ROW, plan_add, plan_remove,
    same_row, undo_row_one, undo_rows_since,
};
pub(crate) use sieve::Sieve;
pub use table::{Cell, EditTable, RowKey, Store};
pub use undo::{KeptBecause, KeptCell, StoredEdit, UndoAll, UndoFilter, undo_one, undo_since};
pub use value::{CellValue, ColumnKind, EditColumn, ValueProblem};
