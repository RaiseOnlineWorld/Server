//! The apply arms of one family of effects (P9-513: split from `tick/apply.rs`): item transactions, trades, loot boxes and the drop limits.

use super::*;

impl Instance {
    /// Applies an effect of this family: item transactions, trades, loot boxes and the drop limits.
    pub(super) fn apply_items(&mut self, effect: Effect) {
        match effect {
            Effect::ItemTxn { player, txn } => self.start_item_txn(player, txn),
            Effect::WearItems { player, txn } => self.wear_items(player, &txn),
            Effect::RepairWorn { player, percent } => self.repair_worn_items(player, percent),
            Effect::ItemTxnNoticed {
                player,
                txn,
                notice,
            } => {
                self.start_noticed_txn(player, txn, notice);
            }
            Effect::SendItemRpc { player, call } => self.queue_item_call(player, call),
            Effect::CastItemMagic { caster, magic, at } => self.queue_item_cast(caster, magic, at),
            Effect::BagUse { player, at, item } => self.bag_use(player, at, item),
            Effect::ItemTxnDone {
                character,
                txn,
                result,
            } => {
                // Phase 4 Task 28: a web shop purchase that waited for it is answered after the settle.
                let purchase = self.take_shop_purchase(character, txn);
                // K319: so is a claim of a kept item.
                let claim = self.take_recovery_claim(character, txn);
                self.settle_item_txn(character, txn, result);
                if let Some(purchase) = purchase {
                    purchase.answer(result);
                }
                if let Some(claim) = claim {
                    self.answer_recovery_claim(claim, result);
                }
            }
            Effect::InventoryChanged {
                player,
                changes,
                gold,
            } => self.inventory_changed(player, &changes, gold),
            Effect::ItemTxnRefused {
                player,
                txn,
                failure,
            } => {
                if let Some(placed) = self.players.get(player) {
                    tracing::debug!(
                        character_id = placed.player.character.0,
                        txn = txn.0,
                        %failure,
                        "item transaction refused; nothing changed"
                    );
                }
            }
            Effect::LootBoxExpired { id } => self.expire_loot_box(id),
            Effect::EndTrade { trade } => self.end_trade(trade, trade::TradeEnd::Cancelled),
            Effect::TradeDone { trade, result } => self.settle_trade(trade, result),
            Effect::DropLimitCounts { item, counts, own } => {
                self.drop_limit_counts(item, counts, own);
            }
            other => tracing::error!(effect = ?other, "items effect without an apply arm"),
        }
    }
}
