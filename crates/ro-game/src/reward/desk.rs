//! Reads the waiting rewards off the tick (R-ARCH-1): one task of the process that every instance asks
//! through its bounded queue, like the password desk ([`crate::item::service::desk`]).
//!
//! An answer may be older than a delivery that commits at the same moment. That is harmless: the instance
//! ignores the lines it knows of, and the database refuses to deliver a line twice.

use std::sync::Arc;

use ro_db::{PendingReward, PendingRewardRepo};
use ro_util::CharacterId;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

/// Questions that wait for the desk: one per player at a time. A player that finds it full asks again later.
const QUEUE: usize = 1024;
/// Reads under way at once, so that a slow database is not flooded.
const RUNNING: usize = 8;
/// The most lines of one answer; the next question asks for those behind them.
pub const MAX_ROWS: u16 = 100;

/// What waits for a character?
#[derive(Debug)]
pub struct RewardQuery {
    /// The character.
    pub character: CharacterId,
    /// Only lines after this one; 0 = from the first.
    pub after: i64,
    /// Where the answer goes; dropped without one when the database failed.
    pub reply: oneshot::Sender<Vec<PendingReward>>,
}

/// The address of the desk.
pub type RewardDesk = mpsc::Sender<RewardQuery>;

/// Starts the desk; it ends when every [`RewardDesk`] is dropped.
pub fn spawn_reward_desk<R: PendingRewardRepo + 'static>(repo: Arc<R>) -> RewardDesk {
    let (desk, queries) = mpsc::channel(QUEUE);
    tokio::spawn(run(queries, repo));
    desk
}

async fn run<R: PendingRewardRepo + 'static>(
    mut queries: mpsc::Receiver<RewardQuery>,
    repo: Arc<R>,
) {
    let mut running = JoinSet::new();
    loop {
        tokio::select! {
            query = queries.recv(), if running.len() < RUNNING => {
                let Some(RewardQuery { character, after, reply }) = query else { break };
                let repo = Arc::clone(&repo);
                running.spawn(async move {
                    match repo.waiting(character, after, MAX_ROWS).await {
                        Ok(rows) => {
                            // The player may have left meanwhile.
                            let _ = reply.send(rows);
                        }
                        Err(error) => tracing::warn!(
                            character_id = character.0,
                            %error,
                            "waiting rewards not read; asked again later"
                        ),
                    }
                });
            }
            Some(done) = running.join_next() => {
                if let Err(error) = done {
                    tracing::error!(%error, "the read of waiting rewards failed");
                }
            }
        }
    }
}
