//! A GM's authority changed straight in the database (P9-620). The game checks the authority its login
//! session began with at each GM call; the GM panel and the admin `authority` command end the session when
//! they change it. A change written into the database by other means would stay in force until the session
//! ends, so a task compares the GMs' sessions with the stored authority every [`GM_AUTHORITY_REFRESH`] and ends
//! a session whose authority differs, or whose account is no longer active. One query for the GMs online, none
//! when no GM is online (minimal database access, K171); never a read per call.

use std::collections::HashMap;
use std::time::Duration;

use ro_db::PgAccountRepo;
use ro_game::world::{WorldError, WorldHandle};
use ro_util::AccountId;

use crate::logging::subsystem;

/// How often the GMs' sessions are compared with the stored authority. Guessed: a demotion takes effect
/// within this time, at the cost of one small query while a GM is online.
pub const GM_AUTHORITY_REFRESH: Duration = Duration::from_secs(30);

/// The accounts of `live` (a GM's session with the authority it began with) whose stored authority in
/// `stored` differs, or which `stored` does not name (a closed or deleted account).
pub fn changed(live: &[(AccountId, i32)], stored: &[(AccountId, i32)]) -> Vec<AccountId> {
    let stored: HashMap<AccountId, i32> = stored.iter().copied().collect();
    live.iter()
        .filter(|(account, authority)| stored.get(account) != Some(authority))
        .map(|(account, _)| *account)
        .collect()
}

/// Starts the task; it ends when World closes.
pub fn spawn_authority_watch(
    world: WorldHandle,
    accounts: PgAccountRepo,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut every = tokio::time::interval(GM_AUTHORITY_REFRESH);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            let live = match world.gm_sessions().await {
                Ok(live) => live,
                Err(WorldError::Closed) => return,
                Err(error) => {
                    tracing::warn!(target: subsystem::ADMIN, %error, "the GMs' sessions are not known");
                    continue;
                }
            };
            if live.is_empty() {
                continue;
            }
            let ids: Vec<AccountId> = live.iter().map(|(account, _)| *account).collect();
            let stored = match accounts.authorities(&ids).await {
                Ok(stored) => stored,
                Err(error) => {
                    tracing::warn!(target: subsystem::ADMIN, %error, "the GMs' stored authority is not read");
                    continue;
                }
            };
            for account in changed(&live, &stored) {
                tracing::info!(target: subsystem::ADMIN, account_id = account.0, "a GM's authority was changed in the database; its session ends");
                if let Err(error) = world
                    .end_account_because(account, "its authority was changed in the database")
                    .await
                {
                    tracing::error!(target: subsystem::ADMIN, account_id = account.0, %error, "the session of a changed account is not ended");
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A demoted or closed GM's session ends; an unchanged one stays.
    #[test]
    fn a_session_whose_stored_authority_differs_or_is_gone_ends() {
        let (boss, helper, gone) = (AccountId(1), AccountId(2), AccountId(3));
        let live = [(boss, 0), (helper, 250), (gone, 0)];
        let stored = [(boss, 0), (helper, 1)];
        assert_eq!(changed(&live, &stored), vec![helper, gone]);
        assert!(changed(&live[..1], &stored).is_empty(), "vacuum guard");
    }
}
