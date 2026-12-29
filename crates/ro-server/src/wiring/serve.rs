//! The side services at the start of the game (P9-411: moved from the start in `wiring.rs`): World's presence,
//! the session ends and the side services' violations handed on, and the side services' own task.

use super::*;

/// Resolves once `rx` says stop. Err: the sender is gone, which also means stop.
pub(super) async fn stopped(mut rx: watch::Receiver<bool>) {
    let _ = rx.wait_for(|stop| *stop).await;
}

/// Hands World's presence, the session ends and the side services' violations on, and runs the side services
/// until `stop_rx` says stop.
pub(super) fn start_side_services(
    world: &WorldHandle,
    mut social: SocialServer,
    clock: &Arc<dyn Clock>,
    stop_rx: &watch::Receiver<bool>,
) -> WatchedTask {
    tokio::spawn(forward_presence(
        world.subscribe_presence(),
        ChatPresence::new(
            world.clone(),
            social.presence(),
            social.mutes(),
            Arc::clone(clock),
        ),
        stopped(stop_rx.clone()),
    ));
    // Phase 8 Task 19: a session World ends closes its side-service sockets.
    tokio::spawn(forward_session_ends(
        world.subscribe_session_ends(),
        social.sessions(),
        stopped(stop_rx.clone()),
    ));
    // P9-288: the side services' violations reach the player's instance.
    if let Some(reports) = social.take_reports() {
        let world = world.clone();
        tokio::spawn(crate::side_violations::forward_side_violations(
            reports,
            move |character, violation| world.report_side_violation(character, violation),
            stopped(stop_rx.clone()),
        ));
    }
    WatchedTask::with_result(
        GameTask::SideServices,
        tokio::spawn(social.run(stopped(stop_rx.clone()))),
        |ended| ended.map_err(|error| error.to_string()),
    )
}
