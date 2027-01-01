//! A purchase at an attended stall: the request, the sale and its end (P9-440: split from `stall.rs`).

use super::*;

impl Instance {
    /// `ServerPazarSatinAlNative`: the player `buyer` buys from the stall it looks at, now or after the
    /// sale that is being written.
    pub(super) fn buy_from_stall(&mut self, buyer: PlayerId, line: i32, count: i32) {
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
    pub(super) fn sell(&mut self, owner: PlayerId, wanted: Wanted) {
        if let Err(code) = self.try_sell(owner, wanted) {
            tracing::debug!(?owner, ?wanted, ?code, "stall purchase refused");
            self.stall_call(wanted.buyer, buy_failed(code));
        }
    }

    pub(super) fn try_sell(&mut self, owner: PlayerId, wanted: Wanted) -> Result<(), Code> {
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
            || seller.player.is_dead()
            // F 18698: a registration that locks the market closes the seller's stall at the tick's end; nothing is
            // sold from it before (review r2-lifecycle-5).
            || (seller.is_registered && seller.is_market_locked);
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
            kind: ETradeType::Normal,
            stage: Stage::Open,
            offers,
            confirmed: [true, true],
            ready: [false, false],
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
    pub(in crate::instance) fn sale_done(&mut self, [owner, buyer]: [PlayerId; 2], sale: Sale) {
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
    pub(in crate::instance) fn sale_failed(&mut self, [owner, buyer]: [PlayerId; 2], sale: Sale) {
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
    pub(super) fn next_sale(&mut self, owner: PlayerId) {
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
}
