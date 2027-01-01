//! Apply phase of a claim of a kept item (K319, [`crate::item_recovery`]): the server wiring hands the claim of
//! a verified clan socket to the claimer's instance ([`InstanceInput::ItemRecoveryClaim`]). It is planned
//! against the player's memory with the month served now ([`RecoveryCalendar`]: the settings' daily reset
//! minute and the player's server zone), started as one Exchange that pays and carries the row's conditional
//! mark with the item for the Auction House box (`ro_db::RecoveryWrite::Claim`, official forum F 31073), and
//! answered once its commit arrived: the database decides that a row is bought back once. A committed claim
//! tells the market to read the claimer's box again (`MarketCommand::Reread`, as the refund of a clan does), so
//! the box the player is shown holds the item. A player who may not act now (dead, stunned, busy, on its way
//! or leaving) is refused before anything is planned. An unknown commit outcome disconnects the player (K145)
//! and answers [`ClaimReply::Unknown`].
//!
//! The reclaim of a lost item (K319, K341 (3)): the clan socket's `item-recovery` buy of a lost row comes with
//! the terms of its item's `content.item_recovery` row ([`crate::item_recovery::ClaimOrder::terms`]) and is
//! planned by [`reclaim`] with the player's premium of now; its item goes into the box the same way.

use std::sync::Arc;

use ro_util::CharacterId;
use tokio::sync::oneshot;

use super::{InputIndex, Instance, InstanceInput};
use crate::item::{ItemTxnFailure, TxnId, TxnNotice};
use crate::item_recovery::{ClaimRefusal, ClaimReply, RecoveryCalendar, claim, reclaim};
use crate::social::{Asker, MarketCommand};

/// A claim that waits for its commit.
#[derive(Debug)]
pub(super) struct WaitingClaim {
    character: CharacterId,
    txn: TxnId,
    reply: oneshot::Sender<ClaimReply>,
}

impl WaitingClaim {
    /// Answers the claim with what its transaction came to, after the settle applied it.
    pub(super) fn answer(self, result: Result<(), ItemTxnFailure>) {
        let reply = match result {
            Ok(()) => ClaimReply::Claimed,
            Err(failure) if failure.is_outcome_unknown() => ClaimReply::Unknown,
            Err(_) => ClaimReply::Refused(ClaimRefusal::NotCommitted),
        };
        // Err: the requester stopped waiting; the claim stands as the database decided.
        let _ = self.reply.send(reply);
    }
}

impl Instance {
    /// Apply of [`InstanceInput::ItemRecoveryClaim`]: plan and start the claim; it is answered when its commit
    /// arrives ([`WaitingClaim::answer`]), a refusal at once.
    pub(super) fn item_recovery_claim(&mut self, input: InputIndex) {
        let Some(slot) = self.inputs.get_mut(input.get()) else {
            return;
        };
        if !matches!(slot, Some(InstanceInput::ItemRecoveryClaim(_))) {
            return;
        }
        let Some(InstanceInput::ItemRecoveryClaim(order)) = slot.take() else {
            return;
        };
        let order = *order;
        let refuse = |reply: oneshot::Sender<ClaimReply>, refusal: ClaimRefusal| {
            tracing::debug!(
                character_id = order.character.0,
                kept = order.entry.id,
                refusal = refusal.as_str(),
                "claim of a kept item refused"
            );
            let _ = reply.send(ClaimReply::Refused(refusal));
        };
        let Some(id) = self.player_id(order.character) else {
            let _ = order.reply.send(ClaimReply::NotHere);
            return;
        };
        let (Some(placed), Some(limits)) = (self.players.get(id), self.txn_limits(id)) else {
            let _ = order.reply.send(ClaimReply::NotHere);
            return;
        };
        if !crate::item::service::may_act(placed, self.tick_at) {
            refuse(order.reply, ClaimRefusal::Busy);
            return;
        }
        let player = &placed.player;
        let calendar = RecoveryCalendar {
            reset_minute_utc: self.quest_settings.daily_reset_minute_utc,
            zone: player.server_zone,
        };
        let since = jiff::Timestamp::from_millisecond(self.clock.unix_millis())
            .ok()
            .and_then(|now| calendar.served_since(now));
        let Some(since) = since else {
            refuse(order.reply, ClaimRefusal::Failed);
            return;
        };
        let content = Arc::clone(&self.session.content);
        let planned = match &order.terms {
            None => claim(
                &player.inventory,
                player.gold,
                &content.items,
                &limits,
                order.character,
                &order.entry,
                since,
            ),
            Some(terms) => reclaim(
                &player.inventory,
                player.gold,
                &content.items,
                &limits,
                order.character,
                &order.entry,
                terms,
                player.premiums.active().is_some(),
                since,
            ),
        };
        let txn = match planned {
            Ok(txn) => txn,
            Err(refusal) => {
                refuse(order.reply, refusal);
                return;
            }
        };
        let cost = ro_util::Gold(txn.gold_delta().saturating_neg());
        let notice = TxnNotice::Recovered {
            cost,
            cap: self.item_deps.gold_carry_cap,
        };
        // `begin_noticed_txn` stamps the next id.
        let txn_id = TxnId(self.next_txn_id.saturating_add(1));
        if self.start_noticed_txn(id, txn, notice) {
            self.recovery_claims.push(WaitingClaim {
                character: order.character,
                txn: txn_id,
                reply: order.reply,
            });
        } else {
            refuse(order.reply, ClaimRefusal::NotCommitted);
        }
    }

    /// Apply phase: the claim that waits for the transaction `txn` of `character`, taken out before the
    /// settle: an unknown outcome disconnects the player, which drops what still waits.
    pub(super) fn take_recovery_claim(
        &mut self,
        character: CharacterId,
        txn: TxnId,
    ) -> Option<WaitingClaim> {
        let index = self
            .recovery_claims
            .iter()
            .position(|w| w.character == character && w.txn == txn)?;
        Some(self.recovery_claims.swap_remove(index))
    }

    /// Apply phase, after the settle: answers `claim` with what its transaction came to. A committed claim put
    /// its item into the claimer's Auction House box in the database: the market reads that box again, so the
    /// box the player is shown holds it (F 31073; the clan refund's way). A full queue leaves the market's copy
    /// as it was until its next read of the box.
    pub(super) fn answer_recovery_claim(
        &self,
        claim: WaitingClaim,
        result: Result<(), ItemTxnFailure>,
    ) {
        if result.is_ok() {
            self.reread_box(claim.character);
        }
        claim.answer(result);
    }

    /// Tells the market to read the My Orders box of `character` again.
    fn reread_box(&self, character: CharacterId) {
        let (Some(id), Some(ports)) = (self.player_id(character), self.session.transfers.social())
        else {
            return;
        };
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let by = Asker {
            character,
            admission: placed.admission,
        };
        if !ports.market.send(by, MarketCommand::Reread(character)) {
            tracing::warn!(
                character_id = character.0,
                "the market shows the recovered item in the box only at its next read of the box"
            );
        }
    }

    /// The claims of a player who left are dropped: a dropped reply tells the requester that the outcome is
    /// not known.
    pub(super) fn drop_recovery_claims(&mut self, character: CharacterId) {
        self.recovery_claims.retain(|w| w.character != character);
    }
}
