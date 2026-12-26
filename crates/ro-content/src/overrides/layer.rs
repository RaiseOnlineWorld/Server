//! The overrides in force and how the loader lays them over the values it reads.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::edit::EditPlan;
use super::table::{Cell, EditTable, RowKey, Store};
use super::value::{CellValue, ValueProblem};

/// A row of `content.imported_value_override`.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredOverride {
    /// `override_id`.
    pub id: i64,
    /// `table_name`.
    pub table_name: String,
    /// `row_key`.
    pub row_key: Value,
    /// `column_name`.
    pub column_name: String,
    /// `value`.
    pub value: Value,
    /// `is_enabled`: off, the imported value applies.
    pub is_enabled: bool,
}

/// Why an override is not used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AsideReason {
    /// The table is none that is edited over its rows.
    #[error("the table takes no overrides")]
    Table,
    /// The key does not have the table's key columns.
    #[error("the row key does not fit the table")]
    Key,
    /// The column is none that may be edited.
    #[error("the column cannot be edited")]
    Column,
    /// The column does not take the value.
    #[error("{0}")]
    Value(ValueProblem),
    /// The table has no such row (any more).
    #[error("the table has no such row")]
    RowGone,
    /// The loader read the row without asking for this column: a fault of the server.
    #[error("the loader never asked for the column")]
    NotAsked,
    /// The content breaks this rule with it and keeps it without.
    #[error("it breaks a rule: {0}")]
    Rule(String),
}

/// An override that is not used: the imported value applies.
#[derive(Debug, Clone, PartialEq)]
pub struct SetAside {
    /// Its table.
    pub table: String,
    /// Its row, as stored.
    pub row_key: Value,
    /// Its column.
    pub column: String,
    /// Why.
    pub reason: AsideReason,
}

impl SetAside {
    pub(crate) fn of(cell: Cell, reason: AsideReason) -> Self {
        Self {
            table: cell.table.name().to_owned(),
            row_key: cell.table.key_to_json(cell.row).unwrap_or(Value::Null),
            column: cell.column.to_owned(),
            reason,
        }
    }
}

impl std::fmt::Display for SetAside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            table,
            row_key,
            column,
            reason,
        } = self;
        write!(f, "content.{table}.{column} of {row_key}: {reason}")
    }
}

/// An override that was laid over an imported value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Applied {
    /// Where.
    pub cell: Cell,
    /// The value underneath. After an import of a new client build it may be another one than when the
    /// GM made the edit, so the start lists both.
    pub imported: CellValue,
    /// The value in force.
    pub value: CellValue,
}

/// What a load made of the overrides.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ApplyReport {
    /// Those in force.
    pub applied: Vec<Applied>,
    /// Those that found nothing to change.
    pub set_aside: Vec<SetAside>,
}

type RowCells = BTreeMap<&'static str, CellValue>;

/// The overrides in force, by row.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Overrides {
    rows: BTreeMap<(EditTable, RowKey), RowCells>,
}

impl Overrides {
    /// The enabled ones of the stored rows, and those that no longer fit this server.
    pub fn from_stored(stored: &[StoredOverride]) -> (Self, Vec<SetAside>) {
        let mut overrides = Self::default();
        let mut aside = Vec::new();
        for row in stored.iter().filter(|row| row.is_enabled) {
            match read(row) {
                Ok((cell, value)) => overrides.set(cell, Some(value)),
                Err(reason) => aside.push(SetAside {
                    table: row.table_name.clone(),
                    row_key: row.row_key.clone(),
                    column: row.column_name.clone(),
                    reason,
                }),
            }
        }
        (overrides, aside)
    }

    /// The overrides as they are after `plan`. Its changes of the operator's own tables are none.
    #[must_use]
    pub fn with(&self, plan: &EditPlan) -> Self {
        let mut after = self.clone();
        for change in &plan.changes {
            if change.cell.table.store() == Store::Override {
                after.set(change.cell, change.new);
            }
        }
        after
    }

    /// These overrides and `edits`.
    pub(crate) fn plus(&self, edits: &[(Cell, CellValue)]) -> Self {
        let mut more = self.clone();
        for (cell, value) in edits {
            more.set(*cell, Some(*value));
        }
        more
    }

    /// The value that lies over `cell`, if one does.
    pub fn get(&self, cell: Cell) -> Option<CellValue> {
        self.rows
            .get(&(cell.table, cell.row))?
            .get(cell.column)
            .copied()
    }

    /// Number of overridden values.
    pub fn len(&self) -> usize {
        self.rows.values().map(BTreeMap::len).sum()
    }

    /// `true` if nothing is overridden.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    fn set(&mut self, cell: Cell, value: Option<CellValue>) {
        let key = (cell.table, cell.row);
        if let Some(value) = value {
            self.rows.entry(key).or_default().insert(cell.column, value);
        } else if let Some(cells) = self.rows.get_mut(&key) {
            cells.remove(cell.column);
            if cells.is_empty() {
                self.rows.remove(&key);
            }
        }
    }
}

/// The enabled ones of the stored rows that fit this server, in their order.
pub(super) fn cells_of(stored: &[StoredOverride]) -> Vec<(Cell, CellValue)> {
    let enabled = stored.iter().filter(|row| row.is_enabled);
    enabled.filter_map(|row| read(row).ok()).collect()
}

fn read(row: &StoredOverride) -> Result<(Cell, CellValue), AsideReason> {
    let table = EditTable::from_name(&row.table_name)
        .filter(|table| table.store() == Store::Override)
        .ok_or(AsideReason::Table)?;
    let key = table.key_from_json(&row.row_key).ok_or(AsideReason::Key)?;
    let column = table.column(&row.column_name).ok_or(AsideReason::Column)?;
    let value = CellValue::from_json(column.kind, &row.value)
        .ok_or(AsideReason::Value(ValueProblem::WrongType))?;
    column.check(value).map_err(AsideReason::Value)?;
    Ok((
        Cell {
            table,
            row: key,
            column: column.name,
        },
        value,
    ))
}

/// Lays the overrides over the rows of one load. The loader asks for each value of an editable column
/// between reading and converting it (`load/edits.rs`, macro `lay!`):
///
/// ```ignore
/// let mut row = layer.row(EditTable::Item, RowKey::one(r.item_id));
/// let defense = row.i32("defense", r.defense);
/// ```
#[derive(Debug)]
pub struct OverrideLayer<'o> {
    overrides: &'o Overrides,
    rows: BTreeSet<(EditTable, RowKey)>,
    applied: BTreeMap<Cell, Applied>,
}

impl<'o> OverrideLayer<'o> {
    /// A layer of `overrides` for one load.
    pub fn new(overrides: &'o Overrides) -> Self {
        Self {
            overrides,
            rows: BTreeSet::new(),
            applied: BTreeMap::new(),
        }
    }

    /// The row `key` of `table`, which the loader has just read. A row may be asked for more than once:
    /// the loader reads the items in several queries.
    pub fn row(&mut self, table: EditTable, key: RowKey) -> RowLayer<'_, 'o> {
        let cells = self.overrides.rows.get(&(table, key));
        if cells.is_some() {
            self.rows.insert((table, key));
        }
        RowLayer {
            layer: self,
            table,
            key,
            cells,
        }
    }

    /// What became of every override.
    pub fn finish(self) -> ApplyReport {
        let mut set_aside = Vec::new();
        for (&(table, row), cells) in &self.overrides.rows {
            for &column in cells.keys() {
                if self.applied.contains_key(&Cell { table, row, column }) {
                    continue;
                }
                let reason = if self.rows.contains(&(table, row)) {
                    AsideReason::NotAsked
                } else {
                    AsideReason::RowGone
                };
                set_aside.push(SetAside::of(Cell { table, row, column }, reason));
            }
        }
        ApplyReport {
            applied: self.applied.into_values().collect(),
            set_aside,
        }
    }
}

/// One row of a load with its overrides.
#[derive(Debug)]
pub struct RowLayer<'l, 'o> {
    layer: &'l mut OverrideLayer<'o>,
    table: EditTable,
    key: RowKey,
    cells: Option<&'o RowCells>,
}

impl RowLayer<'_, '_> {
    /// The value of an `integer` column.
    pub fn i32(&mut self, column: &'static str, imported: i32) -> i32 {
        match self.over(column, CellValue::Integer(i64::from(imported))) {
            // The bounds of every such column lie inside its type (test `the_bounds_fit_the_types`).
            Some(CellValue::Integer(n)) => i32::try_from(n).unwrap_or(imported),
            _ => imported,
        }
    }

    /// The value of a `bigint` column.
    pub fn i64(&mut self, column: &'static str, imported: i64) -> i64 {
        match self.over(column, CellValue::Integer(imported)) {
            Some(CellValue::Integer(n)) => n,
            _ => imported,
        }
    }

    /// The value of a `real` column.
    pub fn f32(&mut self, column: &'static str, imported: f32) -> f32 {
        match self.over(column, CellValue::Real(imported)) {
            Some(CellValue::Real(x)) => x,
            _ => imported,
        }
    }

    /// The value of an `integer` column that may be NULL. A NULL stays one: it means "not observed", and
    /// no edit can fill it ([`super::EditRefusal::NoValue`]).
    pub fn optional_i32(&mut self, column: &'static str, imported: Option<i32>) -> Option<i32> {
        imported.map(|value| self.i32(column, value))
    }

    /// The value of a `real` column that may be NULL, as [`Self::optional_i32`].
    pub fn optional_f32(&mut self, column: &'static str, imported: Option<f32>) -> Option<f32> {
        imported.map(|value| self.f32(column, value))
    }

    fn over(&mut self, column: &'static str, imported: CellValue) -> Option<CellValue> {
        let value = *self.cells?.get(column)?;
        let cell = Cell {
            table: self.table,
            row: self.key,
            column,
        };
        self.layer.applied.insert(
            cell,
            Applied {
                cell,
                imported,
                value,
            },
        );
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::super::value::ColumnKind;
    use super::*;
    use serde_json::json;

    const KNIFE: i32 = 110_010_041;

    fn stored(id: i64, column: &str, value: Value) -> StoredOverride {
        StoredOverride {
            id,
            table_name: "item".to_owned(),
            row_key: json!({ "item_id": KNIFE }),
            column_name: column.to_owned(),
            value,
            is_enabled: true,
        }
    }

    fn load(overrides: &Overrides, damage: i32, price: i64) -> (i32, i64, ApplyReport) {
        let mut layer = OverrideLayer::new(overrides);
        let mut row = layer.row(EditTable::Item, RowKey::one(KNIFE));
        let damage = row.i32("damage", damage);
        let price = row.i64("buy_price", price);
        (damage, price, layer.finish())
    }

    /// The next import brings other values; the overridden one stays, the others follow the import.
    #[test]
    fn an_override_survives_a_reimport() {
        let (overrides, aside) = Overrides::from_stored(&[stored(1, "damage", json!(12))]);
        assert!(aside.is_empty(), "{aside:?}");
        let (damage, price, report) = load(&overrides, 8, 600);
        assert_eq!((damage, price), (12, 600));
        assert!(report.set_aside.is_empty(), "{report:?}");
        let (damage, price, report) = load(&overrides, 9, 700);
        assert_eq!((damage, price), (12, 700));
        assert_eq!(
            report.applied,
            [Applied {
                cell: Cell {
                    table: EditTable::Item,
                    row: RowKey::one(KNIFE),
                    column: "damage",
                },
                imported: CellValue::Integer(9),
                value: CellValue::Integer(12),
            }],
            "the start can show that the value underneath moved"
        );
    }

    #[test]
    fn a_disabled_override_gives_the_imported_value() {
        let off = StoredOverride {
            is_enabled: false,
            ..stored(1, "damage", json!(12))
        };
        let (overrides, aside) = Overrides::from_stored(&[off]);
        assert!(aside.is_empty(), "{aside:?}");
        assert!(overrides.is_empty());
        assert_eq!(load(&overrides, 8, 600).0, 8);
    }

    /// Each of them is named with its reason, and the good one beside them still applies.
    #[test]
    fn an_override_that_does_not_fit_is_set_aside() {
        let other = |table: &str, key: Value| StoredOverride {
            table_name: table.to_owned(),
            row_key: key,
            ..stored(9, "damage", json!(1))
        };
        let rows = [
            stored(1, "damage", json!(12)),
            stored(2, "kind", json!(3)),
            stored(3, "weight", json!(-1)),
            stored(4, "weight", json!("heavy")),
            stored(5, "weight", Value::Null),
            other("mechanic_setting", json!({"item_id": 1})),
            other("monster_drop_slot", json!({"item_id": 1})),
            other("item", json!({"npc_id": 1})),
        ];
        let (overrides, aside) = Overrides::from_stored(&rows);
        assert_eq!(overrides.len(), 1);
        let reasons: Vec<_> = aside.iter().map(|a| a.reason.clone()).collect();
        assert_eq!(
            reasons,
            [
                AsideReason::Column,
                AsideReason::Value(ValueProblem::OutOfRange),
                AsideReason::Value(ValueProblem::WrongType),
                AsideReason::Value(ValueProblem::Empty),
                AsideReason::Table,
                AsideReason::Table,
                AsideReason::Key,
            ]
        );
    }

    #[test]
    fn a_row_that_left_the_import_is_reported() {
        let (overrides, _) = Overrides::from_stored(&[stored(1, "damage", json!(12))]);
        let report = OverrideLayer::new(&overrides).finish();
        assert!(report.applied.is_empty(), "{report:?}");
        assert_eq!(
            report.set_aside,
            [SetAside {
                table: "item".to_owned(),
                row_key: json!({ "item_id": KNIFE }),
                column: "damage".to_owned(),
                reason: AsideReason::RowGone,
            }]
        );
    }

    /// A column the loader forgot must not be lost without a word.
    #[test]
    fn a_column_the_loader_does_not_ask_for_is_reported() {
        let (overrides, _) = Overrides::from_stored(&[stored(1, "weight", json!(3))]);
        let (_, _, report) = load(&overrides, 8, 600);
        let reasons: Vec<_> = report.set_aside.iter().map(|a| a.reason.clone()).collect();
        assert_eq!(reasons, [AsideReason::NotAsked]);
    }

    #[test]
    fn a_value_that_was_never_observed_stays_empty() {
        let hp = StoredOverride {
            table_name: "npc_stat".to_owned(),
            row_key: json!({"npc_id": 750}),
            ..stored(1, "maximum_health", json!(5000))
        };
        let (overrides, _) = Overrides::from_stored(&[hp]);
        let mut layer = OverrideLayer::new(&overrides);
        let mut row = layer.row(EditTable::NpcStat, RowKey::one(750));
        assert_eq!(row.optional_i32("maximum_health", None), None);
        assert_eq!(row.optional_i32("maximum_health", Some(4000)), Some(5000));
        assert_eq!(row.optional_f32("experience", Some(1.5)), Some(1.5));
    }

    /// Every bound lies inside the type the loader reads: only the item's prices and the pieces of the
    /// test shop are `bigint`.
    #[test]
    fn the_bounds_fit_the_types() {
        let mut whole = 0;
        for table in EditTable::ALL {
            for column in table.columns() {
                let ColumnKind::Integer { minimum, maximum } = column.kind else {
                    continue;
                };
                whole += 1;
                assert!(minimum <= maximum, "{table:?}.{}", column.name);
                let fits = i32::try_from(minimum).is_ok() && i32::try_from(maximum).is_ok();
                let bigint = matches!(
                    (table, column.name),
                    (EditTable::Item, "buy_price" | "sell_price")
                        | (EditTable::NpcShopItem, "sell_price")
                );
                assert!(fits || bigint, "{table:?}.{}", column.name);
            }
        }
        assert!(whole > 100, "only {whole} columns");
    }
}
