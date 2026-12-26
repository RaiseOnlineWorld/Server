//! The NPC shop and the money functions in the instance (plan Phase 3 Task 23): the client's shop
//! requests (apply phase, [`Instance::on_shop_rpc`]) and the charge of a gate's cost
//! ([`Instance::charge_gate`]).
//!
//! Every handler reads the player and the instance view and plans through [`crate::shop`]
//! (read-only, R-ARCH-2); the instance applies what it returns, like the other UDP requests of the
//! inbound seam. A purchase and a sale are Exchanges: locked first, applied after their commit,
//! their economy rows in the same database transaction (D-1, D-8). A pending Exchange makes the
//! player busy ([`crate::player::Player::is_busy`]), so a second request of the same tick is
//! refused before it is planned. A player whose zone transfer is under way is refused by the NPC
//! interaction gate itself ([`crate::npc_interaction::check`]), for every NPC function, so its gold
//! cannot drop between the gate's cost check and the charge at World's answer.

use super::{Instance, InstanceInput};
use crate::effect::Effect;
use crate::item::{ItemTxn, TxnNotice};
use crate::player::money::{self, GoldReason};
use crate::punished_action::PunishedAction;
use crate::shop::buy::buy_request;
use crate::shop::sell::sell_request;
use crate::shop::{ShopRpc, test_shop};
use crate::unit::PlayerId;
use ro_util::Gold;

impl Instance {
    /// Start of the apply phase: the last word of this tick's inputs on the test shop, for the requests of
    /// this tick too.
    pub(super) fn take_test_shop(&mut self) {
        let word = self
            .inputs
            .iter()
            .flatten()
            .rev()
            .find_map(|input| match input {
                InstanceInput::TestShop { is_open } => Some(*is_open),
                _ => None,
            });
        if let Some(is_open) = word {
            self.item_deps.test_shop_open = is_open;
            tracing::info!(is_open, "developer test shop switched");
        }
    }

    /// A shop request of the player `id` between ticks, as if its client sent it. Test support only (a player
    /// without a connection): production takes requests from the UDP session.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn shop_request(&mut self, id: PlayerId, rpc: ShopRpc) {
        self.on_shop_rpc(id, rpc);
    }

    /// Apply phase: one shop request of the player `id` (the inbound seam).
    pub(super) fn on_shop_rpc(&mut self, id: PlayerId, rpc: ShopRpc) {
        // Phase 8 Task 19: a punishment of the NPC sale or purchase (kinds 15 and 16, or 24) stops it before
        // anything is planned; the player reads the client's line of the punishment (no answer of the shop
        // follows, guessed).
        let punished = match &rpc {
            ShopRpc::Buy(_) => Some(PunishedAction::BuyFromNpc),
            ShopRpc::Sell(_) => Some(PunishedAction::SellToNpc),
            ShopRpc::GetFreeShop | ShopRpc::TestShopGive { .. } => None,
        };
        if let Some(action) = punished
            && self.forbids_action(id, action)
        {
            self.tell_punished(id, action);
            return;
        }
        let open = self.item_deps.test_shop_open;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let view = self.view();
        let effects = match &rpc {
            ShopRpc::Buy(params) => buy_request(placed, id, params, &view),
            ShopRpc::Sell(params) => sell_request(placed, id, params, &view),
            ShopRpc::GetFreeShop => test_shop::free_shop(id, open),
            ShopRpc::TestShopGive { item, count } => {
                test_shop::give_request(player, id, *item, *count, open, view.content())
            }
        };
        let gives = matches!(rpc, ShopRpc::TestShopGive { .. })
            && effects
                .iter()
                .any(|effect| matches!(effect, Effect::ItemTxnNoticed { .. }));
        if gives && !self.take_test_shop_give(id) {
            return;
        }
        for effect in effects {
            self.apply_effect(effect);
        }
    }

    /// Whether the valid test-shop give of player `id` may start now (final review B m-6): not
    /// while the player is busy (a pending exchange: one give at a time, as an NPC purchase), nor
    /// within [`test_shop::GIVE_INTERVAL`] of its last give; a give that may start stamps the time.
    /// A refusal answers nothing (no reply of the test shop is known).
    fn take_test_shop_give(&mut self, id: PlayerId) -> bool {
        let now = self.tick_at;
        let Some(placed) = self.players.get_mut(id) else {
            return false;
        };
        let character_id = placed.player.character.0;
        if placed.player.is_busy() {
            tracing::debug!(character_id, "test-shop give while busy: refused");
            return false;
        }
        let recent = placed
            .last_test_shop_give_at
            .is_some_and(|at| now.saturating_duration_since(at) < test_shop::GIVE_INTERVAL);
        if recent {
            tracing::debug!(
                character_id,
                "test-shop give within the interval of the last one: refused"
            );
            return false;
        }
        placed.last_test_shop_give_at = Some(now);
        true
    }

    /// Apply phase: charges `cost` gold of the player `id`'s gate use (K113 Q7 → K129) with a
    /// Consume planned by [`money::lose_gold`]; the client hears `ChangeGoldClinetSend` once it is
    /// carried out, `Client_GateTeleportCostError(cost)` when it is refused. Whether it was paid; a
    /// cost of 0 is paid without a transaction.
    pub(super) fn charge_gate(&mut self, id: PlayerId, cost: Gold) -> bool {
        if cost.0 == 0 {
            return true;
        }
        let notice = TxnNotice::GateCost {
            cost,
            cap: self.item_deps.gold_carry_cap,
        };
        let planned: Result<ItemTxn, _> = match self.players.get(id) {
            Some(placed) => money::lose_gold(
                &placed.player,
                cost,
                GoldReason::GateTeleport,
                self.content(),
                money::POLICY,
            ),
            None => return false,
        };
        match planned {
            Ok(txn) => self.start_noticed_txn(id, txn, notice),
            Err(error) => {
                tracing::debug!(
                    character_id = self.players.get(id).map(|p| p.player.character.0),
                    cost = cost.0,
                    %error,
                    "gate cost refused"
                );
                self.tell_refused(id, &notice);
                false
            }
        }
    }
}
