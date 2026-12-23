//! The appearance requests and mirrors of a player's UDP session (Phase 4 Task 31,
//! [`crate::appearance`]): the parameters of the five pawn requests, decoded once here and served by
//! the instance, and the mirrors it queues on the own or an observed pawn, each unreliable as its
//! catalog record says.

use super::{SessionError, UdpSession, ZoneNet, params, pawn};
use crate::appearance::{AppearanceCall, AppearanceRpc, Mirror};
use ro_net_ue::Bits;
use ro_protocol::DecodeError;

/// The appearance request of the pawn RPC `class.name`; `Ok(None)` for another RPC.
///
/// # Errors
/// [`DecodeError`] for parameters that do not read.
pub(super) fn decode_appearance_rpc(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<AppearanceRpc>, DecodeError> {
    if class != pawn::ServerHideHelmetParams::CLASS {
        return Ok(None);
    }
    Ok(Some(match name {
        pawn::ServerHideHelmetParams::NAME => AppearanceRpc::Helmet(params(payload)?),
        pawn::HelmetHidingEquipServerParams::NAME => AppearanceRpc::CostumeHelmet(params(payload)?),
        pawn::ServerhideWingParams::NAME => AppearanceRpc::Wings(params(payload)?),
        pawn::ServerHideArmorParams::NAME => AppearanceRpc::Armor(params(payload)?),
        pawn::ChangeCapeSkinBonusTypeParams::NAME => AppearanceRpc::CapeBonus(params(payload)?),
        _ => return Ok(None),
    }))
}

impl UdpSession {
    /// Writes one mirror on its pawn; nothing when the connection holds no channel for it.
    pub(super) fn write_appearance_call(
        &mut self,
        call: AppearanceCall,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        match &call.mirror {
            Mirror::Helmet(p) => self.write_progression_on(call.on, p, zone),
            Mirror::CostumeHelmet(p) => self.write_progression_on(call.on, p, zone),
            Mirror::Wings(p) => self.write_progression_on(call.on, p, zone),
            Mirror::Armor(p) => self.write_progression_on(call.on, p, zone),
        }
    }
}
