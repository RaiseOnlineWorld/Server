//! Stalls in the simulation (Phase 6 Task 16a): the requests of their owners and buyers. A sale is a trade
//! job, which the stub writes and checks like every other trade (`trade.rs`).

use ro_game::stall::StallRpc;

use super::*;

impl AntiDupeSim {
    /// The stall request `rpc` of `who` (its client's RPC, served by the instance's inbound seam).
    pub fn stall(&mut self, who: usize, rpc: StallRpc) {
        if let Some((channel, player)) = self.placed(who) {
            self.channels[channel].instance.stall_rpc(player, rpc);
        }
        // A sale that started is queued: the stub takes it before the ledger is checked.
        self.take_jobs();
        self.check();
    }

    /// The pawn of `who`, as a client names it.
    pub fn pawn(&self, who: usize) -> Option<ObjectRef> {
        let (channel, player) = self.placed(who)?;
        self.channels[channel].instance.pawn_ref(player)
    }

    /// The pieces for sale in the stall of `who`, by line.
    pub fn for_sale(&self, who: usize) -> Option<Vec<u32>> {
        let (channel, player) = self.placed(who)?;
        let lines = self.channels[channel].instance.stall_lines(player)?;
        Some(lines.iter().map(|l| l.map_or(0, |l| l.left)).collect())
    }
}

impl Channel {
    /// Every line of a stall lies in its owner's bag with at least its pieces, and its slot is held: by the
    /// stall, or by the sale that is being written.
    pub(super) fn check_stalls(&self) {
        for (id, placed) in self.instance.players() {
            let Some(lines) = self.instance.stall_lines(id) else {
                continue;
            };
            for line in lines.iter().flatten() {
                let held = placed.player.inventory.get(line.at);
                assert!(
                    held.is_some_and(|h| h.serial == line.item.serial && h.amount >= line.left),
                    "a stall sells {line:?} and the bag holds {held:?}"
                );
                assert!(
                    placed.player.inventory.is_locked(line.at),
                    "the goods of {line:?} are free"
                );
            }
        }
    }
}
