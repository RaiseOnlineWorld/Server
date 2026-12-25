//! The quest scripts of the server (Phase 5 Task 12b): loaded at the boot, loaded again by the admin
//! command `reloadlua` (`docs/tools/scripts.md`). The scripts in use are kept by [`ro_script::ScriptDesk`],
//! which every instance follows.

use std::path::PathBuf;
use std::sync::Arc;

use ro_admin::CommandHandler;
use ro_content::Content;
use ro_script::{QuestIndex, ScriptDesk, ScriptError, ScriptLimits};
use ro_util::Clock;
use serde_json::{Value, json};

use crate::admin_commands::AuditLine;

/// The admin command that loads the scripts again.
pub const RELOAD_COMMAND: &str = "reloadlua";

/// Loads the scripts of `folder` against the quests and items of `content`, off the runtime's own threads.
///
/// # Errors
/// [`ScriptError`]: a broken file with its line, or the quests registered not at all, twice or by a wrong
/// key.
pub async fn load_quest_scripts(
    folder: PathBuf,
    content: Arc<Content>,
    clock: Arc<dyn Clock>,
) -> Result<Arc<ScriptDesk>, ScriptError> {
    load_quest_scripts_with(folder, content, clock, ScriptLimits::default()).await
}

/// [`load_quest_scripts`] under `limits`: the server's `[quest_script_limits]` (P9-294).
///
/// # Errors
/// As [`load_quest_scripts`]; limits that do not fit together are refused by the desk.
pub async fn load_quest_scripts_with(
    folder: PathBuf,
    content: Arc<Content>,
    clock: Arc<dyn Clock>,
    limits: ScriptLimits,
) -> Result<Arc<ScriptDesk>, ScriptError> {
    let loaded = tokio::task::spawn_blocking(move || {
        let index = QuestIndex::of(&content)?;
        ScriptDesk::load(folder, index, limits, clock)
    });
    match loaded.await {
        Ok(desk) => desk.map(Arc::new),
        Err(lost) => Err(ScriptError::Host(lost.to_string())),
    }
}

/// The handler of `reloadlua`: no arguments. It answers with what is in use now; the instances take it over
/// at the start of one of their next ticks. A broken file is named with its line, and nothing changes.
///
/// The work runs to its end even when the admin API's time limit cuts the answer off; the log says how it
/// ended.
pub fn reload_handler(desk: Arc<ScriptDesk>) -> CommandHandler {
    Arc::new(move |args| {
        let desk = Arc::clone(&desk);
        Box::pin(async move {
            let audit = AuditLine::new(RELOAD_COMMAND, &args);
            let outcome = reload(desk, &args).await;
            audit.write(&outcome);
            outcome
        })
    })
}

async fn reload(desk: Arc<ScriptDesk>, args: &[String]) -> Result<Value, String> {
    if !args.is_empty() {
        return Err(format!("usage: {RELOAD_COMMAND}"));
    }
    match tokio::task::spawn_blocking(move || desk.reload()).await {
        Ok(Ok(report)) => Ok(json!({
            "version": report.version,
            "files": report.files,
            "quests": report.quests,
            "special_quests": report.special_quests,
            "applies": "in every instance at the start of one of its next ticks",
        })),
        Ok(Err(error)) => Err(format!("nothing was changed: {error}")),
        Err(lost) => Err(format!("nothing was changed, the reload broke off: {lost}")),
    }
}
