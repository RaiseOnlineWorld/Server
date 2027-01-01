//! The social services seen from an instance ([`crate::social`]): the character's side of a payment, the
//! players' projections, and the word that a player is in.
//!
//! The pass runs once at the end of apply, over this tick's [`InstanceInput::Social`]s: the leaves, the
//! commits and the joins of the tick are applied by then.
//!
//! **A payment** is an Exchange like any other ([`super::items`]): planned against the bag and the gold,
//! locked, applied after its commit; the player's leave waits for it. Only its record is another: it
//! carries the owner's change too, so the persistence writer commits both or neither. Points are paid the
//! same way with an Exchange that moves nothing ([`crate::player::points`] holds the price). The instance never
//! runs such an Exchange again by itself (a taken serial refuses it): the other half would be missing.

use std::sync::Arc;

use jiff::Timestamp;

use super::{Instance, InstanceInput};
use crate::death::DeathCall;
use crate::item::wire::ItemCall;
use crate::item::{
    Container, EconomyReason, Exchange, Give, Inventory, ItemInstance, ItemTxn, Settled, SlotRef,
    TxnAction, TxnError, TxnId, TxnNotice, TxnRequest, plan,
};
use crate::options::OptionCall;
use crate::persist::{PersistJob, SocialJob};
use crate::player::points::{PointCalendar, PriceKind};
use crate::social::market::Shelf;
use crate::social::{
    Asker, CharacterSide, ClanTag, Handing, PointPayment, PointPrice, SocialChange, SocialDelivery,
    SocialEvent, SocialInput, SocialPayment, SocialRefusal, SocialUpdate,
};
use crate::trade::may_not_be_traded;
use crate::unit::PlayerId;
use ro_db::PointPeriod;
use ro_db::clan::{Balances, ClanChange};
use ro_db::market::{Destination, MarketChange};
use ro_protocol::TcpMessage;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{Gold, ItemId};

/// The projection of one service for one player.
#[derive(Debug)]
struct Seen<T> {
    /// The service knows that the player is in.
    is_asked: bool,
    /// The service has answered at least once in this stay.
    has_answered: bool,
    version: u64,
    state: T,
}

impl<T: Default> Default for Seen<T> {
    fn default() -> Self {
        Self {
            is_asked: false,
            has_answered: false,
            version: 0,
            state: T::default(),
        }
    }
}

impl<T> Seen<T> {
    /// Takes `state` unless a newer one is known.
    fn take(&mut self, version: u64, state: T) {
        self.has_answered = true;
        if version >= self.version {
            self.version = version;
            self.state = state;
        }
    }
}

/// What the social services told of a player in this stay.
#[derive(Debug, Default)]
pub struct PlayerSocial {
    clan: Seen<Option<Arc<ClanTag>>>,
    /// The clan requests of its client (`clan.rs`).
    pub(super) clan_requests: super::clan::RequestWindow,
    /// Its window of the Clan Bank (`clan_bank.rs`).
    pub(super) bank: super::clan_bank::BankWindow,
    market: Seen<Arc<Shelf>>,
    /// What the friends and the party board know of the player (`instance::companions`).
    pub(super) companion: super::companions::Companion,
    /// The clan's bonuses its client is to be told (`instance::clan`, `Client_UpdateClanBonusses`).
    pub(super) bonuses: super::clan::BonusesShown,
}

impl PlayerSocial {
    /// The player's clan; `None` without one, and until the clans' owner has answered the entry.
    pub fn clan(&self) -> Option<&ClanTag> {
        self.clan.state.as_deref()
    }

    /// Whether the clans' owner has answered the entry: [`Self::clan`] is the player's clan, `None` meaning none.
    pub(super) fn knows_clan(&self) -> bool {
        self.clan.has_answered
    }

    /// What the player has in the market; empty until the market's owner has answered the entry.
    pub fn market(&self) -> &Shelf {
        &self.market.state
    }

    /// The version of [`Self::market`]: it grows with every change of it that is told.
    pub(super) fn market_version(&self) -> u64 {
        self.market.version
    }
}

/// The pieces `give` names, as slots of the inventory.
fn handed(inventory: &Inventory, give: Handing) -> Result<Vec<Give>, SocialRefusal> {
    let bag = Container::Inventory;
    match give {
        Handing::Nothing => Ok(Vec::new()),
        Handing::Of { serial, count } => {
            let at = inventory
                .find_serial(serial)
                .filter(|at| at.container() == bag)
                .ok_or(SocialRefusal::NotEnoughItems)?;
            let item = inventory.get(at).ok_or(SocialRefusal::NotEnoughItems)?;
            if may_not_be_traded(item).is_some() {
                return Err(SocialRefusal::Untradeable);
            }
            Ok(vec![Give { at, count }])
        }
        Handing::Kind { item, count } => {
            let free = |held: &ItemInstance| may_not_be_traded(held).is_none();
            pieces_of(inventory, item, count, free)
        }
        Handing::Exactly { item, count } => Ok(vec![exactly(inventory, &item, count)?]),
        Handing::Each(goods) => {
            let mut gives: Vec<Give> = Vec::with_capacity(goods.len());
            for (item, count) in goods {
                let give = exactly(inventory, &item, count)?;
                // One stack named twice would be given twice.
                if gives.iter().any(|other| other.at == give.at) {
                    return Err(SocialRefusal::Invalid);
                }
                gives.push(give);
            }
            Ok(gives)
        }
        Handing::UsedUp { item, count } => {
            let free = |held: &ItemInstance| {
                !crate::item::protection::is_protected(held.flag) && !held.is_test_shop_item
            };
            pieces_of(inventory, item, count, free)
        }
    }
}

/// The new name and the item's slot of a clan rename paid with the rename item (matrix-86 row 65, whose result names
/// the slot); `None` for any other payment, and for one that takes more than one slot.
fn renamed_by_item(change: &SocialChange, txn: &ItemTxn) -> Option<(String, u16)> {
    let SocialChange::Clan(ClanChange::Rename { to, price, .. }) = change else {
        return None;
    };
    if *price != Balances::default() {
        return None;
    }
    let mut slots = txn
        .touched()
        .into_iter()
        .filter(|at| at.container() == Container::Inventory);
    let slot = slots.next()?;
    slots.next().is_none().then(|| (to.clone(), slot.index()))
}

/// `count` pieces of the item `item`, which must still lie in the bag as it was when it was asked for.
fn exactly(inventory: &Inventory, item: &ItemInstance, count: u32) -> Result<Give, SocialRefusal> {
    let at = inventory
        .find_serial(item.serial)
        .filter(|at| at.container() == Container::Inventory)
        .ok_or(SocialRefusal::NotEnoughItems)?;
    // Used, merged, repaired or upgraded since.
    if inventory.get(at) != Some(item) {
        return Err(SocialRefusal::Busy);
    }
    if may_not_be_traded(item).is_some() {
        return Err(SocialRefusal::Untradeable);
    }
    Ok(Give { at, count })
}

/// `count` pieces of `item` out of the stacks that `may_go`, the lowest slot first.
fn pieces_of(
    inventory: &Inventory,
    item: ItemId,
    count: u32,
    may_go: impl Fn(&ItemInstance) -> bool,
) -> Result<Vec<Give>, SocialRefusal> {
    if count == 0 {
        return Err(SocialRefusal::Invalid);
    }
    let of_kind =
        |(at, held): &(SlotRef, &ItemInstance)| held.item == item && !inventory.is_locked(*at);
    let mut left = count;
    let mut gives = Vec::new();
    let mut is_kept = false;
    for (at, held) in inventory.iter(Container::Inventory).filter(of_kind) {
        if left == 0 {
            break;
        }
        if !may_go(held) {
            is_kept = true;
            continue;
        }
        let count = held.amount.min(left);
        left = left.saturating_sub(count);
        gives.push(Give { at, count });
    }
    match (left, is_kept) {
        (0, _) => Ok(gives),
        (_, true) => Err(SocialRefusal::Untradeable),
        (_, false) => Err(SocialRefusal::NotEnoughItems),
    }
}

impl Instance {
    /// Apply phase, once at its end (module documentation).
    pub(super) fn social_pass(&mut self) {
        for index in 0..self.inputs.len() {
            let Some(slot) = self.inputs.get_mut(index) else {
                break;
            };
            if !matches!(slot, Some(InstanceInput::Social(_))) {
                continue;
            }
            if let Some(InstanceInput::Social(delivery)) = slot.take() {
                self.on_social(*delivery);
            }
        }
        self.stall_pass();
        self.market_pass();
        self.clan_bank_pass();
        self.show_clan_bonuses();
        self.report_entries();
        self.report_cards();
    }

    fn on_social(&mut self, delivery: SocialDelivery) {
        let SocialDelivery { to, input } = delivery;
        let here = self.player_id(to.character).filter(|id| {
            self.players
                .get(*id)
                .is_some_and(|placed| placed.admission == to.admission)
        });
        let Some(id) = here else {
            input.absent();
            return;
        };
        match input {
            SocialInput::Pay(payment) => self.start_payment(id, *payment),
            SocialInput::PayPoints(payment) => self.start_point_payment(id, *payment),
            SocialInput::Event(SocialEvent::Clan(event)) => self.on_clan_event(id, event),
            SocialInput::Update(projection) => {
                let (version, update) = projection.take();
                let known = self.players.get_mut(id).map(|placed| {
                    match update {
                        SocialUpdate::Clan(clan) => placed.social.clan.take(version, clan),
                        SocialUpdate::Market(own) => placed.social.market.take(version, own),
                    }
                    placed.social.clan.state.clone()
                });
                if let Some(clan) = known {
                    self.set_clan(id, clan);
                    // With its clan known, a player in the Sevenfold zone asks for its place (P11-098).
                    self.enter_sevenfold(id);
                }
            }
            SocialInput::Refused(reason) => self.service_line(id, reason.text(), false),
            SocialInput::MarketRefused(reason, ask) => {
                if self.market_refused(id, reason, ask) {
                    self.service_line(id, reason.text(), false);
                }
            }
            SocialInput::Forbidden(what) => {
                self.is_refused(id, what);
            }
            SocialInput::Bank(word) => self.on_bank_word(id, word),
            SocialInput::NotOnline => {
                let line = OptionCall::SystemLine(crate::player::rpc_out::whisper_not_online());
                if let Some(session) = self.udp_session_mut(id) {
                    session.queue_option_call(line);
                }
            }
            SocialInput::Item(record) => {
                self.queue_tcp(id, TcpMessage::ChatItemLink(Arc::unwrap_or_clone(record)));
            }
            SocialInput::Finder(word, receipt) => {
                self.on_board_word(id, word);
                if let Some(receipt) = receipt {
                    receipt.arrived();
                }
            }
        }
    }

    /// Starts the character's side of `payment`. Whatever stops it answers the ticket.
    fn start_payment(&mut self, id: PlayerId, payment: SocialPayment) {
        let SocialPayment {
            side,
            change,
            ticket,
        } = payment;
        let mut txn = match self.plan_side(id, side) {
            Ok(txn) => txn,
            Err(reason) => {
                ticket.refuse(reason);
                return;
            }
        };
        self.next_txn_id = self.next_txn_id.saturating_add(1);
        txn.stamp(TxnId(self.next_txn_id));
        let (delta, cap) = (Gold(txn.gold_delta()), self.item_deps.gold_carry_cap);
        // At a merchant the client waits for what it bought; its purchase names the line of its list.
        let bought = match &change {
            SocialChange::Market(MarketChange::Buy {
                listing,
                amount,
                to: Destination::Bag,
                ..
            }) => self
                .line_viewed(id, *listing)
                .zip(u32::try_from(*amount).ok()),
            _ => None,
        };
        let notice = match bought {
            Some((line, count)) => TxnNotice::StallBought {
                delta,
                cap,
                line,
                count,
            },
            None => match renamed_by_item(&change, &txn) {
                Some((name, slot)) => TxnNotice::ClanRenamed {
                    delta,
                    cap,
                    name,
                    slot,
                },
                None => TxnNotice::Payment { delta, cap },
            },
        };
        let is_market = matches!(&change, SocialChange::Market(_));
        // `retried`: a taken serial refuses it (module documentation). Every way that does not reach the
        // writer drops the ticket, which then says that nothing was written.
        let started = self.try_start_job(id, txn, true, notice, |record, done| {
            PersistJob::Social(SocialJob {
                character: record.character,
                record: change.with(record),
                done,
                ticket,
            })
        });
        match started {
            Err(failure) => tracing::debug!(?id, %failure, "social payment not started"),
            Ok(_) if is_market => self.pays_market(id),
            Ok(_) => {}
        }
    }

    /// Starts a payment of points. The price leaves the player's hands at once and comes back when the
    /// payment ends as refused ([`Self::settle_point_price`]).
    fn start_point_payment(&mut self, id: PlayerId, payment: PointPayment) {
        let PointPayment {
            price,
            change,
            ticket,
        } = payment;
        let Some(period) = self.point_period() else {
            ticket.refuse(SocialRefusal::Busy);
            return;
        };
        if let Err(reason) = self.check_price(id, &price) {
            ticket.refuse(reason);
            return;
        }
        let Some(placed) = self.players.get_mut(id) else {
            ticket.refuse(SocialRefusal::NotPlaying);
            return;
        };
        let character = placed.player.character;
        if placed.player.rewards.has_battle_points() {
            // The payment writes the points earned so far without the rewards they came from: a save that marks
            // those delivered goes first (Phase 7 Task 7).
            let joined_at = placed.conn.as_ref().map(|conn| conn.joined_at);
            let in_game = joined_at.map_or(std::time::Duration::ZERO, |at| {
                self.tick_at.saturating_duration_since(at)
            });
            let snapshot = placed.player.snapshot_after(in_game, None);
            super::tick::queue_snapshot(&self.persist, placed, snapshot, Some(period));
        }
        self.next_txn_id = self.next_txn_id.saturating_add(1);
        let txn_id = TxnId(self.next_txn_id);
        let mut txn = ItemTxn::without_items(
            character,
            0,
            EconomyReason::Gold(price.reason),
            price.counterpart,
        );
        txn.stamp(txn_id);
        let carried = placed
            .player
            .hold_points(txn_id, price.change, period, PriceKind::ClanGift);
        let Some(side) = price.side(character, carried) else {
            ticket.refuse(SocialRefusal::Invalid);
            self.settle_point_price(id, txn_id, Settled::NotWritten);
            return;
        };
        let at =
            Timestamp::from_millisecond(self.clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH);
        let Some(record) = change.with_points(side, at) else {
            ticket.refuse(SocialRefusal::Invalid);
            self.settle_point_price(id, txn_id, Settled::NotWritten);
            return;
        };
        let notice = TxnNotice::Payment {
            delta: Gold(0),
            cap: self.item_deps.gold_carry_cap,
        };
        let started = self.try_start_job(id, txn, true, notice, |_, done| {
            PersistJob::Social(SocialJob {
                character,
                record,
                done,
                ticket,
            })
        });
        if let Err(failure) = started {
            tracing::debug!(?id, %failure, "payment of points not started");
            self.settle_point_price(id, txn_id, Settled::NotWritten);
        }
    }

    fn check_price(&self, id: PlayerId, price: &PointPrice) -> Result<(), SocialRefusal> {
        let placed = self.players.get(id).ok_or(SocialRefusal::NotPlaying)?;
        if placed.transfer_pending() || placed.is_leaving() {
            return Err(SocialRefusal::ChangingZone);
        }
        if placed.player.covers_points(&price.change) {
            Ok(())
        } else {
            Err(SocialRefusal::NotEnoughPoints)
        }
    }

    /// The payment `txn` of player `id` ended: a price of points stays paid or comes back, and the client
    /// gets its new numbers; a price in experience is taken from memory once it committed (P9-481). Nothing for
    /// a transaction without such a price.
    pub(super) fn settle_point_price(&mut self, id: PlayerId, txn: TxnId, settled: Settled) {
        let experience = self
            .players
            .get_mut(id)
            .and_then(|placed| placed.player.settle_experience(txn, settled));
        if let Some((amount, reason)) = experience {
            self.lose_exp(id, ro_util::Exp(amount), reason);
        }
        let price = self
            .players
            .get_mut(id)
            .and_then(|placed| placed.player.settle_points(txn, settled));
        let Some((price, kind)) = price else {
            return;
        };
        self.show_points(id, price.loyalty != 0, price.action_points != 0);
        if kind == PriceKind::ClanGift
            && price.loyalty != 0
            && let Some(placed) = self.players.get(id)
        {
            let (done, left) = (settled == Settled::Committed, placed.player.loyalty);
            let call =
                crate::social::clan::wire::donated(done, left, price.loyalty.saturating_neg());
            self.queue_clan_call(id, call);
        }
    }

    /// Tells the client of player `id` its battle points and its action points.
    pub(super) fn show_points(&mut self, id: PlayerId, battle_points: bool, action_points: bool) {
        let Some(player) = self.players.get(id).map(|placed| &placed.player) else {
            return;
        };
        let shown = battle_points.then(|| DeathCall::LoyaltyChange(player.loyalty_change()));
        let action = action_points.then_some(pawn::SendClientActionPointsChangeParams {
            newi_action_points: Some(player.action_points),
        });
        if let Some(call) = shown {
            self.queue_death_call(id, call);
        }
        if let Some(params) = action {
            self.queue_item_call(id, ItemCall::ActionPoints(params));
        }
    }

    /// The month of points now; `None` when the wall clock is out of range.
    pub(super) fn point_period(&self) -> Option<PointPeriod> {
        let at = Timestamp::from_millisecond(self.clock.unix_millis()).ok()?;
        let session = &self.session;
        PointCalendar::from_mechanics(&session.content.mechanics, session.server_zone).period(at)
    }

    /// The Exchange of `side`, checked against what the player holds now.
    fn plan_side(&self, id: PlayerId, side: CharacterSide) -> Result<ItemTxn, SocialRefusal> {
        let placed = self.players.get(id).ok_or(SocialRefusal::NotPlaying)?;
        if placed.transfer_pending() || placed.is_leaving() {
            return Err(SocialRefusal::ChangingZone);
        }
        let limits = self.txn_limits(id).ok_or(SocialRefusal::NotPlaying)?;
        let player = &placed.player;
        let exchange = Exchange {
            receive: side.receive,
            give: handed(&player.inventory, side.give)?,
            gold_delta: side.gold_delta,
            reason: side.reason,
            counterpart: side.counterpart,
        };
        let request = TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(exchange),
        };
        let items = &self.session.content.items;
        plan(&player.inventory, player.gold, items, &limits, request).map_err(|error| {
            if matches!(error, TxnError::ReasonMismatch) {
                tracing::error!(
                    character_id = player.character.0,
                    "social payment of no change"
                );
            }
            SocialRefusal::from(error)
        })
    }

    /// Tells the services which players are in; a full queue is asked again on the next tick.
    fn report_entries(&mut self) {
        let Some(ports) = self.session.transfers.social() else {
            return;
        };
        for placed in self.players.values_mut() {
            let by = Asker {
                character: placed.player.character,
                admission: placed.admission,
            };
            let clan = &mut placed.social.clan;
            if !clan.is_asked {
                clan.is_asked = ports.clan.entered(by);
            }
            let market = &mut placed.social.market;
            if !market.is_asked {
                market.is_asked = ports.market.entered(by);
            }
        }
    }

    /// The clan of `character`, if it plays here.
    pub fn clan_of(&self, character: ro_util::CharacterId) -> Option<&ClanTag> {
        let id = self.player_id(character)?;
        self.players.get(id)?.social.clan()
    }

    /// What `character` has in the market, if it plays here.
    pub fn market_of(&self, character: ro_util::CharacterId) -> Option<&Shelf> {
        let id = self.player_id(character)?;
        Some(self.players.get(id)?.social.market())
    }
}
