//! The calls of a monster's scripted skill on a player's UDP session (Phase 4 Task 38c,
//! [`crate::npc::skill_calls`]): queued in apply, written in the replicate phase on the monster's channel.
//! They are multicasts: a connection that does not hold the channel gets nothing.

use super::{ActorKey, SessionError, Stage, UdpSession, ZoneNet};
use crate::npc::NpcKey;
use crate::npc::replicated::RPC_NET_CACHE_CLASS;
use crate::npc::skill_calls::NpcSkillCall;
use crate::unit::UnitRef;

impl UdpSession {
    /// Apply phase: queues a call; before the join is written there is no channel, so it is dropped.
    pub(crate) fn queue_npc_skill_call(&mut self, call: NpcSkillCall) {
        if self.stage == Stage::Joined {
            self.npc_skill_calls.push(call);
        }
    }

    /// Writes the queued calls in order.
    pub(super) fn write_npc_skill_calls(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        let on = |npc: NpcKey| ActorKey::Dynamic(UnitRef::Npc(npc));
        for call in std::mem::take(&mut self.npc_skill_calls) {
            // A castle gate (CW-DOOR) has no skill: its class owns none of BP_NPC_Base_C's multicasts.
            let npc = match &call {
                NpcSkillCall::Area(npc, _)
                | NpcSkillCall::Montage(npc, _)
                | NpcSkillCall::Throw(npc, _)
                | NpcSkillCall::Emitter(npc, _)
                | NpcSkillCall::Niagara(npc, _) => *npc,
            };
            if zone
                .dynamic
                .get(UnitRef::Npc(npc))
                .is_some_and(|actor| actor.is_placed)
            {
                continue;
            }
            match call {
                NpcSkillCall::Area(npc, p) => {
                    self.write_call_on(on(npc), &p, RPC_NET_CACHE_CLASS, zone)?;
                }
                NpcSkillCall::Montage(npc, p) => {
                    self.write_call_on(on(npc), &p, RPC_NET_CACHE_CLASS, zone)?;
                }
                NpcSkillCall::Throw(npc, p) => {
                    self.write_call_on(on(npc), &p, RPC_NET_CACHE_CLASS, zone)?;
                }
                NpcSkillCall::Emitter(npc, p) => {
                    self.write_call_on(on(npc), &p, RPC_NET_CACHE_CLASS, zone)?;
                }
                NpcSkillCall::Niagara(npc, p) => {
                    self.write_call_on(on(npc), &p, RPC_NET_CACHE_CLASS, zone)?;
                }
            }
        }
        Ok(())
    }
}
