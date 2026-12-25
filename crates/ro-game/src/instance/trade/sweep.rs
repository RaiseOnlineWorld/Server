//! The end of a trade: what the compute phase finds (a question nobody answered, a player who died,
//! walked away, started a stall or a transfer) and what every end tells the two clients.

use std::time::Instant;

use super::{Stage, may_trade, request_timeout};
use crate::effect::Effect;
use crate::instance::Instance;
use crate::moderation::punishment::Forbidden;
use crate::unit::PlayerId;

/// Why a trade ends before its Exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::instance) enum TradeEnd {
    /// A player cancelled, or a check of the trade failed.
    Cancelled,
    /// The player left the instance.
    Left(PlayerId),
    /// The confirmed items do not fit one side.
    NoRoom,
}

impl Instance {
    /// Compute: the trades that end now (module documentation).
    pub(in crate::instance) fn compute_trades(&self, now: Instant, out: &mut Vec<Effect>) {
        for (key, trade) in &self.trades.open {
            let ends = match trade.stage {
                Stage::Committing { .. } => false,
                Stage::Asked(since)
                    if now.saturating_duration_since(since) >= request_timeout() =>
                {
                    true
                }
                Stage::Asked(_) | Stage::Open => {
                    let [a, b] = trade.sides;
                    match (self.players.get(a), self.players.get(b)) {
                        (Some(pa), Some(pb)) => {
                            [a, b].iter().any(|id| self.forbids(*id, Forbidden::Trade))
                                || !may_trade(pa)
                                || !may_trade(pb)
                                || !self.may_trade_together(&pa.player, &pb.player)
                        }
                        _ => true,
                    }
                }
            };
            if ends {
                out.push(Effect::EndTrade { trade: *key });
            }
        }
    }

    /// Ends the trade `key` (apply phase): a question with `ExchangeCancelClinetSend(3)` to both, an open
    /// window with everything given back (`ClinetTradeItemlerVerildi` with `IsBack`). An Exchange that
    /// waits for its commit does not end here.
    pub(in crate::instance) fn end_trade(&mut self, key: u64, why: TradeEnd) {
        if matches!(
            self.trades.open.get(&key).map(|t| &t.stage),
            None | Some(Stage::Committing { .. })
        ) {
            return;
        }
        let Some(trade) = self.trades.remove(key) else {
            return;
        };
        tracing::debug!(trade = key, ?why, "trade ended");
        self.end_removed_trade(&trade, why);
    }

    /// Ends `trade`, already out of the trades (`end_trade`; a retry whose side left). A side that has
    /// another trade by now keeps its flag and its window: only this trade's own holds are released.
    pub(super) fn end_removed_trade(&mut self, trade: &super::Trade, why: TradeEnd) {
        if matches!(trade.stage, Stage::Asked(_)) {
            self.request_ended(trade);
            return;
        }
        if let Some(sale) = trade.sale {
            for (side, player) in trade.sides.into_iter().enumerate() {
                if let Some(placed) = self.players.get_mut(player) {
                    let offer = &trade.offers[side];
                    let slots = offer.sources().map(|(at, _)| at);
                    placed.player.inventory.release_offered(slots, offer.gold());
                }
            }
            self.sale_failed(trade.sides, sale);
            return;
        }
        for (side, player) in trade.sides.into_iter().enumerate() {
            let other_trade = self.trades.key_of(player).is_some();
            let Some(placed) = self.players.get_mut(player) else {
                continue;
            };
            let offer = &trade.offers[side];
            placed
                .player
                .inventory
                .release_offered(offer.sources().map(|(at, _)| at), offer.gold());
            if other_trade {
                continue;
            }
            placed.player.set_trading(false);
            if why == TradeEnd::NoRoom {
                self.trade_text(player, ro_protocol::facts::UDP_TRADE_TEXT_NO_ROOM);
            }
            if let Some(placed) = self.players.get(player)
                && let Ok(call) = placed.player.trade_ended(true)
            {
                self.trade_call(player, call);
            }
        }
    }
}
