//! New content in the running server (Phase 8 Task 22): the admin command [`RELOAD_COMMAND`] reads the
//! content again, and [`install`] hands it to the instances. The edits of a GM ([`crate::content_editor`])
//! take the same way with the content they loaded inside their own transaction.
//!
//! The instances take it at their next tick (`ro_game::instance`, `content.rs`), the login API with its next
//! request, the owners of the clans and of the market before their next message (`Owner::take_content`), the
//! clan windows and the marketplace's window with their next request ([`crate::social_services`]). What may not change while the server runs is refused ([`ReplaceRefused`]): a new import with
//! other items takes a deployment.

use std::sync::Arc;
use std::time::Duration;

use ro_admin::{AdminError, CommandRegistry};
use ro_content::{Content, ContentHandle, ReplaceRefused};
use serde_json::json;

use crate::content_editor::ContentDesk;
use crate::logging::subsystem;

/// Reads the content again from the database.
pub const RELOAD_COMMAND: &str = "reload_content";

/// How often it is looked whether the last instance has let go of the old content, and how often at most.
/// An instance takes a tick; one that hangs is not waited for.
const FREE_EVERY: Duration = Duration::from_secs(1);
const FREE_TRIES: u32 = 60;

/// Makes `content` the server's content and frees the old one once every instance has moved on. Returns at
/// once; must be called inside the tokio runtime, never by two callers at a time.
///
/// # Errors
/// [`ReplaceRefused`]; nothing changed then.
pub fn install(handle: &ContentHandle, content: Content) -> Result<(), ReplaceRefused> {
    handle.replace(content)?;
    tokio::spawn(free_when_let_go(handle.clone()));
    Ok(())
}

/// Frees the replaced content on a thread that may take its time.
async fn free_when_let_go(handle: ContentHandle) {
    for _ in 0..FREE_TRIES {
        tokio::time::sleep(FREE_EVERY).await;
        let handle = handle.clone();
        match tokio::task::spawn_blocking(move || handle.free_retired()).await {
            Ok(0) => return,
            Ok(_) => {}
            Err(error) => {
                tracing::error!(target: subsystem::DB, %error, "old content not freed");
                return;
            }
        }
    }
    tracing::warn!(
        target: subsystem::DB,
        "an instance still holds old content: it does not tick any more"
    );
}

/// Logs what the load made of the values GMs edited: one line for all in force, one error for each that was
/// set aside. The imported value applies there and the server runs, but a GM has to look at it.
pub fn log_edits(content: &Content) {
    let edits = &content.edits;
    if !edits.applied.is_empty() {
        tracing::info!(
            target: subsystem::BOOT,
            in_force = edits.applied.len(),
            "values edited by GMs lie over the imported ones"
        );
    }
    for aside in &edits.set_aside {
        tracing::error!(
            target: subsystem::BOOT,
            edit = %aside,
            "an edited value is set aside, the imported one applies"
        );
    }
}

/// Reads the content again from the database, off any tick, and hands it to the instances, which take it at
/// their next tick (the admin command [`RELOAD_COMMAND`] and a GM's `/ReLoadMagic`, K371). One at a time with
/// the content editor.
///
/// # Errors
/// A text that says why nothing changed.
pub(crate) async fn reload(desk: &ContentDesk) -> Result<serde_json::Value, String> {
    let Ok(_alone) = desk.alone.try_lock() else {
        return Err("the content is being loaded or edited already".to_owned());
    };
    let content = ro_content::load_content(&desk.pool)
        .await
        .map_err(|e| format!("not loaded, nothing changed: {e}"))?;
    let counts = format!("{:?}", content.counts());
    log_edits(&content);
    let edits = content.edits.applied.len();
    let aside = content.edits.set_aside.iter();
    let set_aside: Vec<String> = aside.map(ToString::to_string).collect();
    install(&desk.handle, content).map_err(|e| format!("refused, nothing changed: {e}"))?;
    tracing::warn!(target: subsystem::DB, "content loaded again by command");
    Ok(json!({
        "reloaded": true,
        "counts": counts,
        "edits": edits,
        "set_aside": set_aside,
    }))
}

/// Registers [`RELOAD_COMMAND`].
///
/// # Errors
/// The name is registered already.
pub fn register_reload(
    registry: &mut CommandRegistry,
    desk: &ContentDesk,
) -> Result<(), AdminError> {
    let desk = desk.clone();
    registry.register(
        RELOAD_COMMAND,
        Arc::new(move |_| {
            let desk = desk.clone();
            Box::pin(async move { reload(&desk).await })
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_content::test_support::ContentBuilder;
    use ro_util::ClientBuild;

    fn content() -> Content {
        ContentBuilder::new(ClientBuild::new(ro_protocol::CLIENT_BUILD).unwrap())
            .build()
            .unwrap()
    }

    /// The old content lives as long as an instance works with it, and not longer.
    #[tokio::test]
    async fn the_old_content_goes_once_the_last_instance_took_the_new_one() {
        let handle = ContentHandle::new(content());
        let held = handle.snapshot();
        let old = Arc::downgrade(&held);
        install(&handle, content()).unwrap();
        assert!(handle.newer_than(&held).is_some());
        assert_eq!(handle.free_retired(), 1);
        drop(held);
        let gone = async {
            while old.upgrade().is_some() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), gone)
            .await
            .expect("it is freed");
    }
}
