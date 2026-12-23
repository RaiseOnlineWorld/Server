//! The order of linked tables.

use std::collections::BTreeSet;

use super::catalog::ForeignKey;
use crate::error::ImportError;
use crate::ident::TableName;

/// Splits `tables` into groups that are linked by foreign keys. Within a group a table comes after the
/// tables it refers to; groups are sorted by their first table name. A reference of a table to itself
/// does not matter here. The result holds positions in `tables`.
pub(crate) fn groups(
    tables: &[&TableName],
    foreign_keys: &[ForeignKey],
) -> Result<Vec<Vec<usize>>, ImportError> {
    // (child, parent)
    let links: BTreeSet<(usize, usize)> = foreign_keys
        .iter()
        .filter_map(|fk| {
            let child = tables.iter().position(|t| fk.belongs_to(t))?;
            let parent = tables.iter().position(|t| fk.refers_to(t))?;
            (child != parent).then_some((child, parent))
        })
        .collect();

    let mut by_name: Vec<usize> = (0..tables.len()).collect();
    by_name.sort_by_key(|&i| tables.get(i));
    let mut left: BTreeSet<usize> = by_name.iter().copied().collect();
    let mut groups = Vec::new();
    for &start in &by_name {
        if !left.contains(&start) {
            continue;
        }
        let group = linked_with(start, &links);
        left.retain(|i| !group.contains(i));
        let names_first: Vec<usize> = by_name
            .iter()
            .copied()
            .filter(|i| group.contains(i))
            .collect();
        groups.push(parents_first(names_first, &links, tables)?);
    }
    Ok(groups)
}

/// All tables reachable over links in either direction.
fn linked_with(start: usize, links: &BTreeSet<(usize, usize)>) -> BTreeSet<usize> {
    let mut group = BTreeSet::from([start]);
    loop {
        let before = group.len();
        for &(a, b) in links {
            if group.contains(&a) || group.contains(&b) {
                group.extend([a, b]);
            }
        }
        if group.len() == before {
            return group;
        }
    }
}

fn parents_first(
    mut waiting: Vec<usize>,
    links: &BTreeSet<(usize, usize)>,
    tables: &[&TableName],
) -> Result<Vec<usize>, ImportError> {
    let mut ordered = Vec::with_capacity(waiting.len());
    while !waiting.is_empty() {
        let waits = |table: usize, others: &[usize]| {
            links
                .iter()
                .any(|&(child, parent)| child == table && others.contains(&parent))
        };
        let Some(next) = waiting.iter().position(|&t| !waits(t, &waiting)) else {
            // Tables that only depend on the cycle are not part of it.
            while let Some(outside) = waiting.iter().position(|&t| {
                !links
                    .iter()
                    .any(|&(child, parent)| parent == t && waiting.contains(&child))
            }) {
                waiting.remove(outside);
            }
            return Err(ImportError::DependencyCycle(
                waiting
                    .iter()
                    .filter_map(|&i| tables.get(i))
                    .map(ToString::to_string)
                    .collect(),
            ));
        };
        ordered.push(waiting.remove(next));
    }
    Ok(ordered)
}
