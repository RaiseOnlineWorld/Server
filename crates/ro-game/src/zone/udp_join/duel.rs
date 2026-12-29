//! The duel requests and records of a player's UDP session (Phase 7 Task 19, [`crate::duel`]): the
//! parameters of the controller's duel RPCs, decoded once here and served by the instance, and the records
//! it queues ([`DuelCall`]): on the controller, the end on the winner's pawn channel (a connection that
//! holds none hears nothing, as of any multicast).

use super::{ActorKey, PAWN_CLASS, SessionError, UdpSession, ZoneNet, params, pc};
use crate::duel::DuelRpc;
use crate::duel::wire::DuelCall;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;

/// The duel request of the controller RPC `name`; `Ok(None)` for another RPC. An absent number is 0 (the
/// engine does not send a zero).
pub(super) fn decode_duel_rpc(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<DuelRpc>, DecodeError> {
    if class != pc::ServerCommandModeIsAgreeParams::CLASS {
        return Ok(None);
    }
    Ok(Some(match name {
        pc::ServerCommandModeIsAgreeParams::NAME => DuelRpc::Ask {
            target: params::<pc::ServerCommandModeIsAgreeParams>(payload)?.target_player,
        },
        pc::ServerCommandModeAcceptParams::NAME => DuelRpc::Accept {
            asker: params::<pc::ServerCommandModeAcceptParams>(payload)?.target_player,
        },
        pc::ServerCommandModePvpTradeOkeyParams::NAME => {
            let p = params::<pc::ServerCommandModePvpTradeOkeyParams>(payload)?;
            DuelRpc::Stake {
                slot: p.slot.unwrap_or(0),
                gold: p.trade_gold.unwrap_or(0),
            }
        }
        pc::ServerCommandModePvpTradeReadyParams::NAME => {
            params::<pc::ServerCommandModePvpTradeReadyParams>(payload)?;
            DuelRpc::Ready
        }
        pc::ServerCommandModeCancelParams::NAME => {
            params::<pc::ServerCommandModeCancelParams>(payload)?;
            DuelRpc::Cancel
        }
        _ => return Ok(None),
    }))
}

impl UdpSession {
    /// Writes one duel record.
    pub(super) fn write_duel_call(
        &mut self,
        call: DuelCall,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        match call {
            DuelCall::Asked(p) => self.write_controller_call(&p, zone),
            DuelCall::Window(p) => self.write_controller_call(&p, zone),
            DuelCall::State(p) => self.write_controller_call(&p, zone),
            DuelCall::PartnerStake(p) => self.write_controller_call(&p, zone),
            DuelCall::WindowClosed => {
                self.write_controller_call(&pc::ClinetCommandModeCancelParams {}, zone)
            }
            DuelCall::Started(p) => self.write_controller_call(&p, zone),
            DuelCall::Stopped => self.write_controller_call(&pc::ClinetCommandStopParams {}, zone),
            DuelCall::Refused(p) => self.write_controller_call(&p, zone),
            DuelCall::Result(on, p) => {
                let key = on.map_or(ActorKey::Pawn, ActorKey::Remote);
                self.write_call_on(key, &p, PAWN_CLASS, zone)
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use crate::zone::udp_join::ClientRefs;
    use ro_bitstream::BitWriter;
    use ro_protocol::rep::Rpc;
    use ro_protocol::ue::ObjectRef;

    fn bits(rpc: &impl Rpc) -> Bits {
        let mut w = BitWriter::new();
        rpc.write_params(&mut w, &mut ClientRefs).unwrap();
        Bits::from_writer(w)
    }

    fn decoded(name: &str, payload: &Bits) -> Option<DuelRpc> {
        decode_duel_rpc(pc::ServerCommandModeIsAgreeParams::CLASS, name, payload).unwrap()
    }

    /// Each duel RPC of the controller becomes its request: `ServerCommandModeIsAgree` is the question and
    /// `ServerCommandModeAccept` the answer, as the client's menu and dialog send them; another class or
    /// RPC is none, a payload longer than its parameters is refused.
    #[test]
    fn the_controller_duel_rpcs_become_requests() {
        let ask = pc::ServerCommandModeIsAgreeParams {
            target_player: Some(ObjectRef::new(41)),
        };
        assert_eq!(
            decoded(pc::ServerCommandModeIsAgreeParams::NAME, &bits(&ask)),
            Some(DuelRpc::Ask {
                target: Some(ObjectRef::new(41))
            })
        );
        let accept = pc::ServerCommandModeAcceptParams {
            target_player: Some(ObjectRef::new(42)),
        };
        assert_eq!(
            decoded(pc::ServerCommandModeAcceptParams::NAME, &bits(&accept)),
            Some(DuelRpc::Accept {
                asker: Some(ObjectRef::new(42))
            })
        );
        let stake = pc::ServerCommandModePvpTradeOkeyParams {
            slot: Some(-1),
            trade_gold: None,
        };
        assert_eq!(
            decoded(pc::ServerCommandModePvpTradeOkeyParams::NAME, &bits(&stake)),
            Some(DuelRpc::Stake { slot: -1, gold: 0 })
        );
        let none = Bits::from_writer(BitWriter::new());
        assert_eq!(
            decoded(pc::ServerCommandModePvpTradeReadyParams::NAME, &none),
            Some(DuelRpc::Ready)
        );
        assert_eq!(
            decoded(pc::ServerCommandModeCancelParams::NAME, &none),
            Some(DuelRpc::Cancel)
        );
        assert_eq!(decoded("ServerVerifyViewTarget", &none), None);
        assert_eq!(
            decode_duel_rpc("NPC_C", pc::ServerCommandModeCancelParams::NAME, &none).unwrap(),
            None
        );
        assert!(
            decode_duel_rpc(
                pc::ServerCommandModeCancelParams::CLASS,
                pc::ServerCommandModeCancelParams::NAME,
                &bits(&ask)
            )
            .is_err()
        );
    }
}
