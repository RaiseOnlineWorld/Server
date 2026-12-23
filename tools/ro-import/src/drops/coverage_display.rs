//! How the report `drop_coverage` is printed: per owner kind the sections of `monster_drop_slot.md` 2e,
//! each with its count line and one line per owner.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::coverage::{Coverage, DropCoverage};

/// Names of the owners and lots of one kind in the printed report.
struct Words {
    title: &'static str,
    owner: &'static str,
    owners: &'static str,
    lots: &'static str,
    unused: &'static str,
    unnamed: &'static str,
}

const MONSTERS: Words = Words {
    title: "monsters",
    owner: "npc",
    owners: "monster(s)",
    lots: "slot(s)",
    unused: "drop table(s) used by no monster",
    unnamed: "group(s) named by no slot",
};

const CHESTS: Words = Words {
    title: "chests",
    owner: "chest",
    owners: "chest(s)",
    lots: "candidate(s)",
    unused: "chest(s) with candidates but no display list",
    unnamed: "group(s) named by no candidate",
};

fn joined<'a>(values: impl IntoIterator<Item = &'a i32>) -> String {
    values
        .into_iter()
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn items_per_owner(
    f: &mut fmt::Formatter<'_>,
    words: &Words,
    label: &str,
    map: &BTreeMap<i32, BTreeSet<i32>>,
) -> fmt::Result {
    let items: usize = map.values().map(BTreeSet::len).sum();
    writeln!(
        f,
        "  {label}: {} {}, {items} item(s)",
        map.len(),
        words.owners
    )?;
    for (owner, items) in map {
        writeln!(f, "    {} {owner}: {}", words.owner, joined(items))?;
    }
    Ok(())
}

fn section(f: &mut fmt::Formatter<'_>, words: &Words, c: &Coverage) -> fmt::Result {
    writeln!(
        f,
        "drop_coverage {}: {} with a display list",
        words.title, c.listed
    )?;
    items_per_owner(f, words, "shown, cannot drop", &c.shown_cannot_drop)?;
    items_per_owner(f, words, "drops, not shown", &c.drops_not_shown)?;
    writeln!(
        f,
        "  attribute differences: {} {}",
        c.attribute_differences.len(),
        words.owners
    )?;
    for (owner, differences) in &c.attribute_differences {
        for d in differences {
            let list = |set: &BTreeSet<_>| {
                set.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            writeln!(
                f,
                "    {} {owner} item {}: shown {} | given {}",
                words.owner,
                d.item_id,
                list(&d.shown),
                list(&d.given)
            )?;
        }
    }
    let unrated: usize = c.without_chance.values().map(|u| u.unrated).sum();
    writeln!(
        f,
        "  without chance: {} {}, {unrated} {}",
        c.without_chance.len(),
        words.owners,
        words.lots
    )?;
    for (owner, u) in &c.without_chance {
        writeln!(
            f,
            "    {} {owner}: {} of {} {}",
            words.owner, u.unrated, u.lots, words.lots
        )?;
    }
    writeln!(
        f,
        "  no drop table: {} {}: {}",
        c.no_drop_table.len(),
        words.owners,
        joined(&c.no_drop_table)
    )?;
    let rows: usize = c.missing_pools.values().sum();
    writeln!(
        f,
        "  pools named by the display list but missing in the client: {} pool(s), {rows} row(s)",
        c.missing_pools.len()
    )?;
    for (pool, rows) in &c.missing_pools {
        writeln!(f, "    pool {pool}: {rows} row(s)")?;
    }
    writeln!(
        f,
        "  orphans: {} {}, {} {}, {} group(s) without members",
        c.unused_drop_tables.len(),
        words.unused,
        c.unnamed_groups.len(),
        words.unnamed,
        c.empty_groups.len()
    )?;
    writeln!(f, "    {}: {}", words.unused, joined(&c.unused_drop_tables))?;
    writeln!(f, "    {}: {}", words.unnamed, joined(&c.unnamed_groups))?;
    writeln!(
        f,
        "    group(s) without members: {}",
        joined(&c.empty_groups)
    )?;
    if !c.weights.is_empty() {
        writeln!(f, "  weights: {} {}", c.weights.len(), words.owners)?;
        for (owner, w) in &c.weights {
            writeln!(
                f,
                "    {} {owner}: {} weighted (sum {}), {} percent, {} {}",
                words.owner, w.weighted, w.weight_sum, w.percent, w.candidates, words.lots
            )?;
        }
    }
    Ok(())
}

/// The counts of [`DropCoverage`] that `ro-import report` prints: who drops something and who does not.
pub struct DropSummary<'a>(&'a DropCoverage);

impl DropCoverage {
    /// The short form for `ro-import report`; the full report is `ro-import drop-coverage`.
    pub fn summary(&self) -> DropSummary<'_> {
        DropSummary(self)
    }
}

impl fmt::Display for DropSummary<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (words, c) in [(&MONSTERS, &self.0.monsters), (&CHESTS, &self.0.chests)] {
            writeln!(
                f,
                "drop coverage, {}: {} with drop rows, {} without: {}",
                words.title,
                c.with_lots.len(),
                c.without_lots.len(),
                joined(&c.without_lots)
            )?;
        }
        Ok(())
    }
}

impl fmt::Display for DropCoverage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        section(f, &MONSTERS, &self.monsters)?;
        section(f, &CHESTS, &self.chests)
    }
}
