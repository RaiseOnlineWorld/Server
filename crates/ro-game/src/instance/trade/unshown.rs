//! What the window of a side does not show yet (Phase 4 Task 20, C-1).
//!
//! An offer changes in memory at once; the windows hear of it at the end of the apply phase
//! ([`Instance::show_trades`]): one record per changed offer slot (the owner: per inventory slot it offered
//! from) and one of the gold, with the values as they are then. The next ones wait until the client has
//! received every trade record before them, so however fast a partner changes its offer, one round of
//! records is all that a slow client's reliable buffer holds.
//!
//! A side confirms only while nothing is unshown to it (`trade_decide`), so it confirms what it sees.

use std::collections::BTreeSet;

use super::Stage;
use crate::instance::Instance;
use crate::item::SlotRef;
use crate::trade::wire::{SIDE_OWN, SIDE_PARTNER, TradeCall};
use crate::unit::PlayerId;

/// The changes of both offers that one side's window does not show yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::instance) struct Unshown {
    /// The window opens, or opens again: it shows every offer and every confirmation anew.
    window: bool,
    /// The own offer slots, by index, and the inventory slot whose pieces went there.
    own_items: BTreeSet<(usize, SlotRef)>,
    /// The partner's offer slots, by index.
    partner_items: BTreeSet<usize>,
    own_gold: bool,
    partner_gold: bool,
}

impl Unshown {
    /// Nothing is shown yet: the whole window.
    pub(super) fn window() -> Self {
        Self {
            window: true,
            ..Self::default()
        }
    }

    /// Whether the window shows both offers as they are.
    pub(super) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the whole window waits to be shown.
    pub(super) fn is_window(&self) -> bool {
        self.window
    }

    /// The offer slot `index` got pieces from `from`; `own`: of this window's side.
    pub(super) fn item(&mut self, own: bool, index: usize, from: SlotRef) {
        if own {
            self.own_items.insert((index, from));
        } else {
            self.partner_items.insert(index);
        }
    }

    /// The gold of the own or the partner's offer changed.
    pub(super) fn gold(&mut self, own: bool) {
        if own {
            self.own_gold = true;
        } else {
            self.partner_gold = true;
        }
    }
}

impl Instance {
    /// The end of the apply phase: every open window whose client has received what it was told before is
    /// told what changed since (module documentation).
    pub(in crate::instance) fn show_trades(&mut self) {
        let due: Vec<(u64, usize, PlayerId)> = self
            .trades
            .open
            .iter()
            .filter(|(_, trade)| matches!(trade.stage, Stage::Open))
            .flat_map(|(key, trade)| {
                [0, 1]
                    .into_iter()
                    .filter(|side| !trade.unshown[*side].is_empty())
                    .map(|side| (*key, side, trade.player(side)))
            })
            .collect();
        for (key, side, viewer) in due {
            if self.trade_records_seen(viewer) {
                for call in self.take_unshown(key, side) {
                    self.trade_call(viewer, call);
                }
            }
        }
    }

    /// The records of what the window of `side` does not show; from now on it does.
    fn take_unshown(&mut self, key: u64, side: usize) -> Vec<TradeCall> {
        let Some(trade) = self.trades.open.get_mut(&key) else {
            return Vec::new();
        };
        let mut unshown = std::mem::take(&mut trade.unshown[side]);
        let Some(trade) = self.trades.open.get(&key) else {
            return Vec::new();
        };
        let (own, theirs) = (&trade.offers[side], &trade.offers[side ^ 1]);
        let (Some(me), Some(partner)) = (
            self.players.get(trade.player(side)),
            self.players.get(trade.player(side ^ 1)),
        ) else {
            return Vec::new();
        };
        let me = &me.player;
        let mut calls = Vec::new();
        if unshown.window {
            // `ExchangeAgreeTradeClinetSend` empties both grids and unchecks both buttons.
            calls.extend(
                self.pawn_of(trade.player(side ^ 1))
                    .and_then(|pawn| me.trade_opened(&partner.player, pawn, trade.kind).ok()),
            );
            for (index, slot) in own.slots().iter().enumerate() {
                for (from, _) in &slot.sources {
                    unshown.item(true, index, *from);
                }
            }
            unshown.partner_items.extend(0..theirs.slots().len());
            unshown.own_gold = own.gold() > 0;
            unshown.partner_gold = theirs.gold() > 0;
        }
        for (index, from) in unshown.own_items {
            calls.extend(me.trade_own_item(from, own, index).ok().flatten());
        }
        for index in unshown.partner_items {
            calls.extend(me.trade_partner_item(theirs, index).ok().flatten());
        }
        for (changed, whose, offer) in [
            (unshown.own_gold, SIDE_OWN, own),
            (unshown.partner_gold, SIDE_PARTNER, theirs),
        ] {
            if changed {
                calls.extend(me.trade_gold(whose, offer.gold()).ok());
            }
        }
        if unshown.window {
            for (confirmed, own) in [
                (trade.confirmed[side], true),
                (trade.confirmed[side ^ 1], false),
            ] {
                if confirmed {
                    calls.push(me.trade_confirmed(own, trade.kind));
                }
            }
        }
        calls
    }
}
