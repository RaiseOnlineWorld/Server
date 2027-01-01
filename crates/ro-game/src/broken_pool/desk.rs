//! Reads the New Year pool off the tick (R-ARCH-1, K171): one task of the process that every instance asks through
//! its bounded queue, like the reward desk ([`crate::reward::desk`]). A box that drew the 10 % asks for the oldest
//! undrawn item of the running occurrence's pool; the instance plans the box's Exchange with the answer, and the
//! database marks the row once ([`ro_db::BrokenPoolWrite::Draw`]).
//!
//! An answer may be older than a draw that commits at the same moment. That is harmless: the database refuses the
//! second draw of a row, and the box is kept.

use std::sync::Arc;

use ro_db::{BrokenItemPool, EventRunId, PooledItem};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

/// Questions that wait for the desk: one per player at a time. A box that finds the queue full is not opened.
const QUEUE: usize = 256;
/// Reads under way at once, so that a slow database is not flooded.
const RUNNING: usize = 4;

/// Which item would the pool of an occurrence give now?
#[derive(Debug)]
pub struct PoolQuery {
    /// The occurrence of the New Year event.
    pub run: EventRunId,
    /// Where the answer goes: the oldest undrawn item, `None` for an empty pool; dropped without one when the
    /// database failed.
    pub reply: oneshot::Sender<Option<PooledItem>>,
}

/// The address of the desk.
pub type PoolDesk = mpsc::Sender<PoolQuery>;

/// Starts the desk; it ends when every [`PoolDesk`] is dropped.
pub fn spawn_pool_desk<R: BrokenItemPool + 'static>(repo: Arc<R>) -> PoolDesk {
    let (desk, queries) = mpsc::channel(QUEUE);
    tokio::spawn(run(queries, repo));
    desk
}

async fn run<R: BrokenItemPool + 'static>(mut queries: mpsc::Receiver<PoolQuery>, repo: Arc<R>) {
    let mut running = JoinSet::new();
    loop {
        tokio::select! {
            query = queries.recv(), if running.len() < RUNNING => {
                let Some(PoolQuery { run, reply }) = query else { break };
                let repo = Arc::clone(&repo);
                running.spawn(async move {
                    match repo.oldest_undrawn(run).await {
                        Ok(oldest) => {
                            // The player may have left meanwhile.
                            let _ = reply.send(oldest);
                        }
                        Err(error) => tracing::warn!(
                            run_id = run.0,
                            %error,
                            "the pool of broken items was not read; the box is not opened"
                        ),
                    }
                });
            }
            Some(done) = running.join_next() => {
                if let Err(error) = done {
                    tracing::error!(%error, "the read of the pool of broken items failed");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use std::future::Future;
    use std::sync::Arc;

    use ro_db::{BrokenItemPool, DbError, EventRunId, PooledItem};

    use super::{PoolQuery, spawn_pool_desk};

    /// A pool that holds one item in the occurrence 7, and fails for the occurrence 9.
    struct OneItem;

    impl BrokenItemPool for OneItem {
        fn oldest_undrawn(
            &self,
            run: EventRunId,
        ) -> impl Future<Output = Result<Option<PooledItem>, DbError>> + Send {
            std::future::ready(match run.0 {
                7 => Ok(Some(PooledItem {
                    id: 3,
                    pool_item_id: 201_004_001,
                })),
                9 => Err(DbError::StoredValue("test")),
                _ => Ok(None),
            })
        }
    }

    async fn ask(desk: &super::PoolDesk, run: i64) -> Option<Option<PooledItem>> {
        let (reply, answer) = tokio::sync::oneshot::channel();
        desk.send(PoolQuery {
            run: EventRunId(run),
            reply,
        })
        .await
        .unwrap();
        answer.await.ok()
    }

    /// The desk answers with the pool's oldest undrawn item, `None` for an empty pool, and drops the answer when the
    /// database failed (the box is then not opened).
    #[tokio::test]
    async fn the_desk_answers_with_the_pool_or_drops_the_answer_on_a_failure() {
        let desk = spawn_pool_desk(Arc::new(OneItem));
        assert_eq!(
            ask(&desk, 7).await,
            Some(Some(PooledItem {
                id: 3,
                pool_item_id: 201_004_001,
            }))
        );
        assert_eq!(ask(&desk, 8).await, Some(None), "an empty pool");
        assert_eq!(ask(&desk, 9).await, None, "a failed read answers nothing");
    }
}
