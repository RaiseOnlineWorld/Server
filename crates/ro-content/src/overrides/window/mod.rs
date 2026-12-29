//! The item, set, drop and skill pages of the game's **own** GM window (Phase 8 Task 22, K240 (4)): what a
//! page shows of a row, and which columns differ when the GM sends it back. The edit itself is the browser
//! editor's ([`super::plan_edit`]); nothing here writes.
//!
//! - *Item, set and drop page*: "Load" asks the server, which answers with the row in force and remembers what
//!   it sent; "Update" sends the whole row back, and the difference is the edit ([`super::Form::Loaded`]).
//! - *Skill and trigger pages* have no "Load": the client fills them from its own table
//!   ([`super::Form::Assumed`]), so the row in force is taken as the one shown. After an edit every client is
//!   sent the new row ([`crate::Content::client_rows`]).
//!
//! **A number that is not the server's to change** ([`super::EditTable::columns`]) refuses the whole edit by its
//! column's name. **A text is left as it is**, and the GM is told ([`Compared::texts`]): a text field of the
//! window may change a line break by itself, and the server shows no text of these tables.

mod drops;
mod fields;
pub mod rows;

use ro_protocol::FString;
use ro_protocol::structs::{
    Itemtable, MagicTable, MagicTrigger, MagicType1, MagicType2, MagicType3, MagicType4,
    MagicType5, MagicType6, MagicType7, MagicType8, MagicType9, MagicType18, SetItems,
};
use serde_json::{Map, Value};

use super::edit::ColumnEdit;
use super::table::{EditTable, RowKey};
use super::value::{CellValue, narrow};

pub use drops::{DROP_SLOTS, DropSlot, drop_edits, drop_page};

/// The reason of every edit from the window, which has no field for one.
pub const WINDOW_REASON: &str = "from the game window";

/// A value that the client's row has no room for (its levels, effects and set numbers are bytes, its prices
/// 32-bit numbers). The browser editor shows such a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{column} does not fit the game's window; use the editor in the browser")]
pub struct DoesNotFit {
    /// The column.
    pub column: &'static str,
}

/// What differs between the row shown and the row sent back.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Compared {
    /// The numbers that differ, also those nobody may edit: the edit is refused by their names.
    pub columns: Vec<ColumnEdit>,
    /// The texts that differ. They are not changed.
    pub texts: Vec<&'static str>,
}

impl Compared {
    fn field<T: WireValue>(&mut self, column: &'static str, shown: &T, wanted: &T) {
        if shown.same(wanted) {
            return;
        }
        match (shown.cell(), wanted.cell()) {
            (Some(seen), Some(wanted)) => self.columns.push(ColumnEdit {
                column: column.to_owned(),
                seen,
                wanted,
            }),
            _ => self.texts.push(column),
        }
    }
}

/// A member of a client row.
trait WireValue: Sized {
    /// The column's value as this member; `None` when it does not fit.
    fn from_json(value: &Value) -> Option<Self>;
    /// The member as an editable value; `None` for a text.
    fn cell(&self) -> Option<CellValue>;
    /// Whether both hold the same.
    fn same(&self, other: &Self) -> bool;
}

impl WireValue for i32 {
    fn from_json(value: &Value) -> Option<Self> {
        Self::try_from(value.as_i64()?).ok()
    }

    fn cell(&self) -> Option<CellValue> {
        Some(CellValue::Integer(i64::from(*self)))
    }

    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

impl WireValue for u8 {
    fn from_json(value: &Value) -> Option<Self> {
        Self::try_from(value.as_i64()?).ok()
    }

    fn cell(&self) -> Option<CellValue> {
        Some(CellValue::Integer(i64::from(*self)))
    }

    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

impl WireValue for f32 {
    fn from_json(value: &Value) -> Option<Self> {
        value.as_f64().map(narrow)
    }

    fn cell(&self) -> Option<CellValue> {
        Some(CellValue::Real(*self))
    }

    /// Bit for bit: a NaN the client sends is a difference, which the column's bounds then refuse.
    fn same(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl WireValue for FString {
    fn from_json(value: &Value) -> Option<Self> {
        value.as_str().map(Self::new)
    }

    fn cell(&self) -> Option<CellValue> {
        None
    }

    fn same(&self, other: &Self) -> bool {
        self.to_text() == other.to_text()
    }
}

fn take<T: WireValue>(row: &Map<String, Value>, column: &'static str) -> Result<T, DoesNotFit> {
    row.get(column)
        .and_then(T::from_json)
        .ok_or(DoesNotFit { column })
}

/// A row struct of the client whose members are columns of ours (`fields.rs`).
trait PageRow: Sized {
    fn read(row: &Map<String, Value>) -> Result<Self, DoesNotFit>;
    fn compare(&self, wanted: &Self, out: &mut Compared);
}

macro_rules! window_rows {
    ($($(#[$doc:meta])* $variant:ident($wire:ident, $table:ident, $key:ident),)+) => {
        /// One row as a page of the window shows it and sends it back.
        #[derive(Debug, Clone, PartialEq)]
        pub enum WindowRow {
            $($(#[$doc])* $variant(Box<$wire>),)+
        }

        impl WindowRow {
            /// The table it is a row of.
            pub const fn table(&self) -> EditTable {
                match self {
                    $(Self::$variant(_) => EditTable::$table,)+
                }
            }

            /// Its key.
            pub fn key(&self) -> RowKey {
                match self {
                    $(Self::$variant(row) => RowKey::one(row.$key),)+
                }
            }

            /// The row of `table` whose columns are `row`; `None` for a table without a page.
            pub(super) fn read(
                table: EditTable,
                row: &Map<String, Value>,
            ) -> Option<Result<Self, DoesNotFit>> {
                match table {
                    $(EditTable::$table => {
                        Some(PageRow::read(row).map(|row| Self::$variant(Box::new(row))))
                    })+
                    _ => None,
                }
            }

            /// What differs in `wanted`; `None` when it is another row.
            pub fn compare(&self, wanted: &Self) -> Option<Compared> {
                if self.key() != wanted.key() {
                    return None;
                }
                let mut out = Compared::default();
                match (self, wanted) {
                    $((Self::$variant(shown), Self::$variant(wanted)) => {
                        shown.compare(wanted, &mut out);
                    })+
                    _ => return None,
                }
                Some(out)
            }
        }
    };
}

window_rows! {
    /// The item page.
    Item(Itemtable, Item, num),
    /// The set page.
    Set(SetItems, ItemSet, set_index),
    /// The set page with the extra sets.
    SetExtra(SetItems, ItemSetExtra, set_index),
    /// The main page of a skill.
    Magic(MagicTable, Magic, i_num),
    /// The trigger page.
    Trigger(MagicTrigger, MagicTrigger, base_num),
    /// A skill's melee page.
    Type1(MagicType1, MagicType1, i_num),
    /// Its arrow page.
    Type2(MagicType2, MagicType2, i_num),
    /// Its damage page.
    Type3(MagicType3, MagicType3, i_num),
    /// Its buff page.
    Type4(MagicType4, MagicType4, i_num),
    /// Its cure page.
    Type5(MagicType5, MagicType5, i_num),
    /// Its transformation page (P9-464).
    Type6(MagicType6, MagicType6, i_num),
    /// Its control page.
    Type7(MagicType7, MagicType7, n_index),
    /// Its warp page.
    Type8(MagicType8, MagicType8, i_num),
    /// Its stealth page.
    Type9(MagicType9, MagicType9, i_num),
    /// Its actor page.
    Type18(MagicType18, MagicType18, i_num),
}

#[cfg(test)]
mod tests;
