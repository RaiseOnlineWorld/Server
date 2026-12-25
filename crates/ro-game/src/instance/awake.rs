//! The awakening in the instance (Phase 4 Task 27, [`crate::awake`]; apply phase): the window's question,
//! the upgrade's Exchange and what follows its commit.

use std::sync::Arc;

use super::Instance;
use crate::awake::{AwakeRefusal, plan_awakening, refusal_text};
use crate::item::service::admitted;
use crate::item::{ItemCall, TxnNotice};
use crate::unit::PlayerId;

impl Instance {
    /// `Server_CanAwakeLevelChange()`: `Client_CanAwakeLevelcHange` with the highest active awake level.
    pub(super) fn on_awake_window(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let answer = placed.player.awake_window(&self.session.content);
        self.queue_item_call(id, ItemCall::AwakeWindow(answer));
    }

    /// `Server_UpgradeAwakeLevel()`: the checks, then one Exchange ([`crate::awake`]).
    pub(super) fn on_awake_upgrade(&mut self, id: PlayerId) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        // `admitted` also refuses while an exchange of the player waits (`Player::is_busy`), so a second
        // awakening never reads the level of the first.
        // An awakening writes the experience counter itself. While a save has not cleared the experience a
        // quest owes, a crash after it would give that experience again (Phase 5 Task 8).
        let owed = placed.player.quests.owes_experience();
        let planned = if owed || admitted(placed, self.tick_at).is_err() {
            Err(AwakeRefusal::Busy)
        } else {
            plan_awakening(&placed.player, &content)
        };
        match planned {
            Ok((txn, cost)) => {
                self.service_started(id);
                let cap = self.item_deps.gold_carry_cap;
                let took_points = txn
                    .awake()
                    .is_some_and(|awakening| awakening.change.action_points != 0);
                let notice = TxnNotice::Awakened {
                    cost,
                    cap,
                    took_points,
                };
                self.start_noticed_txn(id, txn, notice);
            }
            Err(refusal) => {
                let level = placed.player.awake_level;
                if matches!(refusal, AwakeRefusal::Unservable) && self.awake_faults.insert(level) {
                    // A fault of the data, not of the player: once per level.
                    tracing::warn!(
                        character_id = character.0,
                        awake_level = level,
                        "awakening refused: the awake level's requirements cannot be served"
                    );
                } else {
                    tracing::debug!(character_id = character.0, ?refusal, "awakening refused");
                }
                self.service_line(id, refusal_text(refusal), false);
            }
        }
    }

    /// After the commit of an awakening: a save of the new level and counter, queued first and by itself
    /// (review I1: [`Self::level_up`] returns before its own save when a record cannot be built), then the
    /// level records with the new awake level, the recalc with its bonuses and the stat pushes
    /// ([`Self::level_up`]; no refill, `guessed`), and last, when it took action points, their new number
    /// (`SendClientActionPointsChange` through [`Self::show_points`]; the place after the level records is
    /// `guessed`, G-P4-96).
    pub(super) fn awakened(&mut self, id: PlayerId, took_points: bool) {
        if let Some(placed) = self.players.get(id) {
            tracing::info!(
                character_id = placed.player.character.0,
                awake_level = placed.player.awake_level,
                "awake level up"
            );
        }
        self.save_progression(id);
        self.level_up(id, None);
        self.show_points(id, false, took_points);
    }
}
