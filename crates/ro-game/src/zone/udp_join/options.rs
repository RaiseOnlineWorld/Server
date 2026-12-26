//! The settings requests and records of a player's UDP session (Phase 4 Task 35,
//! [`crate::options`]), and the requests no shipped client sends.

use super::{SessionError, Stage, UdpSession, ZoneNet, params, pawn, pc};
use crate::options::{OptionCall, OptionRpc};
use crate::progression::PawnTarget;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::enums::LocamatifEnum;
use ro_protocol::structs::AutoLootSettings;
use ro_protocol::udp;

/// The requests no shipped client sends (K218 (2)): `ServerChangeItem`, the first
/// version of the item change; both item changes on an NPC, which has no owning connection; and
/// `UcusDurum`, whose server body would set the movement mode to flying. Their name, if `name` of
/// `class` is one. Their parameters are not read.
pub(super) fn unsent(class: &str, name: &str) -> Option<&'static str> {
    [
        (PAWN, pawn::ServerChangeItemParams::NAME),
        (PAWN, pawn::UcusDurumParams::NAME),
        (udp::NPC_C.name, pawn::ServerChangeItemParams::NAME),
        (udp::NPC_C.name, pawn::ServerChangeItemV2Params::NAME),
    ]
    .into_iter()
    .find_map(|(c, n)| ((c, n) == (class, name)).then_some(n))
}

const PAWN: &str = pawn::ServerChangeItemParams::CLASS;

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
                OptionCall::SystemLine(p) => self.write_social_call(&p, zone)?,
                OptionCall::Forbidden(p) => {
                    self.write_progression_on(PawnTarget::Own, p.as_ref(), zone)?;
                }
            }
        }
        Ok(())
    }
}
