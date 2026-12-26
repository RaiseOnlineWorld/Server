//! The event scripts of the server (Phase 7 Task 6): loaded at the boot, loaded again by the admin command
//! `event_reload` (`docs/tools/event-scripts.md`). The event service hands them to the instances.

use std::path::PathBuf;
use std::sync::Arc;

use ro_admin::CommandHandler;
use ro_content::Content;
use ro_game::world::event::service::EventDirectorHandle;
use ro_script::event::LuaEventSource;
use ro_script::{EventScriptDesk, ScriptError};
use ro_util::Clock;
use serde_json::{Value, json};

use crate::admin_commands::AuditLine;
use crate::logging::subsystem;

/// The admin command that loads the scripts again.
pub const EVENT_RELOAD_COMMAND: &str = "event_reload";

/// Loads the scripts of `folder` against the events of `content`, off the runtime's own threads.
///
/// # Errors
/// [`ScriptError`]: a broken file with its line, or the events registered not at all, twice or by a wrong
/// code.
pub async fn load_event_scripts(
    folder: PathBuf,
    content: &Content,
    clock: Arc<dyn Clock>,
) -> Result<(Arc<EventScriptDesk>, Arc<LuaEventSource>), ScriptError> {
    let codes = content
        .events
        .definitions()
        .map(|event| event.code.clone())
        .collect();
    let desk = Arc::new(EventScriptDesk::new(folder, codes, clock));
    let source = load(Arc::clone(&desk)).await?;
    let loaded = source.report();
    tracing::info!(
        target: subsystem::BOOT,
        files = loaded.files,
        events = loaded.events,
        special_events = loaded.special_events,
        "event scripts checked"
    );
    Ok((desk, source))
}

async fn load(desk: Arc<EventScriptDesk>) -> Result<Arc<LuaEventSource>, ScriptError> {
    match tokio::task::spawn_blocking(move || desk.load()).await {
        Ok(loaded) => loaded.map(Arc::new),
        Err(lost) => Err(ScriptError::Host(lost.to_string())),
    }
}

/// The handler of `event_reload`: no arguments. A broken file is named with its line, and nothing changes.
/// The running events go on with the new scripts and keep their scores, timers and numbers.
pub fn event_reload_handler(
    desk: Arc<EventScriptDesk>,
    events: EventDirectorHandle,
) -> CommandHandler {
    Arc::new(move |args| {
        let (desk, events) = (Arc::clone(&desk), events.clone());
        Box::pin(async move {
            let audit = AuditLine::new(EVENT_RELOAD_COMMAND, &args);
            let outcome = reload(desk, &events, &args).await;
            audit.write(&outcome);
            outcome
        })
    })
}

async fn reload(
    desk: Arc<EventScriptDesk>,
    events: &EventDirectorHandle,
    args: &[String],
) -> Result<Value, String> {
    if !args.is_empty() {
        return Err(format!("usage: {EVENT_RELOAD_COMMAND}"));
    }
    let source = load(desk)
        .await
        .map_err(|error| format!("nothing was changed: {error}"))?;
    let loaded = source.report();
    events
        .reload(source)
        .await
        .map_err(|error| error.to_string())?;
    Ok(json!({
        "files": loaded.files,
        "events": loaded.events,
        "special_events": loaded.special_events,
    }))
}
