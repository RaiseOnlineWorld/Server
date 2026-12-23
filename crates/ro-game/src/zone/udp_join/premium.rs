//! The premium requests and records of a player's UDP session (Phase 4 Task 14, [`crate::premium`]):
//! the position `Server_SwitchPremiumType` names, decoded once here, and the RPCs the instance queues
//! in apply ([`PremiumCall`]), written in the replicate phase once the join is written:
//! `Client_SwitchPremiumResult` on the controller, `Client_PremiumStateChange` on its
//! `SocialSystemComponent`.

use super::{
    ActorKey, ContentObject, PC_CLASS, SessionError, Stage, UdpSession, ZoneNet, params, pc,
    rpc_block,
};
use crate::premium::PremiumCall;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::rep::Rpc;

/// The list position of a premium switch; an absent one is 0 (the engine does not send a zero
/// parameter).
pub(super) fn decode_switch(payload: &Bits) -> Result<u8, DecodeError> {
    Ok(params::<pc::ServerSwitchPremiumTypeParams>(payload)?
        .premium_index
        .unwrap_or(0))
}

impl UdpSession {
    /// Apply phase: queues a premium RPC, written in the next replicate phase. Before the join is
    /// written the controller has no channel, so the call is dropped: the login record 0x31 carries
    /// the state, and the queue never grows on a session that does not join.
    pub(crate) fn queue_premium_call(&mut self, call: PremiumCall) {
        if self.stage != Stage::Joined {
            tracing::debug!(
                character_id = self.character.0,
                rpc = call.name(),
                "premium rpc before the udp join dropped"
            );
            return;
        }
        self.premium_calls.push(call);
    }

    /// Writes the queued premium RPCs in order.
    pub(super) fn write_premium_calls(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        let calls = std::mem::take(&mut self.premium_calls);
        for call in calls {
            match call {
                PremiumCall::SwitchResult(p) => self.write_controller_call(&p, zone)?,
                PremiumCall::StateChange(p) => self.write_social_call(p.as_ref(), zone)?,
                PremiumCall::ShowAgain => {
                    self.write_controller_call(&pc::ClientUpdatePremiumInfoNoticeParams {}, zone)?;
                }
            }
        }
        Ok(())
    }

    /// One RPC on the own controller, reliable as its catalog record says.
    pub(super) fn write_controller_call<R: Rpc>(
        &mut self,
        rpc: &R,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let reliable = R::INFO.reliable.unwrap_or(true);
        let wire = self.wire.clone();
        self.write_calls(ActorKey::Controller, reliable, zone, |ctx, w| {
            rpc_block(&wire, rpc, &ContentObject::Actor, PC_CLASS, ctx, w)
        })
    }
}
