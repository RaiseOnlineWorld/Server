//! The open window: item and gold offers and the confirmations (`docs/phase-4/re-player-trade.md`). What
//! the windows are told of a change is [`super::unshown`]'s.

use ro_protocol::enums::ETradeType;

use super::{Stage, TradeEnd, Unshown};
use crate::instance::Instance;
use crate::item::{Container, SlotRef};
use crate::moderation::punishment::Forbidden;
use crate::trade::offer::OfferRefusal;
use crate::trade::wire::{SIDE_OWN, SIDE_PARTNER, SIDE_REFUSED, TradeCall};
use crate::unit::PlayerId;

/// The inventory slot of a wire index; `None` outside the inventory.
fn inventory_slot(index: i32) -> Option<SlotRef> {
    SlotRef::new(Container::Inventory, u16::try_from(index).ok()?)
}

impl Instance {
    /// The open trade of `id`: its key, the side of `id` and of the partner. `None` while no window is open.
    fn open_trade(&self, id: PlayerId) -> Option<(u64, usize, usize)> {
        let key = self.trades.key_of(id)?;
        let trade = self.trades.open.get(&key)?;
        if !matches!(trade.stage, Stage::Open) {
            return None;
        }
        let (own, other) = trade.side_of(id)?;
        Some((key, own, other))
    }

    /// `ServerTradeItem(slot, Count)` (`ServerTradeItem_Impl` `0x1457B9E70`).
    pub(super) fn trade_item(&mut self, id: PlayerId, slot: i32, count: i32) {
        if inventory_slot(slot).is_none() {
            self.record_slot_outside(id, "trade offer names a slot outside the inventory");
        }
        let refused = self.try_trade_item(id, slot, count);
        match refused {
            Ok(()) | Err(OfferRefusal::Full) => {}
            Err(refusal) => {
                tracing::debug!(?id, ?refusal, "trade item offer refused");
                self.trade_call(id, TradeCall::ItemRefused);
            }
        }
    }

    fn try_trade_item(&mut self, id: PlayerId, slot: i32, count: i32) -> Result<(), OfferRefusal> {
        let (key, own, other) = self.open_trade(id).ok_or(OfferRefusal::Pieces)?;
        let at = inventory_slot(slot).ok_or(OfferRefusal::Pieces)?;
        let count = u32::try_from(count).map_err(|_| OfferRefusal::Pieces)?;
        let trade = self.trades.open.get(&key).ok_or(OfferRefusal::Pieces)?;
        if trade.confirmed[own] {
            // The official body refuses an offer after the own confirmation (status OKEY).
            return Err(OfferRefusal::Pieces);
        }
        let partner = trade.player(other);
        let mut offer = trade.offers[own].clone();
        let placed = self.players.get(id).ok_or(OfferRefusal::Pieces)?;
        let player = &placed.player;
        let held = *player.inventory.get(at).ok_or(OfferRefusal::Pieces)?;
        let offered_here = offer.pieces_from(at) > 0;
        // A slot another transaction holds is not offered; one the offer holds already gives more pieces.
        if (player.inventory.is_locked(at) && !offered_here) || player.duration_is_held(held.serial)
        {
            return Err(OfferRefusal::Pieces);
        }
        let def = self
            .session
            .content
            .items
            .get(held.item)
            .ok_or(OfferRefusal::Pieces)?;
        let partner_pieces = self.players.get(partner).map_or(0, |p| {
            p.player
                .inventory
                .iter(Container::Inventory)
                .filter(|(_, item)| item.item == held.item)
                .map(|(_, item)| u64::from(item.amount))
                .sum()
        });
        let index = offer.add_item(at, &held, def, count, partner_pieces)?;
        if let Some(placed) = self.players.get_mut(id) {
            placed.player.inventory.hold_offered(at);
        }
        if let Some(trade) = self.trades.open.get_mut(&key) {
            trade.offers[own] = offer;
        }
        self.offer_changed(key, own, |unshown, is_own| unshown.item(is_own, index, at));
        Ok(())
    }

    /// `ServerTradeGold(newExchangeGold)` (`ServerTradeGold_Impl` `0x1457B9B70`): the amount is added to the
    /// offer.
    pub(super) fn trade_gold(&mut self, id: PlayerId, amount: u64) {
        let added = self.try_trade_gold(id, amount);
        if added.is_err() {
            tracing::debug!(?id, amount, "trade gold offer refused");
            if let Some(placed) = self.players.get(id)
                && let Ok(call) = placed.player.trade_gold(SIDE_REFUSED, 0)
            {
                self.trade_call(id, call);
            }
        }
    }

    fn try_trade_gold(&mut self, id: PlayerId, amount: u64) -> Result<(), OfferRefusal> {
        let (key, own, _) = self.open_trade(id).ok_or(OfferRefusal::Gold)?;
        let cap = self.item_deps.gold_carry_cap.0;
        let trade = self.trades.open.get(&key).ok_or(OfferRefusal::Gold)?;
        if trade.confirmed[own] {
            return Err(OfferRefusal::Gold);
        }
        let mut offer = trade.offers[own].clone();
        let placed = self.players.get(id).ok_or(OfferRefusal::Gold)?;
        let reserve = placed.player.inventory.reserve();
        // What the player carries beside what other exchanges and this offer hold back already.
        let free = placed
            .player
            .gold
            .0
            .checked_sub(reserve.gold_out)
            .and_then(|free| free.checked_add(offer.gold()))
            .ok_or(OfferRefusal::Gold)?;
        let before = offer.gold();
        offer.add_gold(amount, free, cap)?;
        let added = offer.gold().saturating_sub(before);
        if let Some(placed) = self.players.get_mut(id) {
            placed.player.inventory.hold_offered_gold(added);
        }
        if let Some(trade) = self.trades.open.get_mut(&key) {
            trade.offers[own] = offer;
        }
        self.offer_changed(key, own, Unshown::gold);
        Ok(())
    }

    /// The offer of `own` changed: a confirmation given before is taken back and both windows are shown
    /// again; otherwise `change` notes what each window does not show yet (`own` first; [`super::unshown`]).
    fn offer_changed(&mut self, key: u64, own: usize, change: impl Fn(&mut Unshown, bool)) {
        let Some(trade) = self.trades.open.get_mut(&key) else {
            return;
        };
        if std::mem::take(&mut trade.confirmed).contains(&true) {
            trade.unshown = [Unshown::window(), Unshown::window()];
            return;
        }
        change(&mut trade.unshown[own], true);
        change(&mut trade.unshown[own ^ 1], false);
    }

    /// `ServerTradeDecide(TradeType, PlayersCount)`: the player confirms the offers both windows show. It
    /// counts only while its window shows both offers as they are: nothing waits to be told, and the client
    /// has received every trade record sent to it.
    pub(super) fn trade_decide(&mut self, id: PlayerId, kind: ETradeType) {
        let Some((key, own, other)) = self.open_trade(id) else {
            return;
        };
        if kind != ETradeType::Normal {
            return;
        }
        let shows_all = self
            .trades
            .open
            .get(&key)
            .is_some_and(|trade| trade.unshown[own].is_empty());
        if !shows_all || !self.trade_records_seen(id) {
            tracing::debug!(
                ?id,
                "trade confirmation before the window showed the last change: ignored"
            );
            return;
        }
        let Some(trade) = self.trades.open.get(&key) else {
            return;
        };
        if trade.confirmed[own] {
            return;
        }
        let partner = trade.player(other);
        let fits = match (self.players.get(id), self.players.get(partner)) {
            (Some(me), Some(them)) => {
                super::may_trade(me)
                    && super::may_trade(them)
                    && self.may_trade_together(&me.player, &them.player)
            }
            _ => false,
        };
        let is_banned =
            self.is_refused(id, Forbidden::Trade) || self.forbids(partner, Forbidden::Trade);
        if is_banned || !fits {
            self.end_trade(key, TradeEnd::Cancelled);
            return;
        }
        let (both, partner_waits) = match self.trades.open.get_mut(&key) {
            Some(trade) => {
                trade.confirmed[own] = true;
                (trade.confirmed[other], trade.unshown[other].is_window())
            }
            None => return,
        };
        // A window that waits to be shown again tells the confirmation itself.
        for (player, whose, waits) in [
            (id, SIDE_OWN, false),
            (partner, SIDE_PARTNER, partner_waits),
        ] {
            if let Some(placed) = self.players.get(player)
                && !waits
            {
                let call = placed.player.trade_decided(whose);
                self.trade_call(player, call);
            }
        }
        if both {
            self.commit_trade(key, false);
        }
    }

    /// Whether the client of `id` has received every trade record sent to it; a player without a UDP
    /// session has nothing outstanding.
    pub(super) fn trade_records_seen(&self, id: PlayerId) -> bool {
        self.udp_session(id)
            .is_none_or(|session| session.trade_records_seen())
    }
}
