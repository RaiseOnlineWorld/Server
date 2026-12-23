//! Chests in the simulation (G-P4-180): one lot that always gives a pack of uses, opened through the loot
//! requests' seam.

use ro_content::{ChestChance, ChestLot};

use super::*;

/// The lot of [`PACK_CHEST`], as the build's rows are: the uses stand in the count, the duration is 1.
pub(super) fn lot() -> ChestLot {
    ChestLot {
        slot_number: 1,
        reward: DropReward::Item(PACK),
        count: Some(CHEST_USES.unsigned_abs()),
        duration: Some(1),
        expiration: None,
        item_flag: ItemFlag::ItemFlagNone,
        nation: Nation::All,
        level_minimum: 0,
        level_maximum: 0,
        chance: Some(ChestChance::BasisPoints(10_000)),
        is_active: true,
    }
}

impl AntiDupeSim {
    /// `Server_ExchangeItemRun` of the chest in `slot` of `who`, sent `times` times in one tick. How many
    /// of them started an Exchange.
    pub fn open_chest(&mut self, who: usize, slot: u16, times: usize) -> usize {
        let Some((channel, player)) = self.placed(who) else {
            return 0;
        };
        let instance = &mut self.channels[channel].instance;
        let pending = |instance: &Instance| {
            instance
                .player(player)
                .map_or(0, |p| p.player.pending_txns().len())
        };
        let before = pending(instance);
        for _ in 0..times {
            let request = LootRpc::OpenChest {
                npc: ObjectRef::new(0),
                item: PACK_CHEST.0,
                slot: u8::try_from(slot).unwrap(),
            };
            instance.loot_request(player, request);
        }
        let started = pending(instance) - before;
        self.settle_requests();
        started
    }
}
