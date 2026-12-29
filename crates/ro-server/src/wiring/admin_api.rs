//! The admin views of World and the `shutdown` command (P9-411: moved from `wiring.rs`).

use super::*;

/// Registers the admin views of World (`GET /sessions`, `GET /world/instances`), the
/// `shutdown` command, which requests the same shutdown as a signal (K94 P8), and the view and
/// commands of the game-server rows ([`crate::game_server_admin`], K116; this process runs
/// `own_server` in `mode`).
///
/// # Errors
/// A name or view that is already registered.
pub fn register_admin(
    registry: &mut CommandRegistry,
    world: &WorldHandle,
    latch: &ShutdownLatch,
    pool: &PgPool,
    own_server: i32,
    mode: Mode,
) -> Result<(), AdminError> {
    register_game_server_admin(registry, pool, own_server, mode)?;
    let sessions = world.clone();
    registry.register_view(
        View::Sessions,
        Arc::new(move |_| {
            let world = sessions.clone();
            Box::pin(async move {
                let overview = world.overview().await.map_err(|e| e.to_string())?;
                serde_json::to_value(overview.sessions).map_err(|e| e.to_string())
            })
        }),
    )?;
    let instances = world.clone();
    registry.register_view(
        View::WorldInstances,
        Arc::new(move |_| {
            let world = instances.clone();
            Box::pin(async move {
                let overview = world.overview().await.map_err(|e| e.to_string())?;
                serde_json::to_value(overview.instances).map_err(|e| e.to_string())
            })
        }),
    )?;
    let latch = latch.clone();
    registry.register(
        SHUTDOWN_COMMAND,
        Arc::new(move |_| {
            let started = latch.request(StopCause::AdminCommand);
            Box::pin(async move {
                Ok(json!({
                    "shutdown": if started { "started" } else { "already running" }
                }))
            })
        }),
    )
}
