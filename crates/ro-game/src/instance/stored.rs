//! The pace of what a client's requests store (Phase 4 Task 20, I-2; [`crate::pace`]).
//!
//! A rearrangement of a player's items (a move, a swap in the bags, an equip, a sort, a deletion) is
//! carried out at once and written behind: the player is not busy, so only a limit keeps one client from
//! queueing transactions without end. One over the limit changes nothing, and its client is told so in a way
//! that leaves both sides with the same items.

use ro_protocol::enums::MmoBagInvOpr;

use super::Instance;
use crate::item::{ItemCall, ItemTxn, TxnClass, TxnNotice};
use crate::pace;
use crate::progression::ProgressionCall;
use crate::progression::points::{ResetCode, SkillResetCode};
use crate::unit::PlayerId;
use crate::violation::{Severity, ViolationKind};

/// Whether `notice` is that of a request the client makes about its own items.
fn is_request(notice: &TxnNotice) -> bool {
    matches!(
        notice,
        TxnNotice::Move { .. }
            | TxnNotice::Destroy { .. }
            | TxnNotice::Sort
            | TxnNotice::Clear
            | TxnNotice::Equip { .. }
            | TxnNotice::Unequip { .. }
            | TxnNotice::Bag(_)
    )
}

impl Instance {
    /// Whether the rearrangement `txn` of `player` comes too fast or while too many of its transactions
    /// wait to be written; one that may start counts.
    pub(super) fn stores_too_fast(
        &mut self,
        player: PlayerId,
        txn: &ItemTxn,
        notice: &TxnNotice,
    ) -> bool {
        if txn.class() == TxnClass::Exchange || !is_request(notice) {
            return false;
        }
        let now = self.tick_at;
        self.players.get_mut(player).is_some_and(|placed| {
            placed.txn_replies.len() >= pace::UNANSWERED || !placed.stored.admit(now)
        })
    }

    /// Whether a point reset of the client of `player` comes too fast; one that may start counts. A free
    /// reset after a spent point saves the character each time, so it takes its place among the requests
    /// that store something. A refused one changes nothing and is answered as switched off, with a text.
    pub(super) fn resets_too_fast(&mut self, player: PlayerId, stats: bool) -> bool {
        let now = self.tick_at;
        let admitted = self
            .players
            .get_mut(player)
            .is_none_or(|placed| placed.stored.admit(now));
        if admitted {
            return false;
        }
        self.record_client_violation(
            player,
            ViolationKind::FloodRate,
            Severity::Low,
            "point resets faster than the limit",
        );
        self.reply(player, |p| {
            if stats {
                p.all_point_change(ResetCode::Disabled)
                    .map(ProgressionCall::AllPointChange)
            } else {
                p.all_skill_point_change(SkillResetCode::Disabled)
                    .map(ProgressionCall::AllSkillPointChange)
            }
        });
        self.service_line(player, pace::TOO_FAST_TEXT, false);
        true
    }

    /// Tells `player` that its request came too fast: the refusal of the request, a text where that has
    /// none, and for a move of the bags the two slots as they are (the client writes them into its arrays).
    pub(super) fn tell_too_fast(&mut self, player: PlayerId, notice: &TxnNotice) {
        self.record_client_violation(
            player,
            ViolationKind::FloodRate,
            Severity::Low,
            "item requests faster than the limit",
        );
        self.tell_refused(player, notice);
        let is_silent = matches!(
            notice,
            TxnNotice::Clear
                | TxnNotice::Equip { .. }
                | TxnNotice::Unequip { .. }
                | TxnNotice::Bag(_)
        );
        if is_silent {
            self.service_line(player, pace::TOO_FAST_TEXT, false);
        }
        // The answer of operation 3 would show a bag as worn.
        if let TxnNotice::Bag(bag) = notice
            && bag.opr != MmoBagInvOpr::BagItemInit
            && let Some(placed) = self.players.get(player)
        {
            match placed.player.bag_result(bag) {
                Ok(params) => self.queue_item_call(player, ItemCall::BagProcess(Box::new(params))),
                Err(error) => tracing::error!(
                    character_id = placed.player.character.0,
                    %error,
                    "bag answer not written"
                ),
            }
        }
    }
}
