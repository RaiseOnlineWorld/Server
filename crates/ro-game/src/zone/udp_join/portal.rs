//! A portal gate's `SpawnInit` on a player's UDP session (BATCH21-L, RE c3ed68fb5): the gate's FX components are hidden
//! in its class default object and come up only through this reliable multicast of `BP_PortalGate_C` (`SpawnInit` →
//! `PortalActive`), so a gate opened without it stands dark. It carries no parameter. The server writes it on the
//! gate's channel right after the open, and again when the gate comes back (queued in apply, written in the replicate
//! phase): our gate keeps its actor through its death, where the official spawner spawns a new one (guessed,
//! `docs/phase-11/guessed-values-b21l.md`). A connection that does not hold the channel gets nothing.

use ro_protocol::rpcs::bp_portal_gate_c::SpawnInitParams;

use super::{ActorKey, SessionError, Stage, UdpSession, ZoneNet};
use crate::npc::NpcKey;
use crate::npc::replicated::PORTAL_GATE_OWN_RPC_CLASS;
use crate::unit::UnitRef;

impl UdpSession {
    /// Apply phase: queues the `SpawnInit` of the gate `npc` (it came back); before the join is written there is no
    /// channel, so it is dropped.
    pub(crate) fn queue_portal_spawn_init(&mut self, npc: NpcKey) {
        if self.stage == Stage::Joined {
            self.portal_spawn_inits.push(npc);
        }
    }

    /// Writes the queued `SpawnInit` calls in order.
    pub(super) fn write_portal_spawn_inits(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        for npc in std::mem::take(&mut self.portal_spawn_inits) {
            self.write_portal_spawn_init(UnitRef::Npc(npc), zone)?;
        }
        Ok(())
    }

    /// Writes `SpawnInit` on the channel of `unit` when it is a portal gate; nothing for any other actor, or without
    /// the channel.
    pub(super) fn write_portal_spawn_init(
        &mut self,
        unit: UnitRef,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        if !zone
            .dynamic
            .get(unit)
            .is_some_and(crate::zone::dynamic_actors::DynamicActor::is_portal_gate)
        {
            return Ok(());
        }
        self.write_call_on(
            ActorKey::Dynamic(unit),
            &SpawnInitParams {},
            PORTAL_GATE_OWN_RPC_CLASS,
            zone,
        )
    }
}
