//! Apply phase of an item transaction's answer: the settle of a committed or refused exchange, and
//! a leave that waits for it (R-ARCH-2, R-ARCH-7).

use super::Leaving;
use crate::effect::Effect;
use crate::instance::{Instance, LeaveReason};
use crate::item::{
    Inventory, ItemOp, ItemTxn, ItemTxnFailure, PendingTxn, Settled, SlotChange, TxnId, TxnNotice,
};
use crate::player::Player;
use crate::unit::PlayerId;
use ro_content::ItemTable;
use ro_db::PasswordHash;
use ro_util::{CharacterId, Gold};

impl Instance {
    /// Apply phase: the persistence writer answered the transaction `txn` of `character`.
    pub(in crate::instance) fn settle_item_txn(
        &mut self,
        character: CharacterId,
        txn: TxnId,
        result: Result<(), ItemTxnFailure>,
    ) {
        // A panic while the answer is applied names the character (G-P8-30).
        let _handling = crate::instance::Handling::of(character);
        if self.settle_orphan_pick_up(character, txn, result) {
            return;
        }
        let Some(player) = self.player_id(character) else {
            // The player left; the writer logged a refusal itself.
            return;
        };
        self.settle_point_price(player, txn, Settled::of(&result));
        let Some(placed) = self.players.get_mut(player) else {
            return;
        };
        // A refused exchange changed nothing in memory; a write-behind change stands there already.
        let applied = !placed
            .player
            .pending_txns()
            .iter()
            .any(|p| p.txn.id() == txn);
        let undecided = result.is_err_and(|failure| applied || failure.is_outcome_unknown());
        placed.player.release_durations(txn, undecided);
        // K173 (1): the uses the transaction carried are written, come back, or are left to the
        // database (an unknown outcome).
        placed
            .player
            .consumed_mut()
            .settle(txn, Settled::of(&result));
        let pending = placed.player.take_pending(txn);
        // Phase 4 Task 28 (re-review R1-I-1): unless the database refused it, a delivery of premiums
        // may stand there while memory holds the premiums before it. Every exit below that does not
        // reach the mirror leaves them out of the final save.
        let may_be_written = match result {
            Ok(()) => true,
            Err(failure) => failure.is_outcome_unknown(),
        };
        if may_be_written
            && pending
                .as_ref()
                .is_some_and(|pending| crate::cash_shop::writes_premiums(&pending.txn))
        {
            placed.player.doubt_premiums();
        }
        if let Err(failure) = result
            && failure.is_outcome_unknown()
        {
            // K145: the database may hold a pick-up; its entry is never offered again.
            if let Some(PendingTxn {
                notice: TxnNotice::Looted { claim, .. },
                ..
            }) = &pending
            {
                self.loot_settled(*claim, true);
            }
            tracing::error!(
                character_id = character.0,
                txn = txn.0,
                %failure,
                "the database may hold the item transaction or not, so memory can follow neither \
                 way; the player is disconnected and loads the stored state next"
            );
            self.quest_txn_unknown(player, pending.as_ref().map(|pending| &pending.txn));
            // A repair or restore whose commit is unknown may not hold its gold: the final save
            // writes no duration of memory (final re-review N-2) but what a use repaired.
            if let Some(placed) = self.players.get_mut(player) {
                placed.player.forget_changed_durations();
            }
            self.remove_player(player, LeaveReason::Kicked);
            return;
        }
        let Some(pending) = pending else {
            // A write-behind transaction: it was applied when it was queued.
            if let Err(failure) = result {
                tracing::error!(
                    character_id = character.0,
                    txn = txn.0,
                    %failure,
                    "a write-behind item transaction was not written: memory and database \
                     disagree; the player is disconnected and loads the stored state next"
                );
                // A refused repair or restore was never paid: the final save writes no duration
                // of memory (final re-review N-2).
                placed.player.forget_changed_durations();
                self.remove_player(player, LeaveReason::Kicked);
            }
            return;
        };
        placed
            .player
            .inventory
            .unlock(&pending.txn, pending.weight_in);
        // The database holds it, so another player's memory is wrong: that one is disconnected and loads
        // the stored state, this one receives the item (Phase 4 Task 9; closing audit A-7, P9-320). Only
        // a registry out of step leaves no other way than disconnecting this one.
        if result.is_ok() && !self.send_stale_holders_away(player, character, &pending.txn) {
            if let TxnNotice::Looted { claim, .. } = &pending.notice {
                self.loot_settled(*claim, true);
            }
            self.remove_player(player, LeaveReason::Kicked);
            return;
        }
        match result {
            Ok(()) => match self.carry_out(player, &pending.txn) {
                Ok(effect) => {
                    tracing::debug!(
                        character_id = character.0,
                        txn = txn.0,
                        "exchange committed"
                    );
                    let changes = self.apply_change(player, effect);
                    self.tell_applied(player, &pending.notice, &changes, &[]);
                    // Phase 4 Task 28: a web shop order delivered with it.
                    self.shop_txn_applied(player, &pending.txn);
                    // Phase 5 Tasks 9b and 11: the quest it accepted or finished.
                    self.quest_txn_applied(player, &pending.txn, &pending.notice);
                }
                Err(failure) => {
                    // Its slots and gold were locked, so this is a bug: the database holds the
                    // exchange and memory cannot follow. A pick-up's entry is taken: the database
                    // holds it (re-review m-11).
                    if let TxnNotice::Looted { claim, .. } = &pending.notice {
                        self.loot_settled(*claim, true);
                    }
                    tracing::error!(
                        character_id = character.0,
                        txn = txn.0,
                        %failure,
                        "a committed exchange does not fit the inventory; the player is \
                         disconnected and loads the stored state next"
                    );
                    self.remove_player(player, LeaveReason::Kicked);
                }
            },
            Err(ItemTxnFailure::SerialTaken(serial)) if pending.txn.reinserts(serial) => {
                // D-2: the item exists with this serial, so inserting it again would make a
                // second copy; the primary key refused it.
                tracing::error!(
                    character_id = character.0,
                    txn = txn.0,
                    item_serial = serial.0,
                    "dupe attempt: an item inserted again with its own serial exists already; \
                     the exchange is refused"
                );
                self.apply_effect(Effect::ItemTxnRefused {
                    player,
                    txn,
                    failure: ItemTxnFailure::SerialTaken(serial),
                });
                self.tell_refused(player, &pending.notice);
            }
            Err(ItemTxnFailure::SerialTaken(_)) if !pending.retried => {
                tracing::warn!(
                    character_id = character.0,
                    txn = txn.0,
                    "a new item serial was taken; drawing again"
                );
                let notice = pending.notice.clone();
                if let Err(failure) = self.try_start_item_txn(player, pending.txn, true, notice) {
                    self.apply_effect(Effect::ItemTxnRefused {
                        player,
                        txn,
                        failure,
                    });
                    self.tell_refused(player, &pending.notice);
                }
            }
            Err(failure) => {
                self.note_refused_expiry(player, &pending.txn, &pending.notice, failure);
                self.apply_effect(Effect::ItemTxnRefused {
                    player,
                    txn,
                    failure,
                });
                let notice = match pending.notice {
                    TxnNotice::CharacterService(service) => {
                        TxnNotice::CharacterService(Box::new(service.after(failure)))
                    }
                    notice => notice,
                };
                self.tell_refused(player, &notice);
            }
        }
    }

    /// Apply phase: `player` leaves for `reason`, unless one of its exchanges still waits for its
    /// commit: then the leave is kept and carried out once the last reply arrived or
    /// `pending_deadline` passed since the first leave (the compute phase proposes it again).
    pub(in crate::instance) fn leave_or_wait(&mut self, player: PlayerId, reason: LeaveReason) {
        let now = self.clock.now();
        let deadline = self.item_deps.pending_deadline;
        let Some(placed) = self.players.get_mut(player) else {
            return;
        };
        if placed.player.has_pending_txn() {
            let Some(leaving) = placed.leaving else {
                placed.leaving = Some(Leaving { reason, since: now });
                tracing::info!(
                    character_id = placed.player.character.0,
                    reason = reason.as_str(),
                    pending = placed.player.pending_txns().len(),
                    "leave waits for the pending exchanges"
                );
                return;
            };
            if now.saturating_duration_since(leaving.since) < deadline {
                return;
            }
            tracing::error!(
                character_id = placed.player.character.0,
                reason = reason.as_str(),
                pending = placed.player.pending_txns().len(),
                "pending exchanges unanswered at the deadline; the player leaves without them"
            );
        }
        let reason = placed.leaving.map_or(reason, |leaving| leaving.reason);
        self.remove_player(player, reason);
    }
}

/// What a transaction leads to, computed without changing anything.
pub(in crate::instance) struct Outcome {
    pub(in crate::instance) inventory: Inventory,
    pub(super) changes: Vec<SlotChange>,
    /// The new balance, when the gold changes.
    pub(super) gold: Option<Gold>,
    /// The new balance of the account's bank, when it changes.
    pub(super) bank_gold: Option<Gold>,
    /// The account's item protection password, when the transaction creates it.
    pub(super) seal_password: Option<PasswordHash>,
    /// The awakening the transaction carries out (Phase 4 Task 27).
    pub(super) awake: Option<crate::awake::Awakening>,
    /// The mount or pet entry the transaction registers (Phase 4 Task 13).
    pub(super) animal: Option<crate::animal::AnimalEntry>,
    /// The items the transaction took uses of ([`ItemOp::TakeUses`]).
    pub(super) used: Vec<ro_util::ItemSerial>,
    /// The time it adds to the player helper (Phase 4 Task 33).
    pub(super) helper: Option<ro_db::HelperCharge>,
    /// What it changes of the unlocked quest skills (Phase 5 Task 16).
    pub(super) skill_unlock: Option<ro_db::SkillUnlockChange>,
    /// The daily sign-in gift it gives (Phase 7 Task 27).
    pub(super) sign_in: Option<crate::daily::sign_in::SignInGift>,
    /// The step of the bingo card it takes (Phase 7 Task 29).
    pub(super) bingo: Option<ro_db::BingoWrite>,
    /// What it writes of a reward, and the gold it gives with it (Phase 7 Task 7).
    pub(super) reward: Option<(ro_db::RewardWrite, i64)>,
}

impl Outcome {
    /// Makes `player` hold the outcome and names the change to announce.
    pub(in crate::instance) fn carry_out(self, player: &mut Player, id: PlayerId) -> Effect {
        player.inventory = self.inventory;
        for serial in self.used {
            player.uses_changed(serial);
        }
        if let Some(gold) = self.gold {
            player.gold = gold;
        }
        if let Some(bank_gold) = self.bank_gold {
            player.bank_money = bank_gold;
        }
        if self.seal_password.is_some() {
            player.seal_password = self.seal_password;
        }
        if let Some(awake) = self.awake {
            crate::awake::carry_out(player, awake);
        }
        if let Some(entry) = self.animal {
            let entries = &mut player.animals.entries;
            if !entries.iter().any(|held| held.serial == entry.serial) {
                entries.push(entry);
            }
        }
        if let Some(charge) = self.helper {
            player.helper.charge(charge);
        }
        if let Some(change) = &self.skill_unlock {
            player.skill_unlocks.apply(change);
        }
        if let Some(gift) = &self.sign_in {
            player.sign_ins.take(gift);
        }
        if let Some(write) = &self.bingo {
            player.bingo.take(write);
        }
        if let Some((write, gold)) = &self.reward {
            if let ro_db::RewardWrite::Deliver { action_points, .. } = write {
                player.action_points = player.action_points.saturating_add(*action_points);
            }
            player.rewards.committed(write, *gold);
        }
        Effect::InventoryChanged {
            player: id,
            changes: self.changes,
            gold: self.gold,
        }
    }
}

/// The items whose duration `txn` sets (a repair, a restore, an upgrade).
pub(super) fn durations_set_by(txn: &ItemTxn) -> impl Iterator<Item = ro_util::ItemSerial> + '_ {
    txn.ops().iter().filter_map(|op| match op {
        ItemOp::SetDuration { serial, .. } | ItemOp::Become { serial, .. } => Some(*serial),
        _ => None,
    })
}

/// The inventory and the balance `player` holds after `txn`, and the slots that change.
pub(in crate::instance) fn outcome_of(
    player: &Player,
    txn: &ItemTxn,
    items: &ItemTable,
) -> Result<Outcome, ItemTxnFailure> {
    let gold = match txn.gold_delta() {
        0 => None,
        delta => Some(Gold(
            player
                .gold
                .0
                .checked_add(delta)
                .filter(|after| *after >= 0)
                .ok_or(ItemTxnFailure::Stale)?,
        )),
    };
    let bank_gold = match txn.bank_gold_delta() {
        0 => None,
        delta => Some(Gold(
            player
                .bank_money
                .0
                .checked_add(delta)
                .filter(|after| *after >= 0)
                .ok_or(ItemTxnFailure::Stale)?,
        )),
    };
    let mut inventory = player.inventory.clone();
    let changes = inventory
        .apply(txn, items)
        .map_err(|_| ItemTxnFailure::Stale)?;
    Ok(Outcome {
        inventory,
        changes,
        gold,
        bank_gold,
        seal_password: txn.seal_password().cloned(),
        awake: txn.awake(),
        animal: txn.animal(),
        used: txn
            .ops()
            .iter()
            .filter_map(|op| match op {
                ItemOp::TakeUses { serial, .. } => Some(*serial),
                _ => None,
            })
            .collect(),
        helper: txn.helper(),
        skill_unlock: txn.skill_unlock().cloned(),
        sign_in: txn.sign_in(),
        bingo: txn.bingo().cloned(),
        reward: txn.reward().map(|write| (write.clone(), txn.gold_delta())),
    })
}
