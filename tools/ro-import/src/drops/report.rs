//! What a copy did, table by table, and how it is printed.

use std::fmt;

use super::diff::{CopyPlan, SeedRow, TablePlan};

/// What the copy did to one operator table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableOutcome {
    /// With its schema.
    pub table: &'static str,
    /// Rows the client lists translate to.
    pub seed_rows: usize,
    /// Rows whose copied columns already equal the client lists.
    pub same: usize,
    pub inserted: usize,
    /// Rows whose copied columns were replaced (`--overwrite`), operator values kept.
    pub replaced: usize,
    /// `<key>: table <value>, client lists <value>`, left unchanged (no `--overwrite`).
    pub left_different: Vec<String>,
    /// `<key>: <client value>`, rows of a known owner that the table lacks, not written (no
    /// `--overwrite`).
    pub left_missing: Vec<String>,
    /// `<key>: <reason>`, not written.
    pub blocked: Vec<String>,
    /// `<key>: <value>`, table rows that are not in the client lists; never touched.
    pub kept_extra: Vec<String>,
}

impl TableOutcome {
    pub(crate) fn of<R: SeedRow>(
        table: &'static str,
        plan: &TablePlan<R>,
        overwrite: bool,
    ) -> Self {
        let line = |r: &R| {
            let copied = r.describe_copied();
            if copied.is_empty() {
                r.describe_key()
            } else {
                format!("{}: {copied}", r.describe_key())
            }
        };
        let (left_different, left_missing) = if overwrite {
            (Vec::new(), Vec::new())
        } else {
            (
                plan.diff
                    .different
                    .iter()
                    .map(|c| {
                        format!(
                            "{}: table {}, client lists {}",
                            c.existing.describe_key(),
                            c.existing.describe_copied(),
                            c.replacement.describe_copied()
                        )
                    })
                    .collect(),
                plan.diff.missing.iter().map(line).collect(),
            )
        };
        Self {
            table,
            seed_rows: plan
                .diff
                .same
                .saturating_add(plan.diff.new.len())
                .saturating_add(plan.diff.missing.len())
                .saturating_add(plan.diff.different.len()),
            same: plan.diff.same,
            inserted: plan.inserted(),
            replaced: plan.replaced(),
            left_different,
            left_missing,
            blocked: plan
                .blocked
                .iter()
                .map(|(r, reason)| format!("{}: {reason}", r.describe_key()))
                .collect(),
            kept_extra: plan.diff.extra.iter().map(line).collect(),
        }
    }

    /// The table equals the client lists in every copied column (extra rows aside).
    pub fn matches(&self) -> bool {
        self.left_different.is_empty() && self.left_missing.is_empty() && self.blocked.is_empty()
    }
}

/// What a copy did (`ro-import copy-drops`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyReport {
    pub overwrite: bool,
    /// In write order: monster groups, members, drop tables, slots, chest groups, members, candidates.
    pub tables: Vec<TableOutcome>,
    /// `npc X uses drop table T (operator link); not compared`: monsters of the client lists that the
    /// operator pointed at another drop table. Not a difference.
    pub operator_links: Vec<String>,
}

impl CopyReport {
    pub(crate) fn of(plan: &CopyPlan, overwrite: bool) -> Self {
        Self {
            overwrite,
            operator_links: plan
                .operator_links
                .iter()
                .map(|(npc, table)| {
                    format!("npc {npc} uses drop table {table} (operator link); not compared")
                })
                .collect(),
            tables: vec![
                TableOutcome::of(
                    "content.monster_drop_group",
                    &plan.monster_groups,
                    overwrite,
                ),
                TableOutcome::of(
                    "content.monster_drop_group_item",
                    &plan.monster_members,
                    overwrite,
                ),
                TableOutcome::of("content.monster_drop_table", &plan.links, overwrite),
                TableOutcome::of("content.monster_drop_slot", &plan.slots, overwrite),
                TableOutcome::of(
                    "content.exchange_reward_group",
                    &plan.chest_groups,
                    overwrite,
                ),
                TableOutcome::of(
                    "content.exchange_reward_group_item",
                    &plan.chest_members,
                    overwrite,
                ),
                TableOutcome::of("content.exchange_reward", &plan.candidates, overwrite),
            ],
        }
    }

    /// Every operator table equals the client lists in its copied columns after the copy.
    pub fn matches(&self) -> bool {
        self.tables.iter().all(TableOutcome::matches)
    }

    /// The outcome of one table, by its name with schema.
    pub fn table(&self, table: &str) -> Option<&TableOutcome> {
        self.tables.iter().find(|t| t.table == table)
    }
}

impl fmt::Display for CopyReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for t in &self.tables {
            writeln!(
                f,
                "{}: {} row(s) from the client lists: {} unchanged, {} inserted, {} replaced; {} different and {} missing left unchanged, {} blocked; {} other row(s) kept",
                t.table,
                t.seed_rows,
                t.same,
                t.inserted,
                t.replaced,
                t.left_different.len(),
                t.left_missing.len(),
                t.blocked.len(),
                t.kept_extra.len()
            )?;
            for (label, lines) in [
                ("different", &t.left_different),
                ("missing", &t.left_missing),
                ("blocked", &t.blocked),
                ("kept", &t.kept_extra),
            ] {
                for line in lines {
                    writeln!(f, "  {label}: {line}")?;
                }
            }
        }
        for line in &self.operator_links {
            writeln!(f, "{line}")?;
        }
        if self.matches() {
            writeln!(
                f,
                "the operator tables hold every row of the client lists (chances, weights and conditions are the operator's)"
            )
        } else if self.overwrite {
            writeln!(
                f,
                "blocked rows were not written: fix them by hand (see above)"
            )
        } else {
            writeln!(
                f,
                "rows differ from the client lists and were left unchanged; `--overwrite` replaces their copied columns and writes the missing rows (operator values are kept)"
            )
        }
    }
}
