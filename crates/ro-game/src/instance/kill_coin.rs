//! The Kill Coin of a PvP kill in the world ([`crate::event::kill_coin`], PN 10.0.6): who takes it, and the item
//! transaction of each taker.

use std::sync::Arc;

use ro_content::Nation;
use ro_protocol::enums::{EGiveItemType, EGoldLossType};

use super::Instance;
use crate::combat::validate::distance_m;
use crate::event::kill_coin::KillCoin;
use crate::item::{
    Counterpart, EconomyReason, Exchange, NewItem, Receive, TxnAction, TxnId, TxnLimits, TxnNotice,
    TxnRequest, plan,
};
use crate::loot::gold::PARTY_RANGE_M;
use crate::unit::PlayerId;

/// The economy reason of a coin: the client's own name for a reward of a player kill.
const REASON: EconomyReason = EconomyReason::Reward {
    gain: EGiveItemType::PlayerKillReward,
    gold: EGoldLossType::EventReward,
};

impl Instance {
    /// Apply phase, after a rewarded kill of `victim` by `attacker`: the Kill Coins, when the kill earns them.
    pub(super) fn kill_coin(&mut self, attacker: PlayerId, victim: PlayerId) {
        let Some(coin) = KillCoin::of(&self.session.content.event_settings) else {
            return;
        };
        let (Some(killer), Some(dead)) = (self.players.get(attacker), self.players.get(victim))
        else {
            return;
        };
        let (killer_nation, victim_nation): (Nation, Nation) =
            (killer.player.nation, dead.player.nation);
        let character = killer.player.character;
        let at = dead.player.unit.position;
        let status = self
            .zone
            .as_ref()
            .map_or(&[][..], |zone| zone.event_status.as_slice());
        if !coin.is_earned(
            self.def.zone,
            killer_nation,
            victim_nation,
            status,
            self.tick_at,
        ) {
            return;
        }
        // The party members here, alive and near the victim, as the action points of the kill (`guessed`: PN 10.0.6
        // says only "close to the party members"); the killer takes its coin from wherever it shot.
        let mut takers = self.party_members_here(character);
        takers.retain(|id| {
            *id != attacker
                && self.players.get(*id).is_some_and(|mate| {
                    !mate.player.is_dead()
                        && distance_m(mate.player.unit.position, at) <= PARTY_RANGE_M
                })
        });
        takers.insert(0, attacker);
        for taker in takers {
            self.give_kill_coin(taker, coin);
        }
    }

    /// One taker's coins in an item transaction of their own; a bag without room misses them (`guessed`, as a check
    /// point gift of the mount race).
    fn give_kill_coin(&mut self, id: PlayerId, coin: KillCoin) {
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let character = player.character;
        let Some(def) = content.items.get(coin.item) else {
            tracing::warn!(
                item_id = coin.item.0,
                "the kill coin is no item of the content: nothing given"
            );
            return;
        };
        let request = TxnRequest {
            id: TxnId::DRAFT,
            character,
            action: TxnAction::Exchange(Exchange {
                receive: vec![Receive::New(NewItem::plain(
                    coin.item,
                    coin.pieces,
                    def.item.duration,
                ))],
                give: Vec::new(),
                gold_delta: 0,
                reason: REASON,
                counterpart: Counterpart::None,
            }),
        };
        let limits = TxnLimits::for_player(player, cap);
        let txn = match plan(
            &player.inventory,
            player.gold,
            &content.items,
            &limits,
            request,
        ) {
            Ok(txn) => txn,
            Err(error) => {
                tracing::info!(
                    character_id = character.0,
                    %error,
                    "the kill coin does not fit; nothing given"
                );
                return;
            }
        };
        let is_started = self.start_noticed_txn(id, txn, TxnNotice::Changed);
        tracing::debug!(character_id = character.0, is_started, "kill coin");
    }
}
