//! The player helper's requests and records of a UDP session (Phase 4 Task 33, [`crate::helper`]): the
//! calls on the controller's `CharacterHelperComponent` and `ServerPlayerHelperUpdate` on the
//! controller, decoded once here and served by the instance, and the RPCs it queues in apply
//! ([`HelperCall`]), written in the replicate phase once the join is written.

use super::{
    ContentObject, Flow, HelperCall, InboundRpc, Outcome, Received, RpcObject, SessionError,
    Severity, Stage, UdpSession, ViolationKind, ZoneNet, params, pc, rpc_block, udp, violation,
};
use crate::helper::HelperRpc;
use crate::zone::udp_join::ActorKey;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::rpcs::character_helper_component_c as component;
use ro_protocol::tables::ClassInfo;
use ro_protocol::ue::ObjectRef;

/// The class of the helper's component.
pub(super) const HELPER_CLASS: &ClassInfo = &udp::CHARACTER_HELPER_COMPONENT_C;

/// `ServerPlayerHelperUpdate(itemslot)`; an absent slot is 0 (the engine does not send a zero
/// parameter).
pub(super) fn decode_item(payload: &Bits) -> Result<HelperRpc, DecodeError> {
    let slot = params::<pc::ServerPlayerHelperUpdateParams>(payload)?.itemslot;
    Ok(HelperRpc::UseItem(slot.unwrap_or(0)))
}

/// A call on the component; `None` for one the server does not serve. `TownForce` (K385 section F) is
/// served as the town return.
fn decode_component(name: &str, payload: &Bits) -> Result<Option<HelperRpc>, DecodeError> {
    Ok(Some(match name {
        component::StartHelperServerParams::NAME => {
            HelperRpc::Start(params::<component::StartHelperServerParams>(payload)?.new_is_start)
        }
        component::ServerGetStatusParams::NAME => {
            params::<component::ServerGetStatusParams>(payload)?;
            HelperRpc::Status
        }
        component::TownForceParams::NAME => {
            params::<component::TownForceParams>(payload)?;
            HelperRpc::TownForce
        }
        component::SetParytTargetServerParams::NAME => {
            let target = params::<component::SetParytTargetServerParams>(payload)?.rowtaget;
            HelperRpc::PartyTarget {
                net_guid: target.map_or(0, |object| object.net_guid),
            }
        }
        _ => return Ok(None),
    }))
}

impl UdpSession {
    /// The class of a component the server named to this client: the client then calls it by its
    /// NetGUID instead of its path.
    pub(super) fn known_component(&self, object: &ContentObject) -> Option<&'static ClassInfo> {
        let ContentObject::ClientSubObject(ObjectRef {
            net_guid,
            export: None,
        }) = object
        else {
            return None;
        };
        let actors = self.actors.as_ref()?;
        let is = |held: Option<ro_net_ue::NetGuid>| held.is_some_and(|guid| guid.0 == *net_guid);
        if is(actors.helper) {
            Some(HELPER_CLASS)
        } else if is(actors.social) {
            Some(&udp::SOCIAL_SYSTEM_COMPONENT_C)
        } else {
            None
        }
    }

    /// A call on the controller's `CharacterHelperComponent`: served once the join is written;
    /// malformed parameters are a client violation (R-PROTO-7).
    pub(super) fn on_helper_sub_call(
        &self,
        name: &'static str,
        index: u32,
        payload: &Bits,
        received: &mut Received,
    ) {
        let outcome = match decode_component(name, payload) {
            Ok(Some(request)) if self.stage == Stage::Joined => {
                received.rpcs.push(InboundRpc::Helper(request));
                Outcome::Handled
            }
            Ok(Some(_)) => {
                received.violations.push(violation(
                    self.character,
                    ViolationKind::UnexpectedMessage,
                    Severity::Low,
                    "client call before the join",
                ));
                Outcome::Refused
            }
            Ok(None) => Outcome::NotServed,
            Err(error) => {
                tracing::debug!(rpc = name, %error, "helper call parameters refused");
                received.violations.push(violation(
                    self.character,
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    "helper call parameters",
                ));
                Outcome::Refused
            }
        };
        self.wire.rpc(
            Flow::In,
            HELPER_CLASS.name,
            name,
            Some(index),
            RpcObject::SubObject,
            outcome,
            payload.as_bytes(),
            payload.len(),
        );
    }

    /// Apply phase: queues a helper RPC, written in the next replicate phase; dropped before the join is
    /// written, when there is no channel for it.
    pub(crate) fn queue_helper_call(&mut self, call: HelperCall) {
        if self.stage != Stage::Joined {
            tracing::debug!(
                character_id = self.character.0,
                rpc = call.name(),
                "helper rpc before the udp join dropped"
            );
            return;
        }
        self.helper_calls.push(call);
    }

    /// Writes the queued helper RPCs in order. A status before the client's first call on its component
    /// has no component to go to and is dropped: the client asks for it at its entry.
    pub(super) fn write_helper_calls(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        for call in std::mem::take(&mut self.helper_calls) {
            match call {
                HelperCall::Status(status) => {
                    let Some(helper) = self.actors.as_ref().and_then(|a| a.helper) else {
                        continue;
                    };
                    let target = ContentObject::StablyNamed(helper);
                    let wire = self.wire.clone();
                    self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                        rpc_block(&wire, status.as_ref(), &target, HELPER_CLASS, ctx, w)
                    })?;
                }
                HelperCall::Flag(on, flag) => self.write_progression_on(on, &flag, zone)?,
            }
        }
        Ok(())
    }
}
