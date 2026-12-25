//! The stalls players stand behind, in the instance (Phase 6 Task 16a, [`crate::stall`]). Everything runs
//! in the apply phase: the requests of the inbound seam and [`Instance::stall_pass`] at the end of the tick.
//!
//! **A sale is a trade.** It goes the way of a player trade's Exchange (`trade/commit.rs`): both sides
//! planned, locked, written in one database transaction, carried out in one pass; its answer comes back
//! here ([`Instance::sale_done`], [`Instance::sale_failed`]). One sale of a stall runs at a time, the next
//! buyers wait and are judged on what it left, so the last piece is sold once.
//!
//! **What holds a line's slot.** The stall, as an offer, while it is open; the Exchange, as a lock, while a
//! sale of the line is written; the stall again when pieces are left. It is free when the line is sold out
//! or the stall is closed. A stall that closes while a sale is written frees the other slots at once and
//! that one when the sale ends.

use std::collections::{BTreeMap, VecDeque};

use glam::Vec3;
use jiff::Timestamp;
use ro_db::market::ListingKind;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{EAuctionHouseErrorCode as Code, MerchantState};
use ro_protocol::structs::PazarSlotInfo;
use ro_protocol::ue::ObjectRef;

use super::Instance;
use super::market_desk::TakeRequest;
use super::trade::{Sale, Stage, Trade, Unshown};
use crate::item::{ItemCall, TxnError};
use crate::moderation::punishment::Forbidden;
use crate::player::PlayerError;
use crate::progression::PawnTarget;
use crate::stall::wire::{StallCall, buy_failed, preview};
use crate::stall::{Line, SPACING_CM, STEP_CM, StallRpc, WAITING_MAX, lines_of};
use crate::trade::Offer;
use crate::unit::{PlayerId, UnitRef};

/// A purchase that waits for the sale before it.
#[derive(Debug, Clone, Copy)]
struct Wanted {
    buyer: PlayerId,
    line: i32,
    count: i32,
}

/// An open stall.
#[derive(Debug)]
struct Stall {
    /// Its number: a sale of an older stall of the same player never touches this one.
    id: u64,
    /// The lines; `None`: sold out.
    lines: Vec<Option<Line>>,
    /// Where its owner stood when it opened.
    at: Vec3,
    /// When it opened.
    since: Timestamp,
    /// The line whose sale is written.
    selling: Option<usize>,
    waiting: VecDeque<Wanted>,
}

/// The stalls of an instance.
#[derive(Debug, Default)]
pub(super) struct Stalls {
    last: u64,
    open: BTreeMap<PlayerId, Stall>,
    /// Who looks at whose stall.
    viewing: BTreeMap<PlayerId, PlayerId>,
}

impl Stalls {
    fn viewers(&self, owner: PlayerId) -> Vec<PlayerId> {
        self.viewing
            .iter()
            .filter(|(_, seen)| **seen == owner)
            .map(|(viewer, _)| *viewer)
            .collect()
    }
}

/// The code a buyer hears for a side that does not fit.
fn code_of(error: TxnError) -> Code {
    match error {
        TxnError::NotEnoughGold => Code::InsufficientBalance,
        TxnError::NotEnough(_) | TxnError::EmptySlot(_) => Code::ItemAmountInsufficient,
        _ => Code::UpdatePazar,
    }
}

impl Instance {
    /// Apply phase: one stall request of the player `id` (the inbound seam).
    pub(super) fn on_stall_rpc(&mut self, id: PlayerId, rpc: StallRpc) {
        // What sells, buys or takes; looking, closing and taking back stay open to a punished player.
        let answer = match &rpc {
            StallRpc::MayOpen => Some(Some(StallCall::NotAllowed)),
            StallRpc::Open { .. } | StallRpc::Offer { .. } | StallRpc::Order { .. } => {
                Some(Some(StallCall::OpenFailed))
            }
            StallRpc::Buy { .. } | StallRpc::Deal(_) => Some(Some(buy_failed(Code::UpdatePazar))),
            StallRpc::TakeFromBox { .. } => Some(None),
            _ => None,
        };
        if let Some(answer) = answer
            && self.is_refused(id, Forbidden::Merchant)
        {
            if let Some(answer) = answer {
                self.stall_call(id, answer);
            }
            return;
        }
        match rpc {
            StallRpc::MayOpen => {
                if let Some(why) = self.stall_refused(id) {
                    self.stall_text(id, why);
                    self.stall_call(id, StallCall::NotAllowed);
                }
            }
            StallRpc::Open { hired, goods } => self.open_stall(id, hired, &goods),
            StallRpc::Own => {
                let lines = self.stalls.open.get(&id).map(|stall| &stall.lines);
                let lines = lines.map_or(&[][..], |lines| &lines[..]);
                if let Some(placed) = self.players.get(id) {
                    let call = placed.player.stall_own(lines);
                    self.stall_record(id, call);
                }
            }
            StallRpc::View { owner } => self.view_stall(id, owner.as_ref()),
            StallRpc::StopViewing => {
                self.stop_viewing(id);
                self.stop_viewing_merchant(id);
            }
            StallRpc::Close => {
                if self.stalls.open.contains_key(&id) {
                    self.close_stall(id, "closed by its owner");
                }
            }
            StallRpc::Buy { line, count } if self.views_merchant(id) => {
                self.buy_from_merchant(id, line, count);
            }
            StallRpc::Buy { line, count } => self.buy_from_stall(id, line, count),
            StallRpc::ViewHired { merchant } => self.view_merchant(id, merchant.as_ref()),
            StallRpc::Offer { goods } => self.make_orders(id, ListingKind::Sale, &goods),
            StallRpc::Order { goods } => self.make_orders(id, ListingKind::BuyOrder, &goods),
            StallRpc::Deal(deal) => self.deal(id, deal),
            StallRpc::TakeBack { listing } => self.take_back(id, listing),
            StallRpc::MyOrders => self.ask_own_orders(id),
            StallRpc::Dismiss => self.dismiss_merchant(id),
            StallRpc::Box => self.ask_box(id),
            StallRpc::TakeFromBox {
                npc,
                place,
                item,
                amount,
                is_marketplace,
            } => self.take_from_box(
                id,
                TakeRequest {
                    npc: npc.as_ref(),
                    place,
                    item,
                    amount,
                    is_marketplace,
                },
            ),
        }
    }

    /// A stall request of the player `id` between ticks, as if its client sent it. Test support only (a
    /// player without a connection): production takes requests from the UDP session.
    #[doc(hidden)]
    pub fn stall_rpc(&mut self, id: PlayerId, rpc: StallRpc) {
        self.on_stall_rpc(id, rpc);
    }

    /// The lines of the stall of `owner`; `None` when it has none. The marketplace lists them too.
    pub fn stall_lines(&self, owner: PlayerId) -> Option<&[Option<Line>]> {
        self.stalls.open.get(&owner).map(|stall| &stall.lines[..])
    }

    pub(super) fn stall_call(&mut self, player: PlayerId, call: StallCall) {
        self.queue_item_call(player, ItemCall::Stall(Box::new(call)));
    }

    /// Queues a record that may not have been writable.
    pub(super) fn stall_record(&mut self, player: PlayerId, call: Result<StallCall, PlayerError>) {
        match call {
            Ok(call) => self.stall_call(player, call),
            Err(error) => tracing::error!(?player, %error, "stall record not written"),
        }
    }

    fn stall_text(&mut self, id: PlayerId, text: &str) {
        self.service_line(id, text, false);
    }

    /// Why the player `id` may not open a stall where it stands; `None` when it may.
    fn stall_refused(&self, id: PlayerId) -> Option<&'static str> {
        let placed = self.players.get(id)?;
        let player = &placed.player;
        if player.is_dead()
            || player.is_busy()
            || player.activity.mount_item != 0
            || placed.transfer_pending()
            || placed.is_leaving()
            || self.waits_for_market(id)
        {
            return Some("You cannot open a merchant now.");
        }
        // The official body opens no stall in a zone whose `ZF_TradePlayerMercant` is 0.
        let zone = self.session.content.zones.definition(self.def.zone);
        let allows = zone.is_some_and(|zone| zone.trade_player_merchant != 0);
        if !allows {
            return Some("You cannot open a merchant here.");
        }
        // A hidden player is not given away by the refusal.
        let is_close = self.players.iter().any(|(other, near)| {
            other != id
                && near.player.unit.position.distance(player.unit.position) < SPACING_CM
                && !near.player.unit.hidden_from(&player.unit)
        });
        // Client text C11.
        let is_close = is_close || self.merchant_near(player.unit.position, SPACING_CM);
        is_close.then_some("There is a character around, try a different place.")
    }

    /// The figure of orders needs a place as a stall does.
    fn make_orders(&mut self, id: PlayerId, kind: ListingKind, goods: &[PazarSlotInfo]) {
        let asked = match self.stall_refused(id) {
            Some(why) => Err(why),
            None => self.ask_for_orders(id, kind, goods),
        };
        self.told_if_refused(id, asked);
    }

    fn open_stall(&mut self, id: PlayerId, hired: bool, goods: &[PazarSlotInfo]) {
        let opened = self.try_open_stall(id, hired, goods);
        self.told_if_refused(id, opened);
    }

    /// Tells the player `id` why its stall does not open.
    fn told_if_refused(&mut self, id: PlayerId, opened: Result<(), &'static str>) {
        if let Err(why) = opened {
            tracing::debug!(?id, why, "stall not opened");
            self.stall_text(id, why);
            self.stall_call(id, StallCall::OpenFailed);
        }
    }

    fn try_open_stall(
        &mut self,
        id: PlayerId,
        hired: bool,
        goods: &[PazarSlotInfo],
    ) -> Result<(), &'static str> {
        if let Some(why) = self.stall_refused(id) {
            return Err(why);
        }
        if hired {
            return self.ask_for_merchant(id, goods);
        }
        let rules = self.market_rules();
        let items = &self.session.content.items;
        let Some(placed) = self.players.get_mut(id) else {
            return Err("You cannot open a merchant now.");
        };
        let player = &mut placed.player;
        // The price limit is the client's own (C9); a stall its owner stands behind pays no tax.
        let lines =
            lines_of(&player.inventory, items, &rules, goods).map_err(|refusal| refusal.text())?;
        if lines
            .iter()
            .any(|line| player.duration_is_held(line.item.serial))
        {
            return Err(crate::stall::StallRefusal::InUse.text());
        }
        for line in &lines {
            player.inventory.hold_offered(line.at);
        }
        let at = player.unit.position;
        let since = Timestamp::from_second(self.clock.unix_millis() / 1_000).unwrap_or_default();
        // Who opens a stall looks at no other one.
        self.stop_viewing(id);
        self.stop_viewing_merchant(id);
        self.stalls.last = self.stalls.last.saturating_add(1);
        let stall = Stall {
            id: self.stalls.last,
            lines: lines.into_iter().map(Some).collect(),
            at,
            since,
            selling: None,
            waiting: VecDeque::new(),
        };
        tracing::debug!(?id, lines = stall.lines.len(), "stall opened");
        let bag = self
            .players
            .get(id)
            .map(|placed| placed.player.stall_bag(&stall.lines));
        self.stalls.open.insert(id, stall);
        // The order of the official body: the bag without the goods, the state, the preview.
        if let Some(bag) = bag {
            self.stall_record(id, bag);
        }
        self.show_merchant_state(id, MerchantState::MerchantStateSelling);
        self.show_lines(id);
        Ok(())
    }

    /// The state of the player `id` as a merchant changed: it and everybody who sees it hear so. Who comes
    /// later reads it from the player's own records.
    pub(super) fn show_merchant_state(&mut self, id: PlayerId, state: MerchantState) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        placed.player.activity.merchant = state;
        let update = placed.player.merchant_state_update();
        self.queue_tcp(id, TcpMessage::ActorMerchantStateUpdate(update.clone()));
        for viewer in self.observers_of(UnitRef::Player(id)) {
            if viewer != id {
                self.queue_tcp(viewer, TcpMessage::ActorMerchantStateUpdate(update.clone()));
            }
        }
    }

    /// The lines of the stall of `owner` changed: its owner, who looks at it, and who sees it from outside.
    fn show_lines(&mut self, owner: PlayerId) {
        let stall = self.stalls.open.get(&owner);
        let since = stall.map(|stall| stall.since).unwrap_or_default();
        let lines = stall.map_or_else(Vec::new, |stall| stall.lines.clone());
        self.show_sign(owner, since, (!lines.is_empty()).then_some(&lines[..]));
        let goods = match preview(&lines) {
            Ok(goods) => goods,
            Err(error) => {
                tracing::error!(?owner, %error, "stall preview not written");
                return;
            }
        };
        let Some(placed) = self.players.get_mut(owner) else {
            return;
        };
        placed.player.stall_preview.clone_from(&goods);
        let shown = placed.player.stall_shown(&lines);
        if !lines.is_empty() {
            let own = placed.player.stall_own(&lines);
            self.stall_record(owner, own);
            for viewer in self.stalls.viewers(owner) {
                self.stall_record(viewer, shown.clone());
            }
        }
        let cast = |on| {
            StallCall::Preview(
                on,
                ro_protocol::rpcs::modular_player_character_c::MultiCastPazarPreviewParams {
                    new_pazar_preview: Some(goods.clone()),
                },
            )
        };
        self.stall_call(owner, cast(PawnTarget::Own));
        for viewer in self.observers_of(UnitRef::Player(owner)) {
            if viewer != owner {
                self.stall_call(viewer, cast(PawnTarget::Remote(owner)));
            }
        }
    }

    /// `GetPazarPlayerServer`: the player `id` looks at the stall of `pawn`. Nothing is answered where there
    /// is none within reach.
    fn view_stall(&mut self, id: PlayerId, pawn: Option<&ObjectRef>) {
        let owner = pawn.and_then(|pawn| self.player_of_pawn(pawn));
        let Some(owner) = owner.filter(|owner| *owner != id && self.may_view(id, *owner)) else {
            tracing::debug!(?id, "no stall to look at");
            return;
        };
        self.stop_viewing_merchant(id);
        if self.stalls.viewing.get(&id) != Some(&owner) {
            self.stop_viewing(id);
            self.stalls.viewing.insert(id, owner);
            if let Some(viewer) = self.players.get(id) {
                let call = viewer.player.stall_watched(true);
                self.stall_call(owner, call);
            }
        }
        if let (Some(stall), Some(placed)) = (self.stalls.open.get(&owner), self.players.get(owner))
        {
            let call = placed.player.stall_shown(&stall.lines);
            self.stall_record(id, call);
        }
    }

    /// Whether `viewer` can look at the stall of `owner`: it is open, within reach (10 m) and not an enemy's,
    /// as for a trade (`guessed`), and the viewer lives and has no stall of its own.
    fn may_view(&self, viewer: PlayerId, owner: PlayerId) -> bool {
        let (Some(me), Some(them)) = (self.players.get(viewer), self.players.get(owner)) else {
            return false;
        };
        self.stalls.open.contains_key(&owner)
            && !self.stalls.open.contains_key(&viewer)
            && !me.player.is_dead()
            && !me.is_leaving()
            && self.may_trade_together(&me.player, &them.player)
    }

    /// The player `id` no longer looks at a stall; what it wanted to buy there is forgotten.
    pub(super) fn stop_viewing(&mut self, id: PlayerId) {
        let Some(owner) = self.stalls.viewing.remove(&id) else {
            return;
        };
        if let Some(stall) = self.stalls.open.get_mut(&owner) {
            stall.waiting.retain(|wanted| wanted.buyer != id);
        }
        if let Some(viewer) = self.players.get(id) {
            let call = viewer.player.stall_watched(false);
            self.stall_call(owner, call);
        }
    }

    /// `ServerPazarSatinAlNative`: the player `buyer` buys from the stall it looks at, now or after the
    /// sale that is being written.
    fn buy_from_stall(&mut self, buyer: PlayerId, line: i32, count: i32) {
        let wanted = Wanted { buyer, line, count };
        let Some(owner) = self.stalls.viewing.get(&buyer).copied() else {
            self.stall_call(buyer, buy_failed(Code::ItemNotFound));
            return;
        };
        // Prices may only be agreed to by who has seen them (module documentation of `crate::stall`).
        let has_seen = self
            .udp_session(buyer)
            .is_none_or(|session| session.stall_list_seen());
        let Some(stall) = self.stalls.open.get_mut(&owner) else {
            self.stall_call(buyer, buy_failed(Code::ItemNotFound));
            return;
        };
        if !has_seen {
            self.stall_call(buyer, buy_failed(Code::UpdatePazar));
            return;
        }
        if stall.selling.is_none() {
            self.sell(owner, wanted);
            return;
        }
        let waits = stall.waiting.iter().any(|other| other.buyer == buyer);
        if waits || stall.waiting.len() >= WAITING_MAX {
            self.stall_call(buyer, buy_failed(Code::UpdatePazar));
        } else {
            stall.waiting.push_back(wanted);
        }
    }

    /// Starts the sale `wanted` of the stall of `owner`, where none is being written.
    fn sell(&mut self, owner: PlayerId, wanted: Wanted) {
        if let Err(code) = self.try_sell(owner, wanted) {
            tracing::debug!(?owner, ?wanted, ?code, "stall purchase refused");
            self.stall_call(wanted.buyer, buy_failed(code));
        }
    }

    fn try_sell(&mut self, owner: PlayerId, wanted: Wanted) -> Result<(), Code> {
        let Wanted { buyer, line, count } = wanted;
        let index = usize::try_from(line).map_err(|_| Code::ItemNotFound)?;
        let count = u32::try_from(count).map_err(|_| Code::ItemAmountInsufficient)?;
        let stall = self.stalls.open.get(&owner).ok_or(Code::ItemNotFound)?;
        let stall_id = stall.id;
        let line = stall
            .lines
            .get(index)
            .ok_or(Code::ItemNotFound)?
            .ok_or(Code::ItemAlreadySolid)?;
        if count == 0 || count > line.left {
            return Err(Code::ItemAmountInsufficient);
        }
        // Still within reach; `may_view` is what the view began with.
        if !self.may_view(buyer, owner) {
            return Err(Code::ItemNotFound);
        }
        let (Some(seller), Some(taker)) = (self.players.get(owner), self.players.get(buyer)) else {
            return Err(Code::ItemNotFound);
        };
        let blocked = taker.player.is_busy()
            || taker.transfer_pending()
            || seller.transfer_pending()
            || seller.is_leaving()
            || seller.player.is_dead();
        if blocked {
            return Err(Code::UpdatePazar);
        }
        let held = *seller
            .player
            .inventory
            .get(line.at)
            .filter(|held| held.serial == line.item.serial)
            .ok_or(Code::ItemNotFound)?;
        let def = self.session.content.items.get(held.item);
        let def = def.ok_or(Code::ItemNotFound)?;
        let total = line
            .price
            .checked_mul(i64::from(count))
            .ok_or(Code::InsufficientBalance)?;
        let free = taker
            .player
            .gold
            .0
            .checked_sub(taker.player.inventory.reserve().gold_out)
            .ok_or(Code::InsufficientBalance)?;
        let mut goods = Offer::default();
        goods
            .add_item(line.at, &held, def, count, 0)
            .map_err(|_| Code::UpdatePazar)?;
        let mut gold = Offer::default();
        gold.add_gold(
            u64::try_from(total).map_err(|_| Code::InsufficientBalance)?,
            free,
            self.item_deps.gold_carry_cap.0,
        )
        .map_err(|_| Code::InsufficientBalance)?;
        // The gold is held as an offer's; the goods are already.
        if let Some(placed) = self.players.get_mut(buyer) {
            placed.player.inventory.hold_offered_gold(total);
        }
        let sides = [owner, buyer];
        let offers = [goods, gold];
        if let Err(error) = self.plan_trade(sides, &offers) {
            if let Some(placed) = self.players.get_mut(buyer) {
                let nothing = std::iter::empty();
                placed.player.inventory.release_offered(nothing, total);
            }
            if matches!(error, TxnError::NoRoom | TxnError::Overweight) {
                self.stall_text(buyer, "Your inventory has no room for it.");
            }
            return Err(code_of(error));
        }
        if let Some(stall) = self.stalls.open.get_mut(&owner) {
            stall.selling = Some(index);
        }
        let key = self.trades.insert_sale(Trade {
            sides,
            stage: Stage::Open,
            offers,
            confirmed: [true, true],
            unshown: [Unshown::default(), Unshown::default()],
            sale: Some(Sale {
                stall: stall_id,
                line: index,
                count,
            }),
        });
        // Whatever becomes of it is told by `sale_done` or `sale_failed`.
        self.commit_trade(key, false);
        Ok(())
    }

    /// The sale `sale` of `owner` to `buyer` is committed and carried out for both who are still here.
    pub(super) fn sale_done(&mut self, [owner, buyer]: [PlayerId; 2], sale: Sale) {
        let Some(stall) = self
            .stalls
            .open
            .get_mut(&owner)
            .filter(|stall| stall.id == sale.stall)
        else {
            // Closed meanwhile: the rest of the stack is free.
            return;
        };
        stall.selling = None;
        let sold = stall.lines.get(sale.line).copied().flatten();
        if let Some(line) = sold {
            let left = line.left.saturating_sub(sale.count);
            // What the bag holds now is the truth.
            let held = self.players.get_mut(owner).and_then(|placed| {
                let inventory = &mut placed.player.inventory;
                let held = *inventory.get(line.at)?;
                let stays = left > 0 && held.serial == line.item.serial && held.amount >= left;
                stays.then(|| {
                    inventory.hold_offered(line.at);
                    held
                })
            });
            if let Some(slot) = stall.lines.get_mut(sale.line) {
                *slot = held.map(|item| Line { item, left, ..line });
            }
            if let Some(taker) = self.players.get(buyer) {
                let call = taker.player.stall_taken(&line, sale.count);
                self.stall_record(owner, call);
            }
        }
        let is_empty = self
            .stalls
            .open
            .get(&owner)
            .is_some_and(|stall| stall.lines.iter().all(Option::is_none));
        if is_empty {
            self.close_stall(owner, "sold out");
        } else {
            self.show_lines(owner);
            self.next_sale(owner);
        }
    }

    /// The sale `sale` came to nothing: no side changed, and neither holds anything for it any more.
    pub(super) fn sale_failed(&mut self, [owner, buyer]: [PlayerId; 2], sale: Sale) {
        self.stall_call(buyer, buy_failed(Code::UpdatePazar));
        let Some(stall) = self
            .stalls
            .open
            .get_mut(&owner)
            .filter(|stall| stall.id == sale.stall)
        else {
            return;
        };
        stall.selling = None;
        let line = stall.lines.get(sale.line).copied().flatten();
        if let (Some(line), Some(placed)) = (line, self.players.get_mut(owner)) {
            placed.player.inventory.hold_offered(line.at);
        }
        self.next_sale(owner);
    }

    /// The next buyer that waits, until one's sale is being written.
    fn next_sale(&mut self, owner: PlayerId) {
        while let Some(stall) = self.stalls.open.get_mut(&owner) {
            if stall.selling.is_some() {
                return;
            }
            let Some(wanted) = stall.waiting.pop_front() else {
                return;
            };
            self.sell(owner, wanted);
        }
    }

    /// The stall of `owner` ends, in the order of the official server body: who looks at it, the goods, the
    /// owner's window, its bag. A sale that is being written goes on and ends by itself.
    fn close_stall(&mut self, owner: PlayerId, why: &'static str) {
        let Some(stall) = self.stalls.open.remove(&owner) else {
            return;
        };
        tracing::debug!(?owner, why, "stall closed");
        for wanted in &stall.waiting {
            self.stall_call(wanted.buyer, buy_failed(Code::ItemNotFound));
        }
        for viewer in self.stalls.viewers(owner) {
            self.stalls.viewing.remove(&viewer);
            self.stall_call(viewer, StallCall::ViewEnded);
        }
        if let Some(placed) = self.players.get_mut(owner) {
            let free = stall
                .lines
                .iter()
                .enumerate()
                // The slot of a sale that is being written is the Exchange's.
                .filter(|(index, _)| stall.selling != Some(*index))
                .filter_map(|(_, line)| line.map(|line| line.at));
            placed.player.inventory.release_offered(free, 0);
        }
        self.stall_call(owner, StallCall::Ended);
        if let Some(placed) = self.players.get(owner) {
            let bag = placed.player.stall_bag(&[]);
            self.stall_record(owner, bag);
        }
        self.show_merchant_state(owner, MerchantState::MerchantStateNone);
        self.show_lines(owner);
    }

    /// Apply phase, once at the end of the tick: stalls whose owner died, was moved, leaves or changes the
    /// zone end, and so do the views of who died or walked away.
    pub(super) fn stall_pass(&mut self) {
        if self.stalls.open.is_empty() {
            return;
        }
        let ended: Vec<PlayerId> = self
            .stalls
            .open
            .iter()
            .filter(|(owner, stall)| {
                self.players.get(**owner).is_none_or(|placed| {
                    placed.player.is_dead()
                        || self.forbids(**owner, Forbidden::Merchant)
                        || placed.is_leaving()
                        || placed.transfer_pending()
                        || placed.player.unit.position.distance(stall.at) > STEP_CM
                })
            })
            .map(|(owner, _)| *owner)
            .collect();
        for owner in ended {
            self.close_stall(owner, "its owner went away");
        }
        let gone: Vec<PlayerId> = self
            .stalls
            .viewing
            .iter()
            .filter(|(viewer, owner)| !self.may_view(**viewer, **owner))
            .map(|(viewer, _)| *viewer)
            .collect();
        for viewer in gone {
            self.stop_viewing(viewer);
            self.stall_call(viewer, StallCall::ViewEnded);
        }
    }

    /// Apply phase: `player` leaves the instance.
    pub(super) fn stall_left(&mut self, player: PlayerId) {
        self.stop_viewing(player);
        self.close_stall(player, "its owner left");
    }
}
