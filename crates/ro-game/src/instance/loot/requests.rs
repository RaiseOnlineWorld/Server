//! The loot requests of a player (plan Phase 3 Task 30): `TryToLootBox`, `LootItem`, the chest
//! request and the settlement of a pick-up's Exchange, in the apply phase (R-ARCH-2), also of the
//! pick-up of a player that left before its answer ([`super::OrphanPickUp`]); the magic loot's
//! entries take the same pick-up ([`super::magic`]).

use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use jiff::Timestamp;
use ro_protocol::TcpMessage;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;
use ro_util::ItemId;

use super::super::{Instance, InstancePlayer};
use super::{LootRpc, OrphanPickUp};
use crate::effect::Effect;
use crate::item::{ItemCall, ItemTxnFailure, SlotRef, TxnId, TxnNotice};
use crate::loot::chest::ChestResult;
use crate::loot::container::LootClaim;
use crate::loot::pickup::{self, LootRefusal};
use crate::loot::{LootBoxId, MAX_DROP_ENTRIES};
use crate::loot::{chest, eligible};
use crate::punished_action::PunishedAction;
use crate::unit::PlayerId;

impl Instance {
    /// A loot request of the player `id` between ticks, as if its client sent it. Test support only
    /// (a player without a connection): production takes requests from the UDP session.
    #[doc(hidden)]
    pub fn loot_request(&mut self, id: PlayerId, rpc: LootRpc) {
        self.on_loot_rpc(id, rpc);
    }

    /// Apply phase: a loot request of the player `id`.
    pub(in crate::instance) fn on_loot_rpc(&mut self, id: PlayerId, rpc: LootRpc) {
        // Phase 8 Task 19: a punishment of the drop (kind 12, or 24) stops taking from a box, by hand and by the
        // Magical Looter; one of the item exchange (kind 17, or 24) stops `Server_ExchangeItemRun` (guessed:
        // the Fortune Teller's window is the client's "exchange"). The player reads the client's line; the
        // wheel, which waits for its result, gets its refusal too.
        let action = match &rpc {
            LootRpc::TryToLootBox(_) | LootRpc::LootItem(_) | LootRpc::MagicLoot(_) => {
                PunishedAction::TakeDrop
            }
            LootRpc::OpenChest { .. } => PunishedAction::ExchangeItem,
        };
        if self.forbids_action(id, action) {
            self.tell_punished(id, action);
            if let LootRpc::OpenChest { item, .. } = rpc {
                let text = chest::NOT_OPENED_TEXT;
                self.chest_refused(id, ItemId(item), ChestResult::Mismatch, text, true);
            }
            return;
        }
        // K404 (2): a refused pick-up is told with `LootError`.
        let is_pick_up = matches!(rpc, LootRpc::LootItem(_) | LootRpc::MagicLoot(_));
        let result = match rpc {
            LootRpc::TryToLootBox(target) => self.open_loot_box(id, &target),
            LootRpc::LootItem(slot) => self.take_loot(id, slot),
            LootRpc::OpenChest { npc, item, slot } => {
                self.open_chest(id, &npc, item, slot, true);
                Ok(())
            }
            // The loot requests nothing serves are refused before they get here (Phase 8, the table of
            // decided refusals), so there is no `Unserved` request.
            LootRpc::MagicLoot(target) => self.magic_loot(id, &target),
        };
        if let Err(refusal) = result {
            let character = self.players.get(id).map(|p| p.player.character.0);
            // `LotStatus` never travels (G-P3-35, G-P3-38); the text of `LootError` is ours (K404 (2)).
            tracing::debug!(
                character_id = character,
                %refusal,
                code = ?refusal.code(),
                "loot request refused"
            );
            if is_pick_up {
                let (key, text) = refusal.text();
                let call = pawn::LootErrorParams {
                    failed: Some(ro_protocol::ue::SourceText::literal(key, text)),
                };
                self.queue_item_call(id, ItemCall::LootError(call));
            }
        }
    }

    /// `TryToLootBox`: an eligible player who sees the box gets its contents.
    fn open_loot_box(&mut self, id: PlayerId, target: &ObjectRef) -> Result<(), LootRefusal> {
        let now = self.tick_at;
        let placed = self.players.get(id).ok_or(LootRefusal::Dead)?;
        if placed.player.is_dead() {
            return Err(LootRefusal::Dead);
        }
        let box_id = self.box_named(target).ok_or(LootRefusal::UnknownBox)?;
        let player = &placed.player;
        let bx = self
            .loot
            .boxes
            .get_mut(&box_id)
            .ok_or(LootRefusal::UnknownBox)?;
        if !in_reach(player, bx.position, &self.session.content.mechanics) {
            return Err(LootRefusal::TooFar);
        }
        if !eligible(bx, id, now) {
            return Err(LootRefusal::NotEligible);
        }
        bx.opened(id, now);
        let open = bx
            .open_container(id, player.server_zone)
            .map_err(|_| LootRefusal::NoSuchSlot)?;
        self.loot.windows.insert(id, box_id);
        self.queue_item_call(id, ItemCall::OpenLoot(Box::new(open)));
        Ok(())
    }

    /// `LootItem(slot)`: the entry is claimed and its Exchange started (or, for a gold entry of 0
    /// pieces, taken at once).
    fn take_loot(&mut self, id: PlayerId, slot: i32) -> Result<(), LootRefusal> {
        // An entry that is not there may be a list that changed; a slot no list can have is no client's.
        let Some(slot) = usize::try_from(slot)
            .ok()
            .filter(|slot| *slot < MAX_DROP_ENTRIES)
        else {
            self.record_slot_outside(id, "loot request names a slot outside every drop list");
            return Err(LootRefusal::NoSuchSlot);
        };
        let now = self.tick_at;
        let at = Timestamp::from_millisecond(self.clock.unix_millis())
            .map_err(|_| LootRefusal::NoOpenBox)?;
        let placed = self.players.get(id).ok_or(LootRefusal::Dead)?;
        if placed.player.is_dead() {
            return Err(LootRefusal::Dead);
        }
        let box_id = *self.loot.windows.get(&id).ok_or(LootRefusal::NoOpenBox)?;
        let player = &placed.player;
        let bx = self
            .loot
            .boxes
            .get(&box_id)
            .ok_or(LootRefusal::UnknownBox)?;
        if !in_reach(player, bx.position, &self.session.content.mechanics) {
            return Err(LootRefusal::TooFar);
        }
        self.pick_up_entry(id, box_id, slot, at, now)
    }

    /// The box whose actor `target` names.
    pub(super) fn box_named(&self, target: &ObjectRef) -> Option<LootBoxId> {
        self.loot
            .boxes
            .values()
            .find(|b| b.net_guid.is_dynamic() && b.net_guid.0 == target.net_guid)
            .map(|b| b.id)
    }

    /// The pick-up of the entry `slot` of `id`'s list in `box_id` at `now` (`LootItem` and the magic
    /// loot, [`Self::magic_loot`]): the entry is claimed and its Exchange started (or, for a gold
    /// entry of 0 pieces, taken at once). The gold of a shared box that `id`'s party splits is taken at
    /// once and paid as one Exchange per share ([`Self::party_gold_shares`]). The caller checked the
    /// reach.
    pub(super) fn pick_up_entry(
        &mut self,
        id: PlayerId,
        box_id: LootBoxId,
        slot: usize,
        at: Timestamp,
        now: Instant,
    ) -> Result<(), LootRefusal> {
        let bx = self
            .loot
            .boxes
            .get_mut(&box_id)
            .ok_or(LootRefusal::UnknownBox)?;
        let entry = bx.claim(id, slot, now).map_err(|refusal| match refusal {
            crate::loot::container::TakeRefusal::NotEligible => LootRefusal::NotEligible,
            crate::loot::container::TakeRefusal::NoSuchSlot => LootRefusal::NoSuchSlot,
            crate::loot::container::TakeRefusal::Taken => LootRefusal::Taken,
        })?;
        let claim = LootClaim {
            box_id,
            slot,
            player: id,
        };
        // A party's gold (Phase 6 Task 6): the shares are computed once, from the members here now; the
        // entry is taken at once and never offered again, whatever becomes of each share's Exchange.
        if let Some(shares) = self.party_gold_shares(id, box_id, &entry) {
            self.loot_settled(claim, true);
            if let Some(Ok(done)) = self.players.get(id).map(|p| p.player.loot_taken(slot)) {
                self.queue_item_call(id, ItemCall::LootTaken(done));
            }
            for (member, share) in shares {
                self.pay_gold_share(member, share, &entry, at);
            }
            return Ok(());
        }
        let planned = self
            .players
            .get(id)
            .ok_or(LootRefusal::Dead)
            .and_then(|p| pickup::plan_take(&p.player, &entry, &self.session.content, at));
        match planned {
            Ok(Some(txn)) => {
                let gold = self.players.get(id).map_or(ro_util::Gold(0), |p| {
                    pickup::gold_of(&p.player, &entry, &self.session.content)
                });
                let notice = TxnNotice::Looted {
                    claim,
                    gold,
                    cap: self.session.content.mechanics.gold_carry_cap(),
                };
                self.apply_effect(Effect::ItemTxnNoticed {
                    player: id,
                    txn,
                    notice,
                });
                Ok(())
            }
            Ok(None) => {
                // Nothing changes hands: the entry is taken and the slot answered.
                self.loot_settled(claim, true);
                if let Some(Ok(done)) = self.players.get(id).map(|p| p.player.loot_taken(slot)) {
                    self.queue_item_call(id, ItemCall::LootTaken(done));
                }
                Ok(())
            }
            Err(refusal) => {
                self.loot_settled(claim, false);
                Err(refusal)
            }
        }
    }

    /// Apply phase: `leaving` leaves the instance. Its pick-ups still waiting for their answers keep
    /// their entries claimed; each becomes an orphan that its answer settles
    /// ([`Self::settle_orphan_pick_up`]):
    /// - an answer not read yet: the instance keeps its receiver and the input phase polls it;
    /// - an answer read in this tick's input phase (its receiver is gone from `txn_replies`): its
    ///   `ItemTxnDone` is still ahead in this apply pass, because the player is removed by an earlier
    ///   effect of the same pass (the answer of another of its transactions disconnects it, K145;
    ///   re-review I-2). A player's leave comes after every answer of its tick, which settles them
    ///   first.
    pub(in crate::instance) fn keep_pending_pick_ups(&mut self, leaving: &mut InstancePlayer) {
        let character = leaving.player.character;
        let claims: Vec<(TxnId, LootClaim)> = leaving
            .player
            .pending_txns()
            .iter()
            .filter_map(|pending| match pending.notice {
                TxnNotice::Looted { claim, .. } => Some((pending.txn.id(), claim)),
                _ => None,
            })
            .collect();
        for (txn, claim) in claims {
            let done = leaving
                .txn_replies
                .iter()
                .position(|r| r.id == txn)
                .and_then(|index| leaving.txn_replies.remove(index))
                .map(|reply| reply.done);
            tracing::debug!(
                character_id = character.0,
                txn = txn.0,
                read = done.is_none(),
                "the player left before its pick-up's answer was applied; the answer still settles                  the entry"
            );
            self.loot.orphans.push(OrphanPickUp {
                character,
                txn,
                claim,
                done,
            });
        }
    }

    /// Apply phase: the answer of the pick-up `txn` of `character`, whose player left before it. A
    /// commit or an unknown outcome (K145) takes the entry, a refusal offers it again. `false` when
    /// `txn` is no such pick-up.
    pub(in crate::instance) fn settle_orphan_pick_up(
        &mut self,
        character: ro_util::CharacterId,
        txn: TxnId,
        result: Result<(), ItemTxnFailure>,
    ) -> bool {
        let Some(index) = self
            .loot
            .orphans
            .iter()
            .position(|o| o.character == character && o.txn == txn)
        else {
            return false;
        };
        let orphan = self.loot.orphans.swap_remove(index);
        let taken = match result {
            Ok(()) => true,
            Err(failure) => failure.is_outcome_unknown(),
        };
        tracing::debug!(
            character_id = character.0,
            txn = txn.0,
            taken,
            "pick-up of a player that left settled"
        );
        self.loot_settled(orphan.claim, taken);
        true
    }

    /// The pick-up of `claim` ended: `taken` (committed, or an outcome nobody knows: K145) takes the
    /// entry for good; otherwise it is offered again. A box that expired meanwhile is gone: nothing
    /// to settle.
    pub(in crate::instance) fn loot_settled(&mut self, claim: LootClaim, taken: bool) {
        if let Some(bx) = self.loot.boxes.get_mut(&claim.box_id) {
            bx.settle(claim.player, claim.slot, taken);
        }
    }

    /// The chest request: a dead or busy player is refused (busy: [`crate::player::Player::is_busy`] or
    /// on its way to another zone, P9-328), then the NPC gate when it names one, then one Exchange of the
    /// chest for the one lot it gives (K294). The roll's seed is drawn from the instance's RNG only once
    /// the room of the largest reward set is there ([`chest::opening`]), so a refused opening draws
    /// nothing.
    ///
    /// `wheel`: the request is `Server_ExchangeItemRun`, whose client wheel waits for
    /// `Client_ExchangeItemRunResult` without a timeout (`docs/phase-4/re-fortune-teller-exchange.md`):
    /// every refusal is answered with its [`chest::ChestResult`] (the client shows its own text), a commit
    /// with the won lot ([`TxnNotice::ChestOpened`]). A right-click over c2s 0x29 (K287 (1)) opened no
    /// wheel: its refusal is a chat line instead. The rule that a full bag refuses even when the chest is the last piece of its
    /// stack (its slot frees only by the opening) is kept: whether the official server counts that slot is
    /// unknown.
    pub(in crate::instance) fn open_chest(
        &mut self,
        id: PlayerId,
        npc: &ObjectRef,
        item: i32,
        slot: u8,
        wheel: bool,
    ) {
        let chest_item = ItemId(item);
        let Some(at) = SlotRef::new(crate::item::Container::Inventory, u16::from(slot)) else {
            self.record_slot_outside(id, "chest request names a slot outside the inventory");
            self.chest_refused(
                id,
                chest_item,
                ChestResult::Mismatch,
                chest::NOT_OPENED_TEXT,
                wheel,
            );
            return;
        };
        // The opening's time, from which a reward's minutes of life count (P9-302); a clock outside
        // the range of a timestamp gives no reward an end, so nothing is opened (as the pick-up).
        let Ok(now) = Timestamp::from_millisecond(self.clock.unix_millis()) else {
            self.chest_refused(
                id,
                chest_item,
                ChestResult::Mismatch,
                chest::NOT_OPENED_TEXT,
                wheel,
            );
            return;
        };
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if placed.player.is_dead() {
            // As `TryToLootBox` and `LootItem` (review n-7).
            tracing::debug!(item, "chest request of a dead player refused");
            self.chest_refused(
                id,
                chest_item,
                ChestResult::BusyOrDead,
                chest::NOT_OPENED_TEXT,
                wheel,
            );
            return;
        }
        // Every opening, with an NPC or without one (the right-click, a wheel without `pTargetNpc`): a
        // player at a stall, gathering, trading or with an Exchange that waits is busy, and so is one on
        // its way to another zone, as for the upgrade and the craft (P9-328; RE8-14's code 1).
        if placed.player.is_busy() || placed.transfer_pending() || placed.is_leaving() {
            tracing::debug!(item, "chest request of a busy player refused");
            self.chest_refused(
                id,
                chest_item,
                ChestResult::BusyOrDead,
                chest::NOT_OPENED_TEXT,
                wheel,
            );
            return;
        }
        // The 17.0.0 client never names an NPC here (`pTargetNpc` is always null, RE 35058d08c): the gate
        // below only judges a request that names one, which no client of the build sends.
        if npc.net_guid != 0 {
            let reference = crate::npc_interaction::NpcActorRef(npc.clone());
            if let Err(refusal) = crate::npc_interaction::gate(
                placed,
                &reference,
                crate::npc_interaction::NpcFunction::Chest,
                &self.view(),
                &content.mechanics,
            ) {
                tracing::debug!(%refusal, "chest request refused at the NPC gate");
                self.chest_refused(
                    id,
                    chest_item,
                    ChestResult::BusyOrDead,
                    chest::NOT_OPENED_TEXT,
                    wheel,
                );
                return;
            }
        }
        // K412 (3): the Christmas present box has no lots of its own; it gives the Stocking or an item of the New
        // Year pool of broken items.
        if chest_item == crate::broken_pool::PRESENT_BOX {
            self.open_present_box(id, at, wheel);
            return;
        }
        let rng = &mut self.rng;
        match chest::opening(&placed.player, chest_item, at, &content, now, || {
            rng.next_u32()
        }) {
            Ok(opening) => {
                let notice = if wheel {
                    TxnNotice::ChestOpened {
                        chest: chest_item,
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
                tracing::debug!(%error, item, "chest request refused");
                let result = ChestResult::of_refusal(error);
                self.chest_refused(id, chest_item, result, chest::refusal_text(error), wheel);
            }
        }
    }

    /// A refused chest opening of player `id`: for the wheel its `result`, for a right-click the chat line
    /// `text` (module documentation of [`chest`]).
    pub(in crate::instance) fn chest_refused(
        &mut self,
        id: PlayerId,
        chest_item: ItemId,
        result: ChestResult,
        text: &str,
        wheel: bool,
    ) {
        if wheel {
            let call = chest::exchange_result(result, chest_item, None);
            self.queue_item_call(id, ItemCall::ChestResult(Box::new(call)));
            return;
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let line = placed.player.bag_refusal(text);
        self.queue_tcp(id, TcpMessage::WriteLogFromServer(line));
    }
}

/// Whether `player` reaches a box at `bx` with its own hands: within `LootRangeCm` (K159, guessed: the
/// official reaches were 41 / 182 / 774 cm), whether a pet is out or not (the pet loots by itself,
/// `instance::pets`). The `DropBox_C` view radius serves relevancy only (G-P3-37). Compared in f64,
/// where both are exact; a distance that is not a number is out of reach.
fn in_reach(
    player: &crate::player::Player,
    bx: Vec3,
    mechanics: &ro_content::MechanicSettings,
) -> bool {
    let range_cm = mechanics.cm(ro_content::CmKey::LootRangeCm);
    f64::from(player.unit.position.distance(bx)) <= f64::from(range_cm)
}
