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
use ro_protocol::enums::{EAuctionHouseErrorCode as Code, ETradeType, MerchantState};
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

mod sale;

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
            && (self.market_closed_by_event(id) || self.is_refused(id, Forbidden::Merchant))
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
            // The window's NPC and its marketplace flag are not asked (K357 (5), P9-429).
            StallRpc::TakeFromBox {
                place,
                item,
                amount,
                ..
            } => self.take_from_box(
                id,
                TakeRequest {
                    place,
                    item,
                    amount,
                },
            ),
        }
    }

    /// Whether the market is closed to the player `id` because its registration locks it: the official guide of
    /// Inferno Temple (F 18698) closes trade and market from the Join until the move into the room, and opens them
    /// again with Cancel; only an event with `locks_market` does so (K410 (8): Inferno Temple alone). Looking, closing
    /// and taking back stay open, as for a punished player.
    fn market_closed_by_event(&self, id: PlayerId) -> bool {
        let closed = self
            .players
            .get(id)
            .is_some_and(|placed| placed.is_registered && placed.is_market_locked);
        if closed {
            tracing::debug!(
                ?id,
                "market request of a player registered for an event: refused"
            );
        }
        closed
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

    /// The state of the player `id` as a merchant changed. Its pawn's replicated `m_bMerchantState` carries it
    /// to the player and to everybody who sees it, now or later (`player::replicated`); s2c 0x84/0x06 is never
    /// sent (K386: the client reads 0x84 only with `p.SocketReplication` on).
    pub(super) fn show_merchant_state(&mut self, id: PlayerId, state: MerchantState) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        placed.player.activity.merchant = state;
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

    /// Apply phase, once at the end of the tick: stalls whose owner died, was moved, leaves, changes the zone or
    /// registered for an event that locks the market end, and so do the views of who died or walked away.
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
                        // F 18698: the market closes from the Join, a stall opened before it too
                        // (review r2-lifecycle-5).
                        || (placed.is_registered && placed.is_market_locked)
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
