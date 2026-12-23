//! What a seed run did, table by table, and how it is printed.

use std::fmt;

use super::diff::{Plan, TableDiff};
use super::seed_row::SeedRow;

/// What the seed did to one table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableOutcome {
    /// With its schema.
    pub table: &'static str,
    /// Rows the seed translates to (blocked rows excluded).
    pub seed_rows: usize,
    /// Rows whose copied columns already equal the seed.
    pub same: usize,
    pub inserted: usize,
    /// `<key>: <column>: table <value>, seed <value>; ...`, left unchanged.
    pub different: Vec<String>,
    /// `<key>`: rows of an existing owner that the table lacks, not written.
    pub missing: Vec<String>,
    /// `<key>`: table rows that are not in the seed (operator additions); never touched.
    pub kept: Vec<String>,
}

impl TableOutcome {
    fn of<R: SeedRow>(table: &'static str, diff: &TableDiff<R>) -> Self {
        Self {
            table,
            seed_rows: diff
                .same
                .saturating_add(diff.new.len())
                .saturating_add(diff.missing.len())
                .saturating_add(diff.different.len()),
            same: diff.same,
            inserted: diff.new.len(),
            different: diff
                .different
                .iter()
                .map(|c| format!("{}: {}", c.seed.describe_key(), c.differences().join("; ")))
                .collect(),
            missing: diff.missing.iter().map(SeedRow::describe_key).collect(),
            kept: diff.extra.iter().map(SeedRow::describe_key).collect(),
        }
    }

    /// The table holds every seed row unchanged (operator additions aside).
    pub fn matches(&self) -> bool {
        self.different.is_empty() && self.missing.is_empty()
    }
}

/// What a run of `ro-import level-spawner` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedReport {
    /// In write order.
    pub tables: Vec<TableOutcome>,
    /// `<what>: <reason>`: actors, levels and rows that were not written.
    pub blocked: Vec<String>,
    /// Points whose actor the client no longer has; kept.
    pub removed: Vec<String>,
    /// `<owner>: <members>: <reason> (<n> values)`: what the seed does not read (no difference).
    pub dropped: Vec<String>,
}

impl SeedReport {
    pub(crate) fn of(plan: &Plan) -> Self {
        Self {
            tables: vec![
                TableOutcome::of("content.spawn_group", &plan.groups),
                TableOutcome::of("content.spawn_point", &plan.points),
                TableOutcome::of("content.spawn_point_entry", &plan.entries),
                TableOutcome::of("content.spawn_point_location", &plan.locations),
                TableOutcome::of("content.zone_spawn_group", &plan.zone_groups),
                TableOutcome::of("content.event_definition", &plan.events),
                TableOutcome::of("content.event_schedule", &plan.schedules),
                TableOutcome::of("content.event_spawn", &plan.spawns),
                TableOutcome::of("content.event_completion_reward", &plan.rewards),
            ],
            blocked: plan.blocked.clone(),
            removed: plan.removed.clone(),
            dropped: plan.dropped.clone(),
        }
    }

    /// Every table holds every seed row unchanged, nothing was blocked and no seeded actor was
    /// removed from the client.
    pub fn matches(&self) -> bool {
        self.tables.iter().all(TableOutcome::matches)
            && self.blocked.is_empty()
            && self.removed.is_empty()
    }

    /// The outcome of one table, by its name with schema.
    pub fn table(&self, table: &str) -> Option<&TableOutcome> {
        self.tables.iter().find(|t| t.table == table)
    }
}

impl fmt::Display for SeedReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for t in &self.tables {
            writeln!(
                f,
                "{}: {} seed row(s): {} unchanged, {} inserted; {} different and {} missing left unchanged; {} other row(s) kept",
                t.table,
                t.seed_rows,
                t.same,
                t.inserted,
                t.different.len(),
                t.missing.len(),
                t.kept.len()
            )?;
            for (label, lines) in [
                ("different", &t.different),
                ("missing", &t.missing),
                ("kept", &t.kept),
            ] {
                for line in lines {
                    writeln!(f, "  {label}: {line}")?;
                }
            }
        }
        for line in &self.dropped {
            writeln!(f, "dropped: {line}")?;
        }
        for line in &self.blocked {
            writeln!(f, "blocked: {line}")?;
        }
        for line in &self.removed {
            writeln!(f, "removed: {line}")?;
        }
        if self.matches() {
            writeln!(
                f,
                "the tables hold every seed row (operator values and additions are the operator's)"
            )
        } else {
            writeln!(
                f,
                "rows differ from the seed, are missing, blocked or removed (see above); the seed never changes or deletes a row: resolve them by hand"
            )
        }
    }
}
