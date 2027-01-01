//! The New Year pool of broken items in the instance (K412 (3), [`crate::broken_pool`]; apply phase).
//!
//! **The New Year** runs while its status line reached the instance ([`Instance::new_year_run`]); the anvil's
//! failure puts its item into the pool through its own Exchange ([`crate::upgrade::Attempt::transaction`]).
//!
//! **A Christmas present box** ([`Instance::open_present_box`]) rolls once from the instance's generator. On the 10 %
//! while the New Year runs, the read of the pool goes to the desk ([`crate::broken_pool::desk`]) with `try_send` and
//! its answer is polled at the start of a later apply ([`Instance::settle_pool_draws`]), as the password checks are
//! (`item_service`); the player has one read at a time, and the box is not held meanwhile: the answer's Exchange is
//! planned from what the player holds then. A player that leaves drops the answer; nothing was changed. Every other
//! roll, a pool read that found the pool empty, and a box opened while no New Year runs give the Stocking at once.

use std::sync::Arc;

use tokio::sync::oneshot;

use super::Instance;
use crate::broken_pool::desk::PoolQuery;
use crate::broken_pool::{Gift, PRESENT_BOX, draws_the_pool, present_opening, roll};
use crate::effect::Effect;
use crate::item::{SlotRef, TxnNotice};
use crate::loot::chest::{self, ChestResult};
use crate::random_stream::FRandomStream;
use crate::unit::PlayerId;
use ro_db::{EventRunId, PooledItem};

/// A box whose pool read the desk is answering, and where its answer comes.
#[derive(Debug)]
pub(super) struct AwaitedDraw {
    /// The slot of the box.
    at: SlotRef,
    /// Whether the request came from the Fortune Teller's wheel (`Server_ExchangeItemRun`).
    wheel: bool,
    answer: oneshot::Receiver<Option<PooledItem>>,
}

impl Instance {
    /// The occurrence of the New Year event that runs on the server now ([`crate::broken_pool::running_new_year`]).
    pub(super) fn new_year_run(&self) -> Option<EventRunId> {
        let lines = self.zone.as_ref().map(|zone| &zone.event_status)?;
        crate::broken_pool::running_new_year(lines, &self.session.content)
    }

    /// Apply phase: the player `id` opens the Christmas present box in `at` (the checks of a chest opening passed:
    /// alive, not busy, the NPC gate). The roll, then the Stocking at once or the pool read off the tick.
    pub(in crate::instance) fn open_present_box(&mut self, id: PlayerId, at: SlotRef, wheel: bool) {
        let refuse = |s: &mut Self, result: ChestResult, text: &str| {
            s.chest_refused(id, PRESENT_BOX, result, text, wheel);
        };
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if placed.pool_draw.is_some() {
            refuse(self, ChestResult::BusyOrDead, chest::NOT_OPENED_TEXT);
            return;
        }
        let rolled = roll(&mut FRandomStream::with_seed(self.rng.next_u32()));
        let run = self.new_year_run();
        let (true, Some(run)) = (draws_the_pool(rolled), run) else {
            self.give_present(id, at, Gift::Stocking, wheel);
            return;
        };
        let Some(desk) = self.item_deps.broken_pool.as_ref() else {
            // No desk (a server without a database): the pool cannot be read, the box is kept.
            refuse(self, ChestResult::Mismatch, chest::NOT_OPENED_TEXT);
            return;
        };
        let (reply, answer) = oneshot::channel();
        if let Err(error) = desk.try_send(PoolQuery { run, reply }) {
            tracing::warn!(%error, "read of the pool of broken items not queued; the box is kept");
            refuse(self, ChestResult::Mismatch, chest::NOT_OPENED_TEXT);
            return;
        }
        if let Some(placed) = self.players.get_mut(id) {
            placed.pool_draw = Some(AwaitedDraw { at, wheel, answer });
        }
    }

    /// Start of the apply phase: the answers of the pool desk that came in, without waiting.
    pub(super) fn settle_pool_draws(&mut self) {
        let mut answered = Vec::new();
        for (id, placed) in &mut self.players {
            let Some(awaited) = placed.pool_draw.as_mut() else {
                continue;
            };
            let read = match awaited.answer.try_recv() {
                Ok(read) => Ok(read),
                Err(oneshot::error::TryRecvError::Empty) => continue,
                // The database failed: the box is kept.
                Err(oneshot::error::TryRecvError::Closed) => Err(()),
            };
            answered.push((id, awaited.at, awaited.wheel, read));
            placed.pool_draw = None;
        }
        for (id, at, wheel, read) in answered {
            match read {
                Ok(Some(pooled)) => self.give_present(id, at, Gift::Pooled(pooled), wheel),
                // An empty pool gives the Stocking (guessed).
                Ok(None) => self.give_present(id, at, Gift::Stocking, wheel),
                Err(()) => {
                    self.chest_refused(
                        id,
                        PRESENT_BOX,
                        ChestResult::Mismatch,
                        chest::NOT_OPENED_TEXT,
                        wheel,
                    );
                }
            }
        }
    }

    /// Starts the Exchange of the box in `at` that gives `gift`, or tells why it was refused.
    fn give_present(&mut self, id: PlayerId, at: SlotRef, gift: Gift, wheel: bool) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        match present_opening(&placed.player, at, &content, gift) {
            Ok(opening) => {
                let notice = if wheel {
                    TxnNotice::ChestOpened {
                        chest: PRESENT_BOX,
                        won: opening.won,
                    }
                } else {
                    TxnNotice::Changed
                };
                self.apply_effect(Effect::ItemTxnNoticed {
                    player: id,
                    txn: opening.txn,
                    notice,
                });
            }
            Err(error) => {
                tracing::debug!(%error, "present box refused");
                let result = ChestResult::of_refusal(error);
                self.chest_refused(id, PRESENT_BOX, result, chest::refusal_text(error), wheel);
            }
        }
    }
}
