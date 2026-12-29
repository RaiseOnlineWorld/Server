//! The settings requests and records of a player's UDP session (Phase 4 Task 35,
//! [`crate::options`]).

use super::{SessionError, Stage, UdpSession, ZoneNet, params, pawn, pc};
use crate::options::{LookTarget, OptionCall, OptionRpc};
use crate::progression::PawnTarget;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::enums::LocamatifEnum;
use ro_protocol::structs::AutoLootSettings;

/// A settings request; `None` for another RPC. An absent parameter is the zero value (the engine
/// does not send one).
pub(super) fn decode_option_rpc(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<OptionRpc>, DecodeError> {
    Ok(match (class, name) {
        (
            pc::ServerSetAutoLootingOptionsParams::CLASS,
            pc::ServerSetAutoLootingOptionsParams::NAME,
        ) => Some(OptionRpc::AutoLoot(
            params::<pc::ServerSetAutoLootingOptionsParams>(payload)?
                .loot_settings
                .unwrap_or_else(|| AutoLootSettings {
                    item_kind_list: Vec::new(),
                    item_class_list: Vec::new(),
                    is_counteable_loot: false,
                    min_sell_price: 0,
                }),
        )),
        (pawn::ServerChangeLocamatifParams::CLASS, pawn::ServerChangeLocamatifParams::NAME) => {
            Some(OptionRpc::WalkStyle(
                params::<pawn::ServerChangeLocamatifParams>(payload)?
                    .type_value
                    .unwrap_or(LocamatifEnum::BasiniEg),
            ))
        }
        (
            pc::ServerStatusChangePlayerEquipmentEnabledParams::CLASS,
            pc::ServerStatusChangePlayerEquipmentEnabledParams::NAME,
        ) => Some(OptionRpc::ShowEquipmentInfo(
            params::<pc::ServerStatusChangePlayerEquipmentEnabledParams>(payload)?.b_val,
        )),
        (
            pc::ServerGetPlayerEquipmentInformationParams::CLASS,
            pc::ServerGetPlayerEquipmentInformationParams::NAME,
        ) => Some(OptionRpc::LookAt(LookTarget::Pawn(
            params::<pc::ServerGetPlayerEquipmentInformationParams>(payload)?.p_target_player,
        ))),
        (
            pc::ServerGetPlayerEquipmentInformationByNameParams::CLASS,
            pc::ServerGetPlayerEquipmentInformationByNameParams::NAME,
        ) => Some(OptionRpc::LookAt(LookTarget::Name(
            params::<pc::ServerGetPlayerEquipmentInformationByNameParams>(payload)?
                .target_player_name
                .and_then(|name| name.to_text().ok()),
        ))),
        _ => None,
    })
}

impl UdpSession {
    /// Apply phase: queues a settings RPC, written in the next replicate phase. Before the join is
    /// written it has no channel and is dropped: the join itself carries the auto-loot filter.
    pub(crate) fn queue_option_call(&mut self, call: OptionCall) {
        if self.stage == Stage::Joined {
            self.option_calls.push(call);
        }
    }

    /// Writes the queued settings RPCs in order.
    pub(super) fn write_option_calls(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        for call in std::mem::take(&mut self.option_calls) {
            match call {
                OptionCall::AutoLoot(p) => self.write_controller_call(&p, zone)?,
                OptionCall::ExternalBonus(p) => {
                    self.write_progression_on(PawnTarget::Own, p.as_ref(), zone)?;
                }
                OptionCall::WalkStyle(on, p) => self.write_progression_on(on, &p, zone)?,
                OptionCall::ShowEquipmentInfo(p) => self.write_controller_call(&p, zone)?,
                OptionCall::EquipmentInfo(p) => self.write_controller_call(p.as_ref(), zone)?,
                OptionCall::EquipmentInfoRefused(p) => self.write_controller_call(&p, zone)?,
                OptionCall::SystemLine(p) => self.write_social_call(&p, zone)?,
                OptionCall::Forbidden(p) => {
                    self.write_progression_on(PawnTarget::Own, p.as_ref(), zone)?;
                }
                OptionCall::KingTitle(p) => self.write_state_call(&p, zone)?,
            }
        }
        Ok(())
    }
}
