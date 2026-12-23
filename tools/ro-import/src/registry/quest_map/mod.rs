//! The registry step of `content.quest_map` (K50, `docs/data/tables/quest_map.md` section 4): our
//! quest numbers for the quest asset paths of every build. The only writer of `content.quest_map` and
//! `content.quest_map_former_path`; it never deletes a row.

mod declarations;
mod input;
mod plan;
mod store;

use super::{BoxFuture, RegistryStep, StepContext};
use crate::error::ImportError;

/// The registry table.
pub(crate) const TABLE: &str = "content.quest_map";
/// The history of declared moves, which the same step writes; its rows never block a removal.
const FORMER_PATH_TABLE: &str = "content.quest_map_former_path";

/// The step, as `RegistrySteps::builtin` registers it.
pub(crate) const STEP: RegistryStep = RegistryStep {
    table: TABLE,
    id_column: "quest_id",
    lookup_column: "quest_path",
    inputs: &[input::QUEST_ASSETS, input::QUEST_MANAGER],
    run,
};

/// A registry error of this step.
fn problem(problem: String) -> ImportError {
    ImportError::Registry {
        table: TABLE.to_owned(),
        problem,
    }
}

fn run(context: StepContext<'_>) -> BoxFuture<'_, Result<(), ImportError>> {
    Box::pin(step(context))
}

async fn step(context: StepContext<'_>) -> Result<(), ImportError> {
    let build = context.build.as_str().to_owned();
    // The two input files (about 7 MB) and the declaration file are read off the async threads.
    let (paths, declarations) = tokio::task::spawn_blocking({
        let snapshot = context.snapshot.clone();
        let files = context.files.to_vec();
        let extractors = context.extractors.clone();
        let root = context.repository_root.to_owned();
        let build = build.clone();
        move || {
            let paths = input::read(&snapshot, &files, &extractors)?;
            let declarations = declarations::read(&root, &build)?;
            Ok::<_, ImportError>((paths, declarations))
        }
    })
    .await
    .map_err(|e| ImportError::Internal(format!("reading the quest paths stopped: {e}")))??;

    let conn = context.conn;
    store::lock(conn).await?;
    let state = store::load(conn).await?;
    let mut plan = plan::plan(&state, &build, &paths, &declarations).map_err(problem)?;

    // Rule 5: an undeclared removal of a path that rows still refer to stops the import.
    let mut not_blocking = context.synced_tables.to_vec();
    not_blocking.push(FORMER_PATH_TABLE.to_owned());
    for missing in plan.missing.iter().filter(|m| m.declared.is_none()) {
        let (tables, rows) = store::references(conn, missing.quest_id, &not_blocking).await?;
        if rows > 0 {
            return Err(ImportError::QuestMapBlocked {
                path: missing.path.clone(),
                tables,
                rows,
                candidates: missing.candidates.clone(),
            });
        }
    }
    // Rule 9: progress rows keep the hash they were accepted with.
    for change in &plan.hash_changes {
        if store::progress_rows_with_hash(conn, change.quest_id, change.old).await? > 0 {
            return Err(ImportError::QuestHashChanged {
                quest_id: change.quest_id,
                old: change.old,
                new: change.new,
            });
        }
    }
    let removed: Vec<i32> = plan.missing.iter().map(|m| m.quest_id).collect();
    let open = store::open_progress_rows(conn, &removed).await?;
    if open > 0 {
        plan.report.push(format!(
            "{open} open progress row(s) of removed quests; the server closes them when the character loads"
        ));
    }
    store::write(conn, &state, &plan).await?;
    context.report.extend(plan.report);
    Ok(())
}
