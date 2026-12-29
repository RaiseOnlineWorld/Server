//! The progression requests and records of a player's UDP session (Phase 3 Task 27,
//! [`crate::progression`]): the parameters of the client's point and experience-option RPCs, decoded
//! once here and served by the instance, and the progression RPCs the instance queues in apply
//! ([`ProgressionCall`]), written in the replicate phase once the join is written: on the own pawn,
//! or on another player's pawn channel for a multicast (nothing when the connection holds no channel
//! for it).

use super::{
    ActorKey, ContentObject, Flow, InboundRpc, Outcome, PAWN_CLASS, Received, RpcObject,
    SessionError, Severity, Stage, UdpSession, ViolationKind, ZoneNet, params, pawn, rpc_block,
    social, violation,
};
use crate::progression::{PawnTarget, ProgressionCall, ProgressionRpc, ProgressionRpcName};
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::rep::Rpc;
use ro_protocol::tables::ClassInfo;

/// The parameters of a progression request; every bit must be used (R-PROTO-7). An absent integer
/// parameter is 0 (the engine does not send a zero parameter).
pub(super) fn decode_progression_rpc(
    which: ProgressionRpcName,
    payload: &Bits,
) -> Result<ProgressionRpc, DecodeError> {
    Ok(match which {
        ProgressionRpcName::SetDisableXpGain => ProgressionRpc::SetXpGainDisabled(
            params::<pawn::ServerSetDisableXpGainParams>(payload)?.n_value,
        ),
        ProgressionRpcName::SetDisabledSkillUsage => {
            let p = params::<pawn::ServerSetDisabledSkillUsageParams>(payload)?;
            ProgressionRpc::SetSkillUsageDisabled {
                kind: p
                    .skill_type
                    .unwrap_or(ro_protocol::enums::EDisabledSkillTypes::None),
                disabled: p.b_value,
            }
        }
        ProgressionRpcName::PointChange => ProgressionRpc::SpendStat(
            params::<pawn::PointChangeServerParams>(payload)?
                .type_value
                .unwrap_or(0),
        ),
        ProgressionRpcName::SkillPointChange => ProgressionRpc::SpendSkill(
            params::<pawn::SkillPointChangeServerParams>(payload)?
                .type_value
                .unwrap_or(0),
        ),
        ProgressionRpcName::StatPreset => {
            let p = params::<pawn::AllStatPointPresetParams>(payload)?;
            ProgressionRpc::StatPreset([
                p.by_str.unwrap_or(0),
                p.by_sta.unwrap_or(0),
                p.by_dex.unwrap_or(0),
                p.by_int.unwrap_or(0),
                p.by_cha.unwrap_or(0),
            ])
        }
        ProgressionRpcName::SkillPreset => {
            let p = params::<pawn::AllSkillPointPresetParams>(payload)?;
            ProgressionRpc::SkillPreset([
                p.point_page1.unwrap_or(0),
                p.point_page2.unwrap_or(0),
                p.point_page3.unwrap_or(0),
                p.point_page4.unwrap_or(0),
            ])
        }
        ProgressionRpcName::ResetPoints => {
            let p = params::<social::ServerSocialCommandResetPointsParams>(payload)?;
            ProgressionRpc::ResetPoints {
                stats: p.b_is_stat,
                free: p.b_is_free,
            }
        }
    })
}

impl UdpSession {
    /// A progression call on a sub-object (`Server_SocialCommand_ResetPoints` on the controller's
    /// `SocialSystemComponent`): served once the join is written; malformed parameters are a client
    /// violation (R-PROTO-7).
    pub(super) fn on_progression_sub_call(
        &self,
        which: ProgressionRpcName,
        class: &'static ClassInfo,
        name: &'static str,
        index: u32,
        payload: &Bits,
        received: &mut Received,
    ) {
        let outcome = match decode_progression_rpc(which, payload) {
            Ok(request) if self.stage == Stage::Joined => {
                received.rpcs.push(InboundRpc::Progression(request));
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
                tracing::debug!(rpc = name, %error, "progression call parameters refused");
                received.violations.push(violation(
                    self.character,
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    "progression call parameters",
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

    /// Apply phase (Phase 3 Task 27): queues a progression RPC, written in the next replicate phase.
    /// Before the join is written the pawn has no channel, so the call is dropped: the queue never
    /// grows on a session that does not join.
    pub(crate) fn queue_progression_call(&mut self, call: ProgressionCall) {
        if self.stage != Stage::Joined {
            tracing::debug!(
                character_id = self.character.0,
                rpc = call.name(),
                "progression rpc before the udp join dropped"
            );
            return;
        }
        let is_experience = matches!(call, ProgressionCall::ChangeExp(_));
        self.progression_calls.push(call);
        if is_experience {
            self.note_localized_message();
        }
    }

    /// Writes the queued progression RPCs in order.
    pub(super) fn write_progression_calls(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        let calls = std::mem::take(&mut self.progression_calls);
        for call in calls {
            match call {
                ProgressionCall::UpdateExp(p) => {
                    self.write_progression_on(PawnTarget::Own, &p, zone)
                }
                ProgressionCall::ChangeExp(p) => {
                    self.write_progression_on(PawnTarget::Own, &p, zone)
                }
                ProgressionCall::LevelChange(p) => {
                    self.write_progression_on(PawnTarget::Own, &p, zone)
                }
                ProgressionCall::LevelMultiCast(on) => {
                    self.write_progression_on(on, &pawn::ChangePlayerLvlMultiCastParams {}, zone)
                }
                ProgressionCall::LevelMulticast(on, p) => self.write_progression_on(on, &p, zone),
                ProgressionCall::PointChange(p) => {
                    self.write_progression_on(PawnTarget::Own, &p, zone)
                }
                ProgressionCall::AllPointChange(p) => {
                    self.write_progression_on(PawnTarget::Own, &p, zone)
                }
                ProgressionCall::SkillPointChange(p) => {
                    self.write_progression_on(PawnTarget::Own, &p, zone)
                }
                ProgressionCall::AllSkillPointChange(p) => {
                    self.write_progression_on(PawnTarget::Own, &p, zone)
                }
                ProgressionCall::SkillPresetResult(p) => {
                    self.write_progression_on(PawnTarget::Own, &p, zone)
                }
                ProgressionCall::MyInfo(p) => self.write_progression_on(PawnTarget::Own, &p, zone),
                ProgressionCall::SkillPoints(p) => {
                    self.write_progression_on(PawnTarget::Own, &p, zone)
                }
            }?;
        }
        Ok(())
    }

    /// One RPC on the pawn `on`, reliable as its catalog record says; nothing when the connection
    /// holds no channel for it.
    pub(super) fn write_progression_on<R: Rpc>(
        &mut self,
        on: PawnTarget,
        rpc: &R,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let key = match on {
            PawnTarget::Own => ActorKey::Pawn,
            PawnTarget::Remote(player) => ActorKey::Remote(player),
        };
        let reliable = R::INFO.reliable.unwrap_or(true);
        let wire = self.wire.clone();
        self.write_calls(key, reliable, zone, |ctx, w| {
            rpc_block(&wire, rpc, &ContentObject::Actor, PAWN_CLASS, ctx, w)
        })
    }
}
