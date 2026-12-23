//! Comparing a mapping with the real table, before anything is written.

use std::collections::BTreeSet;

use sqlx::PgConnection;

use super::catalog::{self, ForeignKey, RealColumn, RealTable};
use crate::error::{ImportError, SchemaProblem};
use crate::ident::Schema;
use crate::mapping::{Column, Mapping, ValueSource};

/// Fails if the table of `mapping` is not the one it describes.
pub(crate) async fn check_table(
    conn: &mut PgConnection,
    mapping: &Mapping,
    foreign_keys: &[ForeignKey],
) -> Result<(), ImportError> {
    let problems = match catalog::table(conn, &mapping.target).await? {
        None => vec![SchemaProblem::MissingTable],
        Some(real) => compare(mapping, &real, foreign_keys),
    };
    if problems.is_empty() {
        return Ok(());
    }
    Err(ImportError::Schema {
        table: mapping.target.to_string(),
        problems,
    })
}

fn compare(mapping: &Mapping, real: &RealTable, foreign_keys: &[ForeignKey]) -> Vec<SchemaProblem> {
    let mut problems = Vec::new();
    for column in &mapping.columns {
        match real.columns.iter().find(|r| r.name == column.target) {
            None => problems.push(SchemaProblem::MissingColumn(column.target.clone())),
            Some(r) => compare_column(column, r, &mut problems),
        }
    }
    for r in &real.columns {
        let needs_value = r.not_null && !r.has_default && !r.generated && !r.identity;
        if needs_value && !mapping.columns.iter().any(|c| c.target == r.name) {
            problems.push(SchemaProblem::UnmappedRequiredColumn(r.name.clone()));
        }
    }
    if real.primary_key != mapping.key {
        problems.push(SchemaProblem::PrimaryKeyDiffers {
            database: real.primary_key.clone(),
            mapping: mapping.key.clone(),
        });
    }
    let key: BTreeSet<&String> = mapping.key.iter().collect();
    for fk in foreign_keys.iter().filter(|f| f.refers_to(&mapping.target)) {
        let is_line = |name: &String| {
            mapping
                .columns
                .iter()
                .any(|c| c.target == *name && c.value == ValueSource::Line)
        };
        if fk.parent_columns.iter().any(is_line) {
            problems.push(SchemaProblem::LineColumnReferenced(fk.describe()));
        } else if !pins_key(fk, &key) {
            // An update of such a column could change rows of the other table.
            problems.push(SchemaProblem::ForeignKeyNotOnKey(fk.describe()));
        }
    }
    problems
}

/// `true` if `fk` names every key column, so it pins one row. A foreign key of a `game` table may name
/// further columns (the combination key `game.character (race, nation, class)` -> `content.class_start`)
/// if an update of them fails instead of changing the game rows (`ON UPDATE NO ACTION` or `RESTRICT`): a
/// changed source value of a referenced row then stops the import (`class_start.md` decision 6,
/// [`crate::ImportError::ReferencedValueChanged`]). Between imported tables both sides change within one
/// build, so there only the key itself is accepted.
fn pins_key(fk: &ForeignKey, key: &BTreeSet<&String>) -> bool {
    let parents: BTreeSet<&String> = fk.parent_columns.iter().collect();
    parents == *key
        || (fk.child_schema == Schema::Game.as_str()
            && parents.is_superset(key)
            && matches!(fk.update_action.as_str(), "a" | "r"))
}

fn compare_column(column: &Column, real: &RealColumn, problems: &mut Vec<SchemaProblem>) {
    if real.generated {
        problems.push(SchemaProblem::GeneratedColumn(column.target.clone()));
        return;
    }
    if real.ty != column.ty.sql_name() {
        problems.push(SchemaProblem::TypeDiffers {
            column: column.target.clone(),
            database: real.ty.clone(),
            mapping: column.ty.sql_name(),
        });
    }
    if real.not_null == column.nullable {
        problems.push(SchemaProblem::NullableDiffers {
            column: column.target.clone(),
            database: !real.not_null,
            mapping: column.nullable,
        });
    }
}
