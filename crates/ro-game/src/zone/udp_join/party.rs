//! The party calls of a player's UDP session (Phase 5 Task 7, [`crate::party::wire`]): queued in apply,
//! written on the player's PlayerState in the replicate phase.

use super::{
    ActorKey, ContentObject, PS_CLASS, SessionError, Stage, UdpSession, ZoneNet, rpc_block,
};
use crate::party::wire::PartyCall;
use ro_protocol::rep::Rpc;

impl UdpSession {
    /// Apply phase: queues a party call, written in the next replicate phase. Before the join is written
    /// the PlayerState has no channel; the instance waits for it (`instance::party`), so a call then is
    /// dropped.
    pub(crate) fn queue_party_call(&mut self, call: PartyCall) {
        if self.stage == Stage::Joined {
            self.party_calls.push(call);
        }
    }

    /// Writes the queued party calls in order.
    pub(super) fn write_party_calls(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        for call in std::mem::take(&mut self.party_calls) {
            match call {
                PartyCall::Invite(p) => self.write_state_call(&p, zone)?,
                PartyCall::Roster(p) => self.write_state_call(&p, zone)?,
                PartyCall::Insert(p) => self.write_state_call(p.as_ref(), zone)?,
                PartyCall::Remove(p) => self.write_state_call(&p, zone)?,
                PartyCall::Level(p) => self.write_state_call(&p, zone)?,
                PartyCall::DepotAll(p) => self.write_state_call(&p, zone)?,
                PartyCall::Depot(p) => self.write_state_call(&p, zone)?,
                PartyCall::Meter(p) => self.write_state_call(p.as_ref(), zone)?,
            }
        }
        Ok(())
    }

    /// One RPC on the own PlayerState, reliable as its catalog record says.
    pub(super) fn write_state_call<R: Rpc>(
        &mut self,
        rpc: &R,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let reliable = R::INFO.reliable.unwrap_or(true);
        let wire = self.wire.clone();
        self.write_calls(ActorKey::State, reliable, zone, |ctx, w| {
            rpc_block(&wire, rpc, &ContentObject::Actor, PS_CLASS, ctx, w)
        })
    }
}
