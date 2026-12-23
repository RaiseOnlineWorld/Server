//! The GM records of a player's UDP session (Phase 3 Task 32, [`crate::gm::GmClientCall`]): queued
//! by the instance in its apply phase, written in the replicate phase once the join is written:
//! `SpawnMonsterMessage`, `ClassChangeClinet` and `ChangePlayerClass` on the own pawn,
//! `Client_CommandNpcKill`, `Client_GMForceDamageEvent` and `Client_OutputInventoryDetails` on the
//! controller's `SocialSystemComponent`, each reliable as its catalog record says.

use super::{SessionError, Stage, UdpSession, ZoneNet};
use crate::gm::GmClientCall;

impl UdpSession {
    /// Apply phase: queues a GM record, written in the next replicate phase. Before the join is
    /// written the pawn has no channel, so the record is dropped: the queue never grows on a
    /// session that does not join.
    pub(crate) fn queue_gm_call(&mut self, call: GmClientCall) {
        if self.stage != Stage::Joined {
            tracing::debug!(
                character_id = self.character.0,
                rpc = call.name(),
                "GM record before the udp join dropped"
            );
            return;
        }
        self.gm_calls.push(call);
    }

    /// Writes the queued GM records in order.
    pub(super) fn write_gm_calls(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        let calls = std::mem::take(&mut self.gm_calls);
        for call in calls {
            match call {
                GmClientCall::SpawnMonster(p) => self.write_pawn_call(&p, zone)?,
                GmClientCall::ClassChanged(own, class) => {
                    self.write_pawn_call(&own, zone)?;
                    self.write_pawn_call(&class, zone)?;
                }
                GmClientCall::NpcKilled(p) => self.write_social_call(&p, zone)?,
                GmClientCall::ForceDamage(p) => self.write_social_call(&p, zone)?,
                GmClientCall::InventoryDetails(p) => self.write_social_call(p.as_ref(), zone)?,
            }
        }
        Ok(())
    }
}
