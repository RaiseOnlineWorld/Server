//! The inventory on the wire in the instance (plan Phase 3 Task 19): the client's inventory RPCs
//! (apply phase, [`Instance::on_item_rpc`]), the records a transaction's notice sends
//! ([`crate::item::notice`]) and the inventory RPCs queued on a player's UDP session.
//!
//! Every handler plans through [`crate::item::inbound`] (read-only) and applies the effects it
//! returns, like the other UDP requests of the inbound seam. A noticed transaction starts here
//! ([`Instance::start_noticed_txn`]) and runs through the item transaction core of `items.rs`.

use super::Instance;
use crate::effect::Effect;
use crate::item::inbound::{
    clear_request, delete_log, destroy_request, refresh_request, sort_request,
};
use crate::item::notice::{CLEAR_OPERATION, DESTROY_OPERATION};
use crate::item::service::may_act;
use crate::item::{
    Container, ItemCall, ItemInstance, ItemOp, ItemRpc, ItemTxn, ItemTxnFailure, Outgoing,
    SlotChange, SlotRef, TxnId, TxnNotice, bag, bank,
};
use crate::moderation::punishment::Forbidden;
use crate::npc_interaction::NpcActorRef;
use crate::unit::PlayerId;

/// What the client reads when a mount or pet is registered at a wrong moment (`guessed`; the text of the
/// item services).
const BUSY_TEXT: &str = "You are busy right now!";

/// A noticed transaction that started ([`Instance::begin_noticed_txn`]) and whose announcement
/// waits for [`Instance::finish_noticed_txn`].
pub(super) struct StartedTxn {
    player: PlayerId,
    notice: TxnNotice,
    cleared: Vec<ItemInstance>,
    /// The change to announce; `None` for an exchange that waits for its commit.
    change: Option<Effect>,
}

impl Instance {
    /// An inventory RPC of the player `id` between ticks, as if its client sent it, through the inbound
    /// seam's gates ([`may_act`] and the punishments). Test support only (a player without a
    /// connection, the anti-dupe simulation): production takes requests from the UDP session.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn item_request(&mut self, id: PlayerId, rpc: ItemRpc) {
        self.on_item_rpc(id, rpc);
    }

    /// Apply phase: one inventory RPC of the player `id` (the inbound seam).
    pub(super) fn on_item_rpc(&mut self, id: PlayerId, rpc: ItemRpc) {
        // `PunishmentWarehouseBlock`, as in the official handler (`crate::item::bank`): nothing is carried out
        // or answered but the client's line about the punishment.
        if matches!(rpc, ItemRpc::Bank(_) | ItemRpc::BankGold(_))
            && self.is_refused(id, Forbidden::Warehouse)
        {
            return;
        }
        let Some(limits) = self.txn_limits(id) else {
            return;
        };
        let items = &self.session.content.items;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let effects = match rpc {
            ItemRpc::Destroy { slot } => destroy_request(player, id, slot, items, &limits),
            ItemRpc::Sort => sort_request(player, id, items, &limits),
            ItemRpc::Refresh => refresh_request(player, id),
            ItemRpc::ClearMyInventory => clear_request(player, id, items, &limits),
            ItemRpc::DeleteLog(log) => {
                delete_log(player, &log);
                Vec::new()
            }
            ItemRpc::Bag(request) => {
                if !may_act(placed, self.tick_at) {
                    // Without an answer, as the official handler (`crate::item::bag`).
                    tracing::debug!(
                        character_id = player.character.0,
                        "bag operation of a player that may not act now"
                    );
                    return;
                }
                let Ok(now) = jiff::Timestamp::from_millisecond(self.clock.unix_millis()) else {
                    return;
                };
                bag::bag_process(
                    player,
                    id,
                    &bag::BagRequest::of(&request),
                    items,
                    &limits,
                    now,
                )
            }
            ItemRpc::Bank(request) => {
                bank::bank_request(placed, id, &request, &self.view(), self.tick_at)
            }
            ItemRpc::BankGold(request) => {
                bank::gold_request(placed, id, &request, &self.view(), self.tick_at)
            }
            ItemRpc::Service(request) => {
                self.on_service_rpc(id, request);
                return;
            }
            ItemRpc::ShowItem(asked) => {
                self.show_item_link(id, &asked);
                return;
            }
            ItemRpc::ReportChat(report) => {
                self.on_chat_report(id, &report);
                return;
            }
            ItemRpc::JoinChannel { kind, channel } => {
                self.on_join_channel(id, kind, channel);
                return;
            }
            ItemRpc::WebShop(request) => {
                self.on_web_shop_send(id, &request);
                return;
            }
            ItemRpc::AnimalExchange { slot, item } => {
                if !may_act(placed, self.tick_at) {
                    tracing::debug!(
                        character_id = player.character.0,
                        "animal registration of a player that may not act now refused"
                    );
                    self.service_line(id, BUSY_TEXT, false);
                    return;
                }
                let Ok(now) = jiff::Timestamp::from_millisecond(self.clock.unix_millis()) else {
                    return;
                };
                crate::animal::register_request(
                    player,
                    id,
                    slot,
                    item,
                    &self.session.content,
                    &limits,
                    now,
                )
            }
            // Task 22: a repair passes the NPC interaction gate (`equipment::repair_request`).
            ItemRpc::EquipRepair { slot, npc } => {
                // An absent enum parameter is 0 (the engine does not send a zero parameter).
                let slot = slot.unwrap_or(ro_protocol::enums::EquipmentType::Rightear);
                match crate::equipment::equipment_slot(slot) {
                    Some(at) => {
                        let view = self.view();
                        crate::equipment::repair_request(placed, id, at, &NpcActorRef(npc), &view)
                    }
                    None => vec![repair_slot_violation(player)],
                }
            }
            ItemRpc::InventoryRepair { slot, npc } => {
                match u16::try_from(slot)
                    .ok()
                    .and_then(|index| SlotRef::new(Container::Inventory, index))
                {
                    Some(at) => {
                        let view = self.view();
                        crate::equipment::repair_request(placed, id, at, &NpcActorRef(npc), &view)
                    }
                    None => vec![repair_slot_violation(player)],
                }
            }
        };
        for effect in effects {
            self.apply_effect(effect);
        }
    }

    /// Apply phase, [`Effect::ItemTxnNoticed`]: starts a planned transaction and tells its owner's
    /// client with `notice` once it is carried out or refused (Task 19; a pending exchange keeps the
    /// notice until its reply). Whether it was carried out or now waits for its commit (`false`:
    /// refused, nothing changed).
    pub(super) fn start_noticed_txn(
        &mut self,
        player: PlayerId,
        txn: ItemTxn,
        notice: TxnNotice,
    ) -> bool {
        match self.begin_noticed_txn(player, txn, notice) {
            Some(started) => {
                self.finish_noticed_txn(started);
                true
            }
            None => false,
        }
    }

    /// The id the next transaction gets, for a caller that has to hold something under it first.
    pub(super) fn upcoming_txn_id(&self) -> TxnId {
        TxnId(self.next_txn_id.saturating_add(1))
    }

    /// The first half of [`Self::start_noticed_txn`]: starts `txn` (a Consume or a Rearrange is
    /// carried out on the inventory here, an exchange is locked) and keeps its announcement for
    /// [`Self::finish_noticed_txn`], so that a caller can judge it before anything else changes and
    /// write its records later in the same apply pass (Task 25's landing, review I-1). `None`:
    /// refused, nothing changed, its refusal told.
    pub(super) fn begin_noticed_txn(
        &mut self,
        player: PlayerId,
        mut txn: ItemTxn,
        notice: TxnNotice,
    ) -> Option<StartedTxn> {
        if self.stores_too_fast(player, &txn, &notice) {
            self.tell_too_fast(player, &notice);
            return None;
        }
        self.next_txn_id = self.next_txn_id.saturating_add(1);
        txn.stamp(TxnId(self.next_txn_id));
        let id = txn.id();
        // An equipment change is planned only while no exchange of the player waits for its
        // commit (it could lower the maximum weight a pending purchase reserved); an exchange an
        // earlier effect of this pass started is judged here again (final review B m-1).
        let equipment_change =
            matches!(notice, TxnNotice::Equip { .. } | TxnNotice::Unequip { .. });
        let locked = self
            .players
            .get(player)
            .is_some_and(|placed| placed.player.inventory.has_locks());
        let started = if equipment_change && locked {
            tracing::debug!(
                ?player,
                "equipment change while an exchange started in this pass waits: refused"
            );
            Err(ItemTxnFailure::Stale)
        } else {
            Ok(())
        };
        // The items a clear deletes, for their trace lines once it is carried out.
        let cleared = self.deleted_items(player, &txn, &notice);
        match started.and_then(|()| self.try_start_item_txn(player, txn, false, notice.clone())) {
            Ok(change) => Some(StartedTxn {
                player,
                notice,
                cleared,
                change,
            }),
            Err(failure) => {
                self.apply_effect(Effect::ItemTxnRefused {
                    player,
                    txn: id,
                    failure,
                });
                self.tell_refused(player, &notice);
                None
            }
        }
    }

    /// [`Self::begin_noticed_txn`] for the item of a cast (K173 (1)): `txn` is carried out in memory
    /// and its pieces kept in the player's ledger, never queued ([`Instance::try_keep_consume`]).
    /// `None`: refused, nothing changed, its refusal told.
    pub(super) fn begin_kept_consume(
        &mut self,
        player: PlayerId,
        mut txn: ItemTxn,
        notice: TxnNotice,
    ) -> Option<StartedTxn> {
        self.next_txn_id = self.next_txn_id.saturating_add(1);
        txn.stamp(TxnId(self.next_txn_id));
        let id = txn.id();
        match self.try_keep_consume(player, &txn) {
            Ok(change) => Some(StartedTxn {
                player,
                notice,
                cleared: Vec::new(),
                change,
            }),
            Err(failure) => {
                self.apply_effect(Effect::ItemTxnRefused {
                    player,
                    txn: id,
                    failure,
                });
                self.tell_refused(player, &notice);
                None
            }
        }
    }

    /// The second half of [`Self::start_noticed_txn`]: announces a transaction that was carried out
    /// (an exchange that waits for its commit announces nothing yet).
    pub(super) fn finish_noticed_txn(&mut self, started: StartedTxn) {
        let StartedTxn {
            player,
            notice,
            cleared,
            change,
        } = started;
        if let Some(effect) = change {
            let changes = self.apply_change(player, effect);
            self.tell_applied(player, &notice, &changes, &cleared);
        }
    }

    /// Applies the change `effect` of a carried-out transaction: its slots, and whether the carried weight
    /// moved, which the change then told with s2c 0x12.
    pub(super) fn apply_change(&mut self, player: PlayerId, effect: Effect) -> AppliedChange {
        let carried = |instance: &Self| {
            instance
                .players
                .get(player)
                .map(|placed| placed.player.weight.carried)
        };
        let before = carried(self);
        let slots = changes_of(&effect);
        self.apply_effect(effect);
        AppliedChange {
            slots,
            weight_told: carried(self) != before,
        }
    }

    /// The items `txn` deletes when `notice` is a clear (their trace lines); empty otherwise.
    pub(super) fn deleted_items(
        &self,
        player: PlayerId,
        txn: &ItemTxn,
        notice: &TxnNotice,
    ) -> Vec<ItemInstance> {
        if *notice != TxnNotice::Clear {
            return Vec::new();
        }
        let Some(placed) = self.players.get(player) else {
            return Vec::new();
        };
        txn.ops()
            .iter()
            .filter_map(|op| match op {
                ItemOp::Delete { at, .. } => placed.player.inventory.get(*at).copied(),
                _ => None,
            })
            .collect()
    }

    /// Apply phase: the transaction a notice belongs to was carried out as `change`.
    pub(super) fn tell_applied(
        &mut self,
        player: PlayerId,
        notice: &TxnNotice,
        change: &AppliedChange,
        cleared: &[ItemInstance],
    ) {
        let changes = change.slots.as_slice();
        // Task 22: a change of the worn items runs the stat recalc before the records are written.
        let stats = self.refresh_stats_after(player, changes);
        // Phase 4 Task 13: a rider's set bonus follows the worn items.
        self.animals_after(player, changes);
        let Some(placed) = self.players.get(player) else {
            return;
        };
        let character = placed.player.character;
        if let TxnNotice::Looted { claim, .. } = notice {
            // Matrix-86 #50: the rest of the party hears of an item taken from the box it shares.
            self.tell_party_loot(player, *claim);
            self.loot_settled(*claim, true);
            // K308 (5): a unique item is announced to everybody once it is the player's.
            self.announce_pick_up(player, changes);
        }
        if let TxnNotice::Registered(entry) = notice {
            tracing::info!(
                character_id = character.0,
                serial = entry.serial.0,
                item_id = entry.item.0,
                "mount or pet registered"
            );
            self.animal_added(player, entry);
        }
        let Some(placed) = self.players.get(player) else {
            return;
        };
        match notice {
            TxnNotice::Destroy { item, .. } => trace_deletion(character, item, DESTROY_OPERATION),
            TxnNotice::Clear => {
                for item in cleared {
                    trace_deletion(character, item, CLEAR_OPERATION);
                }
            }
            _ => {}
        }
        // The transaction was carried out. A record that cannot be written costs the client its view of
        // the items and the gold only; what the transaction changed beside them follows all the same.
        let out = notice
            .applied(&placed.player, changes)
            .unwrap_or_else(|error| {
                tracing::error!(
                    character_id = character.0,
                    %error,
                    "inventory answer not written"
                );
                Outgoing::default()
            });
        let rest = self.deliver_with_stats(player, notice, out, stats, change.weight_told);
        self.deliver(player, rest);
        if let TxnNotice::Upgraded(upgrade) = notice {
            self.show_anvil_effect(player, upgrade);
            // K309 (5): a success to +9 or higher is announced to everybody once it is committed.
            self.announce_upgrade(player, upgrade, changes);
            // F 31048: an Epic or Unique attempt from +7 to +9 pays action points.
            self.earn_upgrade_action_points(player, upgrade);
        }
        if let TxnNotice::Awakened { took_points, .. } = notice {
            self.awakened(player, *took_points);
        }
        if let TxnNotice::HelperCharged = notice {
            self.helper_status_due(player);
        }
        if let TxnNotice::CharacterService(service) = notice {
            self.service_committed(player, service);
        }
        if let TxnNotice::Crafted(craft) = notice {
            self.crafted(player, craft);
        }
        if let TxnNotice::SignIn = notice {
            self.sign_in_given(player);
        }
        if let TxnNotice::Bingo { code, .. } = notice {
            self.send_bingo_card(player, *code);
        }
        if let TxnNotice::Gathered(gathered) = notice {
            self.turn_committed(player, gathered);
        }
        if let TxnNotice::SlotTeleport(trip) = notice {
            self.slot_trip(player, trip);
        }
        if let TxnNotice::Bought {
            kingdom_tax: Some((nation, tax)),
            ..
        } = notice
        {
            self.report_kingdom_tax(*nation, *tax);
        }
    }

    /// Apply phase: the transaction a notice belongs to was refused; nothing changed.
    pub(super) fn tell_refused(&mut self, player: PlayerId, notice: &TxnNotice) {
        if let TxnNotice::Looted { claim, .. } = notice {
            self.loot_settled(*claim, false);
        }
        if let TxnNotice::Crafted(craft) = notice {
            self.craft_failed(player, craft);
        }
        if let TxnNotice::SignIn = notice {
            self.refuse_sign_in(player, crate::daily::sign_in::SignInRefusal::Failed);
        }
        if let TxnNotice::Bingo { code, .. } = notice {
            self.send_bingo_card(player, crate::daily::bingo::failure_of(*code));
        }
        if let TxnNotice::Quest(quest) = notice {
            self.quest_txn_refused(player, quest);
        }
        if let TxnNotice::Gathered(gathered) = notice {
            self.turn_refused(gathered);
        }
        let Some(placed) = self.players.get_mut(player) else {
            return;
        };
        if matches!(notice, TxnNotice::Expired { .. }) {
            placed.expire_apart = true;
        }
        match notice.refused(&placed.player) {
            Ok(out) => self.deliver(player, out),
            Err(error) => tracing::error!(
                character_id = placed.player.character.0,
                %error,
                "inventory refusal not written"
            ),
        }
    }

    /// Queues a notice's records.
    fn deliver(&mut self, player: PlayerId, out: Outgoing) {
        for msg in out.tcp {
            self.queue_tcp(player, msg);
        }
        for call in out.calls {
            self.queue_item_call(player, call);
        }
    }

    /// Apply phase, [`Effect::SendItemRpc`]: queues `call` on the player's UDP session; nothing for
    /// a player without one.
    pub(super) fn queue_item_call(&mut self, player: PlayerId, call: ItemCall) {
        let character = self.players.get(player).map(|p| p.player.character);
        match self.udp_session_mut(player) {
            Some(session) => session.queue_item_call(call),
            None => tracing::debug!(
                character_id = character.map(|c| c.0),
                rpc = call.name(),
                "inventory rpc of a player without a udp session dropped"
            ),
        }
    }
}

/// A repair naming a slot outside its container (R-PROTO-7, R-SEC-3).
fn repair_slot_violation(player: &crate::player::Player) -> Effect {
    Effect::Violation(crate::violation::Violation::slot_outside(
        player.character,
        "repair names a slot outside its container",
    ))
}

/// A carried-out change of the items ([`Instance::apply_change`]).
#[derive(Debug)]
pub(super) struct AppliedChange {
    /// The slots it changed.
    pub slots: Vec<SlotChange>,
    /// Whether the carried weight moved and was told.
    pub weight_told: bool,
}

/// The slots an [`Effect::InventoryChanged`] names; none for any other effect.
pub(super) fn changes_of(effect: &Effect) -> Vec<SlotChange> {
    match effect {
        Effect::InventoryChanged { changes, .. } => changes.clone(),
        _ => Vec::new(),
    }
}

/// The trace line of a deletion, with the fields of the client's `AddDeleteItemLogCPP`: the serial,
/// the item, the amount and the deletion kind. A deletion writes no economy row (D-1, K133).
fn trace_deletion(
    character: ro_util::CharacterId,
    item: &ItemInstance,
    operation: ro_protocol::enums::EItemDeleteOperationType,
) {
    tracing::info!(
        character_id = character.0,
        item_serial = item.serial.0,
        item_id = item.item.0,
        amount = item.amount,
        delete_operation = ?operation,
        "item destroyed"
    );
}
