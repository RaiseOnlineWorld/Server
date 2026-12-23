//! The upgrade requests and records of a player's UDP session (Phase 4 Task 11b,
//! [`crate::upgrade`]): the parameters of the three requests on the pawn and of the one on the
//! controller's `SocialSystemComponent`, decoded once here and served by the instance, and the records
//! it queues in apply ([`UpgradeCall`]), each reliable as its catalog record says.

use super::{
    Flow, InboundRpc, Outcome, Received, RpcObject, SessionError, Severity, Stage, UdpSession,
    ViolationKind, ZoneNet, params, pawn, social, violation,
};
use crate::upgrade::wire::UpgradeCall;
use crate::upgrade::{UpgradeRpc, UpgradeRpcName};
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::tables::ClassInfo;

/// The parameters of an upgrade request; every bit must be used (R-PROTO-7).
pub(super) fn decode_upgrade_rpc(
    which: UpgradeRpcName,
    payload: &Bits,
) -> Result<UpgradeRpc, DecodeError> {
    Ok(match which {
        UpgradeRpcName::Anvil => {
            UpgradeRpc::Anvil(Box::new(params::<pawn::ServerUprageItemBpParams>(payload)?))
        }
        UpgradeRpcName::Accessory => UpgradeRpc::Accessory(Box::new(params::<
            pawn::ServerJewelryUpgradeRequestParams,
        >(payload)?)),
        UpgradeRpcName::Rewindable => UpgradeRpc::Rewindable(Box::new(params::<
            pawn::ServerRewindableUpgradeRequestParams,
        >(payload)?)),
        UpgradeRpcName::Required => UpgradeRpc::Required(params::<
            social::GetUpgradeRequiredDatasServerParams,
        >(payload)?),
    })
}

impl UdpSession {
    /// An upgrade call on the controller's `SocialSystemComponent`: served once the join is written;
    /// malformed parameters are a client violation (R-PROTO-7).
    pub(super) fn on_upgrade_sub_call(
        &self,
        which: UpgradeRpcName,
        class: &'static ClassInfo,
        name: &'static str,
        index: u32,
        payload: &Bits,
        received: &mut Received,
    ) {
        let outcome = match decode_upgrade_rpc(which, payload) {
            Ok(request) if self.stage == Stage::Joined => {
                received.rpcs.push(InboundRpc::Upgrade(request));
                Outcome::Handled
            }
            Ok(_) => {
                received.violations.push(violation(
                    self.character,
                    ViolationKind::UnexpectedMessage,
                    Severity::Low,
                    "client call before the join",
                ));
                Outcome::Refused
            }
            Err(error) => {
                tracing::debug!(rpc = name, %error, "upgrade call parameters refused");
                received.violations.push(violation(
                    self.character,
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    "upgrade call parameters",
                ));
                Outcome::Refused
            }
        };
        self.wire.rpc(
            Flow::In,
            class.name,
            name,
            Some(index),
            RpcObject::SubObject,
            outcome,
            payload.as_bytes(),
            payload.len(),
        );
    }

    /// Writes one upgrade record: on the own pawn, the anvil's effect also on another player's, the list
    /// of needs on the `SocialSystemComponent`.
    pub(super) fn write_upgrade_call(
        &mut self,
        call: UpgradeCall,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        match call {
            UpgradeCall::Callback(p) => self.write_pawn_call(&p, zone),
            UpgradeCall::AnvilResult(p) => self.write_pawn_call(&p, zone),
            UpgradeCall::AnvilPreview(p) => self.write_pawn_call(&p, zone),
            UpgradeCall::AnvilError(p) => self.write_pawn_call(&p, zone),
            UpgradeCall::AnvilFx(on, p) => self.write_progression_on(on, &p, zone),
            UpgradeCall::AccessoryResult(p) => self.write_pawn_call(&p, zone),
            UpgradeCall::RewindableResult(p) => self.write_pawn_call(&p, zone),
            UpgradeCall::RequiredDatas(p) => self.write_social_call(&p, zone),
        }
    }
}
