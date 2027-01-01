//! The marketplace's window ([`crate::stall::marketplace`]): making orders, buying from and giving to those of
//! others, taking the own ones back.
//!
//! **A deal names an order that is published.** What a client sends is compared with what the market shows
//! everybody: whose order it is, its price, what is left. So a line of a hired merchant, which is sold only to
//! who stands before it, cannot be bought by its number from afar.

use ro_db::market::{ListingId, ListingKind};
use ro_protocol::TcpMessage;
use ro_protocol::enums::EAuctionHouseErrorCode as Code;
use ro_protocol::structs::PazarSlotInfo;

use super::super::Instance;
use super::{Asked, NOT_NOW, Paying};
use crate::social::market::{
    Merchant, MerchantKey, MerchantKind, MerchantLine, NewLines, NewOrders,
};
use crate::social::{Asker, MarketCommand, SocialRefusal};
use crate::stall::marketplace::{MarketDeal, own_orders, stack_to_give};
use crate::stall::wire::{StallCall, buy_failed};
use crate::stall::{Line, StallRefusal, orders_of};
use crate::unit::PlayerId;

impl Instance {
    /// `ServerPazarKurNative` and `ServerBuyPazarKurNative`: the player `id`, whose place was checked, makes
    /// orders of `kind`. Their end comes with the projection or a refusal.
    pub(in crate::instance) fn ask_for_orders(
        &mut self,
        id: PlayerId,
        kind: ListingKind,
        goods: &[PazarSlotInfo],
    ) -> Result<(), &'static str> {
        let placed = self.players.get(id).ok_or(NOT_NOW)?;
        let own = placed.social.market();
        let has_open = |kind| own.orders(kind).next().is_some();
        if has_open(ListingKind::Sale) || has_open(ListingKind::BuyOrder) {
            return Err(SocialRefusal::HasOrders.text());
        }
        let rules = self.market_rules();
        if kind == ListingKind::Sale && placed.player.level < rules.seller_level_min {
            return Err(SocialRefusal::LevelTooLow.text());
        }
        let terms = rules.order_terms(&placed.player.premiums, kind, self.unix_s());
        let seen = placed.social.market_version();
        let lines = match kind {
            ListingKind::Sale => NewLines::Sells(self.goods_of(id, goods)?),
            ListingKind::BuyOrder => {
                let items = &self.session.content.items;
                let orders = orders_of(items, &self.market_rules(), goods);
                NewLines::Buys(orders.map_err(StallRefusal::text)?)
            }
        };
        let new = NewOrders {
            lines,
            spot: self.spot_of(id).ok_or(NOT_NOW)?,
            terms,
        };
        let paying = Paying {
            seen,
            is_paying: false,
        };
        let command = MarketCommand::Offer(Box::new(new));
        if !self.ask(id, command, Asked::Offer(paying)) {
            return Err(SocialRefusal::Busy.text());
        }
        Ok(())
    }

    /// `ServerGetAuctionMyOrders`.
    pub(in crate::instance) fn ask_own_orders(&mut self, id: PlayerId) {
        self.market.desk(id).wants_orders = true;
    }

    /// The player `id` sees its open orders.
    pub(super) fn show_own_orders(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let (player, own) = (&placed.player, placed.social.market());
        let items = &self.session.content.items;
        let call = own_orders(
            player.character,
            &player.name,
            own,
            items,
            player.server_zone,
        );
        self.stall_record(id, call);
    }

    /// `AuctionHouse_Remove_Items` and `AuctionHouse_Remove_BuyPazar_Items`: the player `id` wants its order
    /// `listing` back. The window sends one call per order at once, so they wait for each other.
    pub(in crate::instance) fn take_back(&mut self, id: PlayerId, listing: ListingId) {
        let own = self.players.get(id).map(|placed| placed.social.market());
        let is_own = own
            .and_then(|own| own.listings.get(&listing))
            .is_some_and(|row| !row.in_stall);
        if !is_own {
            // Sold meanwhile, or never there: the window learns what is.
            self.ask_own_orders(id);
            return;
        }
        let desk = self.market.desk(id);
        let is_under_way = matches!(desk.asked, Some(Asked::TakeBack(now)) if now == listing);
        if !is_under_way && !desk.backs.contains(&listing) {
            desk.backs.push_back(listing);
        }
    }

    /// The next order the player `id` wants back, once nothing else of it is under way.
    pub(super) fn next_back(&mut self, id: PlayerId) {
        let Some(desk) = self.market.desks.get_mut(&id) else {
            return;
        };
        if desk.asked.is_some() {
            return;
        }
        let Some(listing) = desk.backs.pop_front() else {
            return;
        };
        let command = MarketCommand::Cancel { listing };
        if !self.ask(id, command, Asked::TakeBack(listing)) {
            // The queue of the market is full: again on the next tick.
            self.market.desk(id).backs.push_front(listing);
        }
    }

    /// `AuctionHouse_Buy_Items` and `AuctionHouse_Give_Items`.
    pub(in crate::instance) fn deal(&mut self, id: PlayerId, deal: MarketDeal) {
        if !self
            .market_rules()
            .trades_here(self.def.zone, self.def.channel)
        {
            self.service_line(id, SocialRefusal::NotInDorion.text(), false);
            self.stall_call(id, buy_failed(Code::UpdatePazar));
            return;
        }
        if let Err(code) = self.try_deal(id, deal) {
            tracing::debug!(?id, ?deal, ?code, "deal in the marketplace refused");
            self.stall_call(id, buy_failed(code));
        }
    }

    fn try_deal(&mut self, id: PlayerId, deal: MarketDeal) -> Result<(), Code> {
        let placed = self.players.get(id).ok_or(Code::UserIncorrect)?;
        let player = &placed.player;
        let is_blocked = player.is_dead()
            || player.is_busy()
            || placed.is_leaving()
            || placed.transfer_pending()
            || self.waits_for_market(id);
        if is_blocked {
            return Err(Code::UpdatePazar);
        }
        if deal.owner == player.character {
            return Err(Code::UserIncorrect);
        }
        let line = self.order_line(&deal)?;
        let count = u32::try_from(deal.count)
            .ok()
            .filter(|count| *count > 0)
            .ok_or(Code::ZeroItems)?;
        if count > line.item.amount {
            return Err(Code::ItemAmountInsufficient);
        }
        // Another price than the player saw is no agreement.
        let price = deal.price.ok_or(Code::ZeroPrice)?;
        if price != line.price {
            return Err(Code::ItemPriceIncorrect);
        }
        let command = if deal.gives {
            let item = stack_to_give(&player.inventory, line.item.item, count)
                .filter(|item| !player.duration_is_held(item.serial))
                .ok_or(Code::ItemAmountInsufficient)?;
            MarketCommand::Fill {
                listing: deal.listing,
                item,
                count,
                unit_price: price,
            }
        } else {
            MarketCommand::Buy {
                listing: deal.listing,
                count,
                unit_price: price,
            }
        };
        let seen = placed.social.market_version();
        let paying = Paying {
            seen,
            is_paying: false,
        };
        let asked = if deal.gives {
            Asked::Fill(paying)
        } else {
            Asked::Deal(paying)
        };
        if !self.ask(id, command, asked) {
            return Err(Code::UpdatePazar);
        }
        Ok(())
    }

    /// The published order `deal` is about.
    fn order_line(&self, deal: &MarketDeal) -> Result<MerchantLine, Code> {
        let key = MerchantKey {
            owner: deal.owner,
            kind: MerchantKind::Orders,
        };
        let feed = self.market.feed.as_ref().ok_or(Code::UpdatePazar)?;
        let all = feed.borrow();
        all.get(&key)
            .filter(|orders| orders.is_buying == deal.gives)
            .and_then(|orders| {
                let mut lines = orders.lines.iter();
                lines.find(|line| line.listing == Some(deal.listing))
            })
            .copied()
            .ok_or(Code::ItemAlreadySolid)
    }

    /// A deal of the player `id` is done. A purchase (`gave` false) is answered as the official server answered
    /// every recorded one (2026-12-10, 2026-12-25: `docs/phase-11/sweep-a-recorded-flows.md`): the gold change
    /// (the payment's), the line, `ClientRefreshAuctionHouse`, and no own orders, as the buyer's orders did not
    /// change. Goods given to a buy order also show the own orders first, as the server half of
    /// `NotifyAuctionHouseUser` does (`guessed`: no such deal was recorded).
    pub(super) fn deal_done(&mut self, id: PlayerId, gave: bool) {
        if gave {
            self.show_own_orders(id);
        }
        if let Some(placed) = self.players.get(id) {
            let line = placed.player.deal_done_line();
            self.queue_tcp(id, TcpMessage::WriteLogFromServer(line));
        }
        self.stall_call(id, StallCall::Refresh);
    }

    /// The buyer `id`'s gold did not cover a purchase in the marketplace: the official line alone.
    pub(super) fn balance_short(&mut self, id: PlayerId) {
        if let Some(placed) = self.players.get(id) {
            let line = placed.player.balance_short_line();
            self.queue_tcp(id, TcpMessage::WriteLogFromServer(line));
        }
    }

    /// The stall the player `id` stands behind has `lines` now; `None`: it is closed. The market lists it.
    pub(in crate::instance) fn show_sign(
        &mut self,
        id: PlayerId,
        since: jiff::Timestamp,
        lines: Option<&[Option<Line>]>,
    ) {
        let (Some(placed), Some(spot)) = (self.players.get(id), self.spot_of(id)) else {
            return;
        };
        let owner = placed.player.character;
        let by = Asker {
            character: owner,
            admission: placed.admission,
        };
        let sign = move |lines: &[Option<Line>]| Merchant {
            key: MerchantKey {
                owner,
                kind: MerchantKind::Attended,
            },
            spot,
            is_buying: false,
            since,
            lines: lines
                .iter()
                .flatten()
                .map(|line| MerchantLine {
                    listing: None,
                    item: crate::item::ItemInstance {
                        amount: line.left,
                        ..line.item
                    },
                    price: line.price,
                })
                .collect(),
        };
        let sign = lines.map(sign).filter(|sign| !sign.lines.is_empty());
        self.market.signs.insert(owner, (by, sign.map(Box::new)));
    }
}
