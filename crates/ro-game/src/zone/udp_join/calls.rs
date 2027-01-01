//! Decoding of the client's RPC calls and sub-object blocks into [`Call`]s (R-PROTO-7: decoding
//! never panics and never trusts the client).

use super::ClientRefs;
use super::death::decode_revive_rpc;
use super::dungeon::decode_dungeon_rpc;
use super::items::decode_item_rpc;
use super::progression::decode_progression_rpc;
use super::shop::decode_shop_rpc;
use super::upgrade::decode_upgrade_rpc;
use crate::death::revive::{ReviveRpc, rpc_name as revive_rpc_name};
use crate::event::dungeon::wire::{DungeonRpc, rpc_name as dungeon_rpc_name};
use crate::item::ItemRpc;
use crate::item::inbound::rpc_name as item_rpc_name;
use crate::progression::{ProgressionRpc, rpc_name as progression_rpc_name};
use crate::shop::{ShopRpc, rpc_name as shop_rpc_name};
use crate::upgrade::{UpgradeRpc, rpc_name as upgrade_rpc_name};
use ro_bitstream::BitWriter;
use ro_net_ue::replication::ContentObject;
use ro_net_ue::rpc::write_rpc_block;
use ro_net_ue::{Bits, NetGuid};
use ro_protocol::rep::{RepContext, Rpc};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::CLASSES;
use ro_protocol::ue::ObjectRef;
use ro_protocol::wire_dump::{Flow, Outcome, RpcObject, WireTap};
use ro_protocol::{DecodeError, EncodeError};

/// A client call the session acts on.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Call {
    CheckPossession,
    VerifyViewTarget,
    AuthorizeEnterGame,
    AcknowledgePossession(ObjectRef),
    /// The machine the client names, served by the instance (Phase 8 Task 20).
    Hardware(crate::hardware_id::HardwareClaim),
    ShortTimeout,
    /// `ServerSetSpectatorLocation`: the engine's camera report, sent once at every join while the controller
    /// has no pawn yet; read, checked and taken with nothing to do (the engine applies it only to a spectating
    /// controller, and a Rise player never spectates; the official server answers nothing, K363, K398 (1)).
    SpectatorLocation,
    GetEventStatusMap,
    /// A bingo request (Phase 7 Task 29), served by the instance.
    Bingo(crate::daily::bingo::BingoRpc),
    GetServerQuest,
    /// `ServerGetNpcClinet`: the client's reference, never trusted.
    GetNpc(ObjectRef),
    /// `ServerSaveShortCut` (RPC 304): the edited skill bar, checked by the instance.
    SaveShortcuts(pawn::ServerSaveShortCutParams),
    /// `E106F975E(ClientIsGM?)`, every 15 s from the client of a GM (R-14 #2): compared with the account
    /// (Phase 8 Task 19); a true claim gets no reply.
    GmHeartbeat(bool),
    /// `AntiCheatMessageToServer` (Phase 8 Task 20): its bytes are not read.
    ClientReport(crate::client_report::ClientReport),
    /// `Server_ResponseCpt` (Phase 8 Task 20).
    CaptchaAnswer(ro_protocol::enums::ECaptchaType),
    /// `ServerReportingPlayer` (Phase 8 Task 20).
    Report(crate::instance::ReportClaim),
    /// `CreateNftCharter`, sent by the Export Character Scroll's window (P9-002): NFT is not offered (Phase 8
    /// Task 17, K206). Its wallet address and protection password are read to check the call and dropped here.
    MintNft,
    /// `JailEscape(EscapeObje)` (Phase 8 Task 19): the object is read to check the call, not used.
    JailEscape,
    /// A progression request on the pawn (Phase 3 Task 27), served by the instance.
    Progression(ProgressionRpc),
    /// An inventory request (Phase 3 Task 19), served by the instance.
    Item(ItemRpc),
    /// A shop request (Phase 3 Task 23), served by the instance.
    Shop(ShopRpc),
    /// An upgrade request (Phase 4 Task 11b), served by the instance.
    Upgrade(UpgradeRpc),
    /// A trade request (Phase 4 Task 10), served by the instance.
    Trade(crate::trade::TradeRpc),
    /// A duel request (Phase 7 Task 19), served by the instance.
    Duel(crate::duel::DuelRpc),
    /// A stall request (Phase 6 Task 16a), served by the instance.
    Stall(crate::stall::StallRpc),
    /// A revive request (Phase 3 Task 26), served by the instance.
    Revive(ReviveRpc),
    /// A loot request (Phase 3 Task 30), served by the instance.
    Loot(crate::instance::LootRpc),
    /// `Server_SwitchPremiumType`: the position of the chosen premium (Phase 4 Task 14), checked by
    /// the instance.
    SwitchPremium(u8),
    /// `ServerPlayerHelperUpdate`: the item that adds time to the player helper (Phase 4 Task 33).
    Helper(crate::helper::HelperRpc),
    /// A settings request (Phase 4 Task 35), served by the instance.
    Options(crate::options::OptionRpc),
    /// What the client says about the level's sublevels (Phase 5 Task 5c).
    LevelVisibility(Vec<ro_protocol::ue::LevelVisibilityInfo>),
    /// A GM call on the pawn (`GMMonsterSpawn`, Phase 3 Task 32), gated and served by the instance.
    Gm(crate::gm::GmCall),
    /// The client's word about its entry on the party board (Phase 6 Task 8), served by the instance.
    Companion(crate::social::companions::CompanionRpc),
    /// An appearance request (Phase 4 Task 31), served by the instance.
    Appearance(crate::appearance::AppearanceRpc),
    /// A quest request (Phase 5 Task 9a), served by the instance.
    Quest(crate::quest::QuestRpc),
    /// A request about an event (Phase 7 Task 6), served by the instance.
    Event(crate::instance::EventRpc),
    /// A dungeon request (Phase 7 Task 10), served by the instance.
    Dungeon(DungeonRpc),
    /// A clan request (Phase 6 Task 10), served by the instance.
    Clan(crate::social::clan::wire::ClanRequest),
    /// A request of the damage meter window (Phase 6 Task 9).
    Meter(crate::party::meter::MeterRequest),
    /// `autoParty`: the group search (Phase 6 Task 7; its queue is Phase 7's).
    AutoParty,
}

/// [`write_rpc_block`], then the call's line in the development wire log (Task 41) when the log is
/// on and the RPC's matrix record is not `implemented`: its parameters are encoded once more, with
/// object references taken as they are (the line is not a bunch).
pub(super) fn rpc_block<R: Rpc>(
    wire: &WireTap,
    rpc: &R,
    target: &ContentObject,
    class: &ClassInfo,
    ctx: &mut dyn RepContext,
    w: &mut BitWriter,
) -> Result<(), EncodeError> {
    write_rpc_block(rpc, target, class, ctx, w)?;
    let info = R::INFO;
    if wire.wants_rpc(info.class, info.name) {
        let mut params = BitWriter::new();
        if rpc.write_params(&mut params, &mut ClientRefs).is_ok() {
            let bits = params.num_bits();
            let object = if matches!(target, ContentObject::Actor) {
                RpcObject::Actor
            } else {
                RpcObject::SubObject
            };
            wire.rpc(
                Flow::Out,
                info.class,
                info.name,
                info.index.map(u32::from),
                object,
                Outcome::Sent,
                &params.finish(false),
                bits,
            );
        }
    }
    Ok(())
}

/// The class of a client's sub-object reference (Task 41, wire log only): the client names a
/// sub-object by path (the default GUID with its export: object name and, when sent, the network
/// checksum, which is the checksum of the object's class, UE 5.8.2 `PackageMapClient.cpp:4277-4288`).
/// The one replicated class with that checksum; when several share it (or none is sent), the one
/// of them whose name is the object name or the object name with `_C`. Otherwise the export's
/// name and checksum, for a line with the block's bytes.
pub(super) fn sub_object_class(
    object: &ContentObject,
) -> Result<&'static ClassInfo, (Option<String>, Option<u32>)> {
    let path = match object {
        ContentObject::ClientSubObject(ObjectRef {
            export: Some(export),
            ..
        }) => export.path.as_ref(),
        _ => None,
    };
    let Some(path) = path else {
        return Err((None, None));
    };
    let name = path.name.to_text().ok();
    let checksum = path.network_checksum;
    let by_checksum: Vec<&'static ClassInfo> = CLASSES
        .iter()
        .filter(|c| checksum.is_none_or(|sum| c.checksum == Some(sum)))
        .collect();
    if checksum.is_some()
        && let [only] = by_checksum.as_slice()
    {
        return Ok(only);
    }
    let by_name: Vec<&'static ClassInfo> = by_checksum
        .into_iter()
        .filter(|c| {
            name.as_deref().is_some_and(|n| {
                c.name == n || c.name.strip_suffix("_C").is_some_and(|base| base == n)
            })
        })
        .collect();
    match by_name.as_slice() {
        [only] => Ok(only),
        _ => Err((name, checksum)),
    }
}

/// Decodes the parameters of `R` from a field's payload; every bit must be used.
pub(super) fn params<R: Rpc>(payload: &Bits) -> Result<R, DecodeError> {
    params_into(payload, |value| value)
}

/// [`params`] handed to `take` before the rest of the payload is judged: parameters with a secret are
/// wiped by what `take` makes of them, also when the call is refused.
pub(super) fn params_into<R: Rpc, T>(
    payload: &Bits,
    take: impl FnOnce(R) -> T,
) -> Result<T, DecodeError> {
    let mut r = payload.reader();
    let value = take(R::read_params(&mut r, &mut ClientRefs)?);
    if r.remaining() != 0 {
        return Err(DecodeError::InvalidLength {
            field: R::INFO.name,
        });
    }
    Ok(value)
}

/// The call of one client RPC field; `None` for an RPC the session does not act on.
pub(super) fn decode_call(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<Call>, DecodeError> {
    if let Some(which) = progression_rpc_name(class, name) {
        return Ok(Some(Call::Progression(decode_progression_rpc(
            which, payload,
        )?)));
    }
    if let Some(which) = upgrade_rpc_name(class, name) {
        return Ok(Some(Call::Upgrade(decode_upgrade_rpc(which, payload)?)));
    }
    if let Some(which) = dungeon_rpc_name(class, name) {
        return Ok(Some(Call::Dungeon(decode_dungeon_rpc(which, payload)?)));
    }
    if let Some(rpc) = super::trade::decode_trade_rpc(class, name, payload)? {
        return Ok(Some(Call::Trade(rpc)));
    }
    if let Some(rpc) = super::duel::decode_duel_rpc(class, name, payload)? {
        return Ok(Some(Call::Duel(rpc)));
    }
    if let Some(rpc) = super::stall::decode_stall_rpc(class, name, payload)? {
        return Ok(Some(Call::Stall(rpc)));
    }
    if let Some(rpc) = super::appearance::decode_appearance_rpc(class, name, payload)? {
        return Ok(Some(Call::Appearance(rpc)));
    }
    if let Some(rpc) = super::quests::decode_quest_rpc(class, name, payload)? {
        return Ok(Some(Call::Quest(rpc)));
    }
    if let Some(rpc) = super::events::decode_event_rpc(class, name, payload)? {
        return Ok(Some(Call::Event(rpc)));
    }
    if let Some(rpc) = super::clan::decode_clan_rpc(class, name, payload)? {
        return Ok(Some(Call::Clan(rpc)));
    }
    if let Some(rpc) = super::options::decode_option_rpc(class, name, payload)? {
        return Ok(Some(Call::Options(rpc)));
    }
    if let Some(rpc) = super::companions::decode_state_rpc(class, name, payload)? {
        return Ok(Some(Call::Companion(rpc)));
    }
    if let Some(entries) = super::streaming::decode_level_visibility(class, name, payload)? {
        return Ok(Some(Call::LevelVisibility(entries)));
    }
    let call = match (class, name) {
        ("MMOPlayerController_C", "ServerCheckClientPossessionReliable") => {
            params::<pc::ServerCheckClientPossessionReliableParams>(payload)?;
            Call::CheckPossession
        }
        // The engine's unreliable twin, sent on every slow join until the client has its pawn.
        ("MMOPlayerController_C", "ServerCheckClientPossession") => {
            params::<pc::ServerCheckClientPossessionParams>(payload)?;
            Call::CheckPossession
        }
        ("MMOPlayerController_C", "ServerVerifyViewTarget") => {
            params::<pc::ServerVerifyViewTargetParams>(payload)?;
            Call::VerifyViewTarget
        }
        ("MMOPlayerController_C", "AuthorizeEnterGame") => {
            params::<pc::AuthorizeEnterGameParams>(payload)?;
            Call::AuthorizeEnterGame
        }
        ("MMOPlayerController_C", "ServerAcknowledgePossession") => {
            let p = params::<pc::ServerAcknowledgePossessionParams>(payload)?;
            Call::AcknowledgePossession(p.p.unwrap_or_else(|| ObjectRef::new(0)))
        }
        ("MMOPlayerController_C", "Server_SetMyMacAddressAndHardwareID") => {
            let p = params::<pc::ServerSetMyMacAddressAndHardwareIdParams>(payload)?;
            let text = |value: Option<ro_protocol::FString>| {
                value
                    .and_then(|value| value.to_text().ok())
                    .unwrap_or_default()
            };
            Call::Hardware(crate::hardware_id::HardwareClaim {
                mac: text(p.mac_addr_str),
                hardware_id: text(p.hardware_id_str),
            })
        }
        ("MMOPlayerController_C", "ServerShortTimeout") => {
            params::<pc::ServerShortTimeoutParams>(payload)?;
            Call::ShortTimeout
        }
        (
            pc::ServerSetSpectatorLocationParams::CLASS,
            pc::ServerSetSpectatorLocationParams::NAME,
        ) => {
            params::<pc::ServerSetSpectatorLocationParams>(payload)?;
            Call::SpectatorLocation
        }
        ("MMOPlayerController_C", "E106F975E") => {
            let p = params::<pc::E106F975EParams>(payload)?;
            Call::GmHeartbeat(p.client_is_gm)
        }
        (pc::AntiCheatMessageToServerParams::CLASS, pc::AntiCheatMessageToServerParams::NAME) => {
            Call::ClientReport(crate::client_report::ClientReport::message(
                payload.as_bytes(),
            ))
        }
        (pc::ServerResponseCptParams::CLASS, pc::ServerResponseCptParams::NAME) => {
            let p = params::<pc::ServerResponseCptParams>(payload)?;
            // The engine leaves out a zero, which is no kind of a captcha.
            let kind = p.captcha_type;
            Call::CaptchaAnswer(kind.unwrap_or(ro_protocol::enums::ECaptchaType::None))
        }
        (pc::ServerReportingPlayerParams::CLASS, pc::ServerReportingPlayerParams::NAME) => {
            let p = params::<pc::ServerReportingPlayerParams>(payload)?;
            Call::Report(crate::instance::ReportClaim {
                target: p
                    .target_player_character
                    .unwrap_or_else(|| ObjectRef::new(NetGuid::NULL.0)),
                reporter: p.reporter_id.unwrap_or(0),
            })
        }
        (pc::JailEscapeParams::CLASS, pc::JailEscapeParams::NAME) => {
            params::<pc::JailEscapeParams>(payload)?;
            Call::JailEscape
        }
        (pc::CreateNftCharterParams::CLASS, pc::CreateNftCharterParams::NAME) => {
            params::<pc::CreateNftCharterParams>(payload)?;
            Call::MintNft
        }
        ("MMOPlayerState_C", "ServerGetEventStatusMap") => {
            params::<ps::ServerGetEventStatusMapParams>(payload)?;
            Call::GetEventStatusMap
        }
        (
            pc::ServerGetBingoTicketInformationParams::CLASS,
            pc::ServerGetBingoTicketInformationParams::NAME,
        ) => {
            params::<pc::ServerGetBingoTicketInformationParams>(payload)?;
            Call::Bingo(crate::daily::bingo::BingoRpc::Fetch)
        }
        (
            pc::ServerRegisterBingoNumberCouponParams::CLASS,
            pc::ServerRegisterBingoNumberCouponParams::NAME,
        ) => {
            let p = params::<pc::ServerRegisterBingoNumberCouponParams>(payload)?;
            Call::Bingo(crate::daily::bingo::BingoRpc::Register {
                item: p.item_id.unwrap_or(0),
                slot: p.itemslot.unwrap_or(0),
            })
        }
        (
            pc::ServerBuyDrawTicketAfterBingoParams::CLASS,
            pc::ServerBuyDrawTicketAfterBingoParams::NAME,
        ) => {
            params::<pc::ServerBuyDrawTicketAfterBingoParams>(payload)?;
            Call::Bingo(crate::daily::bingo::BingoRpc::BuyDrawTicket)
        }
        ("ModularPlayerCharacter_C", "GetServerQuest") => {
            params::<pawn::GetServerQuestParams>(payload)?;
            Call::GetServerQuest
        }
        ("ModularPlayerCharacter_C", "ServerSaveShortCut") => {
            Call::SaveShortcuts(params::<pawn::ServerSaveShortCutParams>(payload)?)
        }
        (
            pawn::GmMonsterSpawnParams::CLASS,
            pawn::GmMonsterSpawnParams::NAME
            | pawn::TestRandomizeQuestPoolParams::NAME
            | pawn::RobBagExpansionSlotsParams::NAME,
        ) => match crate::gm::decode_pawn_gm_call(name, payload)? {
            Some(call) => Call::Gm(call),
            None => return Ok(None),
        },
        (pc::ServerSwitchPremiumTypeParams::CLASS, pc::ServerSwitchPremiumTypeParams::NAME) => {
            Call::SwitchPremium(super::premium::decode_switch(payload)?)
        }
        (pc::ServerPlayerHelperUpdateParams::CLASS, pc::ServerPlayerHelperUpdateParams::NAME) => {
            Call::Helper(super::helper::decode_item(payload)?)
        }
        (
            pawn::ServerGetPartyDpsMetricsParams::CLASS,
            pawn::ServerGetPartyDpsMetricsParams::NAME,
        ) => {
            params::<pawn::ServerGetPartyDpsMetricsParams>(payload)?;
            Call::Meter(crate::party::meter::MeterRequest::Get)
        }
        (pc::AutoPartyParams::CLASS, pc::AutoPartyParams::NAME) => {
            params::<pc::AutoPartyParams>(payload)?;
            Call::AutoParty
        }
        (
            pc::ServerUpdateDpsMeterRequestParams::CLASS,
            pc::ServerUpdateDpsMeterRequestParams::NAME,
        ) => {
            params::<pc::ServerUpdateDpsMeterRequestParams>(payload)?;
            Call::Meter(crate::party::meter::MeterRequest::Get)
        }
        (
            pawn::ServerResetPartyDpsMetricsParams::CLASS,
            pawn::ServerResetPartyDpsMetricsParams::NAME,
        ) => {
            params::<pawn::ServerResetPartyDpsMetricsParams>(payload)?;
            Call::Meter(crate::party::meter::MeterRequest::Reset)
        }
        ("MMOPlayerController_C", "ServerGetNpcClinet") => {
            let p = params::<pc::ServerGetNpcClinetParams>(payload)?;
            Call::GetNpc(p.npc.unwrap_or_else(|| ObjectRef::new(NetGuid::NULL.0)))
        }
        _ => match (
            item_rpc_name(class, name),
            shop_rpc_name(class, name),
            revive_rpc_name(class, name),
        ) {
            (Some(which), _, _) => Call::Item(decode_item_rpc(which, payload)?),
            (None, Some(which), _) => Call::Shop(decode_shop_rpc(which, payload)?),
            (None, None, Some(which)) => Call::Revive(decode_revive_rpc(which, payload)?),
            (None, None, None) => match super::loot::decode_loot_rpc(class, name, payload)? {
                Some(rpc) => Call::Loot(rpc),
                None => return Ok(None),
            },
        },
    };
    Ok(Some(call))
}
