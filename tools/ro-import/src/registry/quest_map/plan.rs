//! Rules 1 to 4 and 6 to 10 of the quest id registry (`quest_map.md` section 4), without a database:
//! from the registry rows, the paths of the build and the declarations to the new registry rows.
//! Rule 5 (referenced removals) and the progress check of rule 9 need the database; the plan lists
//! the paths and hash changes they have to check.

use std::collections::{BTreeMap, BTreeSet};

use super::declarations::Declarations;
use super::input::BuildPaths;

/// New ids are listed path by path up to this count; above it the report gives the count and range.
const LISTED_NEW_IDS: usize = 20;

/// A row of `content.quest_map`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MapRow {
    pub quest_id: i32,
    pub quest_path: String,
    pub name: Option<String>,
    pub quest_hash: Option<i32>,
    pub quest_nation: Option<i16>,
    pub first_build: String,
    pub last_seen_build: String,
    pub removed_in_build: Option<String>,
}

/// A row of `content.quest_map_former_path`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FormerPath {
    pub quest_path: String,
    pub quest_id: i32,
    pub replaced_in_build: String,
}

/// The registry before the step.
#[derive(Debug, Clone, Default)]
pub(crate) struct State {
    pub rows: Vec<MapRow>,
    pub former: Vec<FormerPath>,
    /// `is_account_quest` of the quests of the last import, by path (for the report).
    pub account_quest: BTreeMap<String, bool>,
}

/// A current path that is not in the build (set M of rule 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Missing {
    pub quest_id: i32,
    pub path: String,
    /// The reason of its `[[remove]]` declaration; a declared removal is never blocked.
    pub declared: Option<String>,
    /// Paths of the build with the same name, hash and nation (rule 4).
    pub candidates: Vec<String>,
}

/// A QuestHash that changes (rule 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HashChange {
    pub quest_id: i32,
    pub old: i32,
    pub new: i32,
}

/// What the step will write, and what it must check first.
#[derive(Debug, Clone, Default)]
pub(crate) struct Plan {
    /// Every row after the step, by id.
    pub rows: Vec<MapRow>,
    pub former_added: Vec<FormerPath>,
    pub missing: Vec<Missing>,
    pub hash_changes: Vec<HashChange>,
    /// Rule 10.
    pub report: Vec<String>,
}

/// Applies the rules to `state` for the paths of `build`. An error is a declaration that does not fit
/// the registry or the build, or a former path that comes back undeclared.
pub(crate) fn plan(
    state: &State,
    build: &str,
    paths: &BuildPaths,
    declarations: &Declarations,
) -> Result<Plan, String> {
    let mut plan = Plan {
        rows: state.rows.clone(),
        ..Plan::default()
    };
    apply_moves(&mut plan, build, paths, declarations)?;

    // Rule 2.
    let current: BTreeSet<&str> = plan.rows.iter().map(|r| r.quest_path.as_str()).collect();
    let new_paths: Vec<String> = paths
        .keys()
        .filter(|p| !current.contains(p.as_str()))
        .cloned()
        .collect();
    check_new_paths(state, &plan, &new_paths, declarations)?;
    plan.missing = missing(&plan, paths, &new_paths, declarations);
    if let Some(stray) = declarations
        .removes
        .iter()
        .find(|r| !plan.missing.iter().any(|m| m.path == r.path))
    {
        return Err(format!(
            "[[remove]] `{}` is no current path that is missing from this build",
            stray.path
        ));
    }

    // Rule 6.
    for m in &plan.missing {
        let reason = m.declared.as_deref().unwrap_or("not referenced");
        plan.report.push(format!(
            "removed: {} (quest_id {}; {reason})",
            m.path, m.quest_id
        ));
        for candidate in &m.candidates {
            plan.report
                .push(format!("move candidate: {} -> {candidate}", m.path));
        }
    }
    let removed: BTreeSet<i32> = plan.missing.iter().map(|m| m.quest_id).collect();
    for row in plan
        .rows
        .iter_mut()
        .filter(|r| removed.contains(&r.quest_id))
    {
        row.removed_in_build = Some(build.to_owned());
    }

    refresh(&mut plan, build, paths);
    add_new_ids(&mut plan, build, paths, &new_paths)?;
    report_quests(&mut plan, state, paths);
    Ok(plan)
}

/// Rule 1: declared moves, all against the registry before the step.
fn apply_moves(
    plan: &mut Plan,
    build: &str,
    paths: &BuildPaths,
    declarations: &Declarations,
) -> Result<(), String> {
    let mut froms = BTreeSet::new();
    let mut tos = BTreeSet::new();
    for declared in &declarations.moves {
        let (from, to) = (&declared.from, &declared.to);
        if !froms.insert(from) || !tos.insert(to) {
            return Err(format!(
                "the move {from} -> {to} repeats a path of another move"
            ));
        }
        if paths.contains_key(from) {
            return Err(format!(
                "move {from} -> {to}: `{from}` is still in the build; a copy is not a move (the new path gets a new id)"
            ));
        }
        if !paths.contains_key(to) {
            return Err(format!("move {from} -> {to}: `{to}` is not in the build"));
        }
        if plan.rows.iter().any(|r| r.quest_path == *to) {
            return Err(format!(
                "move {from} -> {to}: `{to}` is the path of another quest id"
            ));
        }
    }
    for declared in &declarations.moves {
        let row = plan
            .rows
            .iter_mut()
            .find(|r| r.quest_path == declared.from)
            .ok_or_else(|| {
                format!(
                    "move {} -> {}: `{}` is the path of no quest id",
                    declared.from, declared.to, declared.from
                )
            })?;
        row.quest_path.clone_from(&declared.to);
        row.removed_in_build = None;
        plan.former_added.push(FormerPath {
            quest_path: declared.from.clone(),
            quest_id: row.quest_id,
            replaced_in_build: build.to_owned(),
        });
        plan.report.push(format!(
            "moved: {} -> {} (quest_id {})",
            declared.from, declared.to, row.quest_id
        ));
    }
    Ok(())
}

/// Rule 3, the `[[new]]` declarations, and paths that differ from a registry path only in case.
fn check_new_paths(
    state: &State,
    plan: &Plan,
    new_paths: &[String],
    declarations: &Declarations,
) -> Result<(), String> {
    let declared_new: BTreeSet<&str> = declarations.news.iter().map(|n| n.path.as_str()).collect();
    if let Some(stray) = declared_new
        .iter()
        .find(|p| !new_paths.iter().any(|n| n == *p))
    {
        return Err(format!("[[new]] `{stray}` is no new path of this build"));
    }
    let former: BTreeSet<String> = state
        .former
        .iter()
        .map(|f| f.quest_path.to_lowercase())
        .collect();
    let mut lower: BTreeSet<String> = plan
        .rows
        .iter()
        .map(|r| r.quest_path.to_lowercase())
        .collect();
    for path in new_paths {
        if former.contains(&path.to_lowercase()) && !declared_new.contains(path.as_str()) {
            return Err(format!(
                "`{path}` was the path of a moved quest and comes back undeclared: declare a [[move]] to it or [[new]]"
            ));
        }
        if !lower.insert(path.to_lowercase()) {
            return Err(format!(
                "`{path}` differs from another quest path only in case"
            ));
        }
    }
    Ok(())
}

/// Rule 2 (set M) with the candidates of rule 4 and the `[[remove]]` declarations.
fn missing(
    plan: &Plan,
    paths: &BuildPaths,
    new_paths: &[String],
    declarations: &Declarations,
) -> Vec<Missing> {
    let mut missing = Vec::new();
    for row in &plan.rows {
        if row.removed_in_build.is_some() || paths.contains_key(&row.quest_path) {
            continue;
        }
        let candidates = new_paths
            .iter()
            .filter(|n| {
                paths.get(*n).and_then(Option::as_ref).is_some_and(|a| {
                    row.name.as_deref() == Some(a.name.as_str())
                        && row.quest_hash == Some(a.quest_hash)
                        && row.quest_nation == Some(a.quest_nation)
                })
            })
            .cloned()
            .collect();
        let declared = declarations
            .removes
            .iter()
            .find(|r| r.path == row.quest_path)
            .map(|r| r.reason.clone());
        missing.push(Missing {
            quest_id: row.quest_id,
            path: row.quest_path.clone(),
            declared,
            candidates,
        });
    }
    missing
}

/// Rules 7 and 9: paths of the build come back and get the copies of their asset.
fn refresh(plan: &mut Plan, build: &str, paths: &BuildPaths) {
    for row in &mut plan.rows {
        let Some(asset) = paths.get(&row.quest_path) else {
            continue;
        };
        if let Some(removed) = row.removed_in_build.take() {
            plan.report.push(format!(
                "returned: {} (quest_id {}, removed in {removed})",
                row.quest_path, row.quest_id
            ));
        }
        build.clone_into(&mut row.last_seen_build);
        let Some(asset) = asset else {
            continue;
        };
        if let Some(old) = row.quest_hash.filter(|old| *old != asset.quest_hash) {
            plan.hash_changes.push(HashChange {
                quest_id: row.quest_id,
                old,
                new: asset.quest_hash,
            });
            plan.report.push(format!(
                "quest_hash changed: {} (quest_id {}) {old} -> {}",
                row.quest_path, row.quest_id, asset.quest_hash
            ));
        }
        row.name = Some(asset.name.clone());
        row.quest_hash = Some(asset.quest_hash);
        row.quest_nation = Some(asset.quest_nation);
    }
}

/// Rule 8: new paths in UTF-8 byte order get the next ids.
fn add_new_ids(
    plan: &mut Plan,
    build: &str,
    paths: &BuildPaths,
    new_paths: &[String],
) -> Result<(), String> {
    let mut next = plan.rows.iter().map(|r| r.quest_id).max().unwrap_or(0);
    let first = next.checked_add(1);
    for path in new_paths {
        next = next
            .checked_add(1)
            .ok_or_else(|| "no quest_id is left in the integer range".to_owned())?;
        let asset = paths.get(path).and_then(Option::as_ref);
        if new_paths.len() <= LISTED_NEW_IDS {
            plan.report.push(format!("new: {path} (quest_id {next})"));
        }
        plan.rows.push(MapRow {
            quest_id: next,
            quest_path: path.clone(),
            name: asset.map(|a| a.name.clone()),
            quest_hash: asset.map(|a| a.quest_hash),
            quest_nation: asset.map(|a| a.quest_nation),
            first_build: build.to_owned(),
            last_seen_build: build.to_owned(),
            removed_in_build: None,
        });
    }
    if let (Some(first), true) = (first, new_paths.len() > LISTED_NEW_IDS) {
        plan.report.push(format!(
            "new: {} quest ids ({first} .. {next}), in the byte order of their paths",
            new_paths.len()
        ));
    }
    Ok(())
}

/// Rule 10, the quest facts: quests whose lock quest is not in the build, and quests whose
/// `is_account_quest` changed since the last import; and the summary line.
fn report_quests(plan: &mut Plan, state: &State, paths: &BuildPaths) {
    for (path, asset) in paths {
        let Some(asset) = asset else {
            continue;
        };
        // K74: the dependent quest stays; a lock quest without asset (gone, or named only by a
        // registration) can never be completed, so the operator has to see it.
        let without_asset = |lock: &&String| !paths.get(*lock).is_some_and(Option::is_some);
        if let Some(lock) = asset.lock_path.as_ref().filter(without_asset) {
            plan.report.push(format!(
                "lock quest removed: {path} needs {lock}, which has no quest asset in this build"
            ));
        }
        if let Some(before) = state
            .account_quest
            .get(path)
            .filter(|b| **b != asset.is_account_quest)
        {
            plan.report.push(format!(
                "is_account_quest changed: {path} {before} -> {}",
                asset.is_account_quest
            ));
        }
    }
    let new = plan.rows.len().saturating_sub(state.rows.len());
    plan.report.push(format!(
        "{} paths in the build: {new} new, {} removed, {} moved, {} quest ids in all",
        paths.len(),
        plan.missing.len(),
        plan.former_added.len(),
        plan.rows.len()
    ));
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
