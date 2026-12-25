//! The RPCs the server calls on a player's actors (R-PROTO-6): each builder returns the generated
//! parameter struct, filled from the [`Player`], the zone or the engine constants of the catalog
//! (`ro_protocol::facts`); `zone::udp_join` writes them into bunches. Values come from state and
//! the catalog, never from a capture (R-PROTO-9).
//!
//! Lists the server has no data for in Phase 1 (NFTs, pets, crafting, title bonuses, the
//! auto-loot filter) are sent empty: their struct members have no resolved meaning or no system
//! behind them yet (K85, G-P1-03). Sources of the sequence and the values: prototype
//! `docs/pc-rpc-sequence.md` "Sequence" and `docs/rpc-value-matrix.md`.

use super::Player;
use ro_net_ue::NetGuid;
use ro_protocol::enums::{
    EExternalBonusTypes, EExternalTitleTag, EViewTargetBlendFunction, MmoESystemMessageType,
};
use ro_protocol::packet::ENAME_DEFAULT;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{
    BeaconTeleportUser, ExternalTitleBonuses, ExtraBonusInfo, ViewTargetTransitionParams,
};
use ro_protocol::ue::{DateTime, Name, ObjectRef, Rotator, Vector};
use ro_protocol::{FString, facts};
use ro_util::ZoneId;

const _: () = assert!(
    crate::zone::str_eq(facts::UDP_JOIN_RESTART_ROTATION, "zero"),
    "ClientSetRotation sends the zero rotator at the restart"
);
const _: () = assert!(
    crate::zone::str_eq(facts::UDP_VIEW_TARGET_BLEND_FUNCTION, "VTBlend_Cubic"),
    "the view target blend function below is VTBlend_Cubic"
);

/// `BeaconTeleportUser.ZoneKanalID` as the official server sends it (`udp.teleport.zone_kanal_id`,
/// observed 1; its meaning is open).
const ZONE_KANAL_ID: i32 = crate::zone::channel_info::fact_i32(facts::UDP_TELEPORT_ZONE_KANAL_ID);

/// Why an RPC could not be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RpcOutError {
    /// The server clock is before the Unix epoch or beyond `FDateTime`.
    #[error("the server clock does not fit FDateTime")]
    ClockOutOfRange,
}

fn object(guid: NetGuid) -> ObjectRef {
    ObjectRef::new(guid.0)
}

impl Player {
    /// `ClinetLoginPlayerController`: the zone the client entered (the channel's wire zone number,
    /// K113 Q2) and the camera's start, the entry location and the player's facing.
    pub fn login_player_controller(
        &self,
        wire_zone: ZoneId,
    ) -> pc::ClinetLoginPlayerControllerParams {
        pc::ClinetLoginPlayerControllerParams {
            zone_number: Some(wire_zone.0),
            camera_location: Some(Vector {
                x: f64::from(self.spawn_location.x),
                y: f64::from(self.spawn_location.y),
                z: f64::from(self.spawn_location.z),
            }),
            camera_rotation: Some(Rotator::from_degrees(
                0.0,
                f64::from(self.unit.yaw_deg),
                0.0,
            )),
        }
    }

    /// `ChangeAbilty` on the pawn: current and maximum HP and MP. Phase 1 has no item bonus, so
    /// the base maximum is the effective one.
    pub fn change_ability(&self) -> pawn::ChangeAbiltyParams {
        pawn::ChangeAbiltyParams {
            hp: Some(self.unit.health),
            max_hp: Some(self.unit.max_health),
            mp: Some(self.unit.mana),
            max_mp: Some(self.unit.max_mana),
        }
    }

    /// `ClinetSendNft`: the character's NFT list, empty (no NFT system; the members of
    /// `GameNftInfo` have no resolved meaning, K85).
    pub fn nft_list(&self) -> pc::ClinetSendNftParams {
        pc::ClinetSendNftParams {
            new_nft_array: Some(Vec::new()),
        }
    }

    /// The reliable answers to `GetServerQuest` on the pawn, in the official order: accepted and
    /// completed quests, pets, crafting, opened quest skills. The quests are those of the log, named by the
    /// NetGUIDs of `quests` (Phase 5 Task 9a, [`Self::quest_lists`]); the skills are the ones the gate of a
    /// cast asks (Phase 5 Task 16, [`Self::opened_skills`]). The pets are the registered mounts and pets (Phase 4 Task
    /// 13, [`crate::animal::list`]). The craft list has one row per `CraftSytemType` 0..18, zero for a
    /// profession never used, as the official capture shows ([`Self::craft_info`]). The client derives
    /// each profession level from it (`getCraftingLevelByAllAssetDB` over `PlayerCraftArray`), and the
    /// crafting-tool equip gate reads the level (E2E-A m-3).
    pub fn quest_state(
        &self,
        quests: &crate::quest::wire::QuestAssets,
    ) -> (
        pawn::UpdateAcceptedCompletedQuestsParams,
        pawn::ClientReciveAnimalsInfoParams,
        pawn::ClientReciveCraftInfoParams,
        pawn::ClinetRecvSkillOpenParams,
    ) {
        (
            self.quest_lists(quests),
            self.animals_info(),
            self.craft_info(),
            self.opened_skills(),
        )
    }

    /// `ClientReciveAnimalsInfo(NewPlayerAnimals)`: the registered mounts and pets as last projected
    /// ([`crate::animal::Animals::list`]).
    pub fn animals_info(&self) -> pawn::ClientReciveAnimalsInfoParams {
        pawn::ClientReciveAnimalsInfoParams {
            new_player_animals: Some(self.animals.list.clone()),
        }
    }

    /// `ClientExternalBonusInfo`, the unreliable answer to `GetServerQuest`: the king and
    /// achievement title bonuses, both empty (no title system; K85).
    pub fn external_bonus_info(&self) -> pawn::ClientExternalBonusInfoParams {
        pawn::ClientExternalBonusInfoParams {
            new_king_bonus: Some(no_title_bonuses()),
            new_achievement_bonus: Some(no_title_bonuses()),
        }
    }

    /// `TeleportUserSucces` on the PlayerState (Phase 2 Task 27): the zone transfer World issued.
    /// `BeaconTeleportUser` names the destination as the official server did (official session 2,
    /// frames 5314 and 7990): `ZoneID` the destination channel's wire zone number, `ZonePort` and
    /// `ZoneAdress` its endpoint's advertised UDP address, `ZoneKanalID` the observed 1
    /// (`udp.teleport.zone_kanal_id`), an empty `TeleportError`, the TeleportHash as
    /// `TeleportGuid`, the character id as `PlayerID` and the player's session slot as
    /// `PlayerSesIdx` (guessed, the member name only). `ZoneNamePacket` is the package name of the
    /// destination zone's default level (`L_LunaskarKingdom` in frame 7990).
    pub fn teleport_success(
        &self,
        issued: &crate::world::TransferIssued,
        session_idx: Option<u32>,
        zone_name_packet: String,
    ) -> ps::TeleportUserSuccesParams {
        ps::TeleportUserSuccesParams {
            teleport_info: Some(BeaconTeleportUser {
                teleport_error: FString::new(""),
                teleport_guid: FString::new(issued.hash.as_str()),
                player_id: i32::try_from(self.character.0).unwrap_or_else(|_| {
                    // `PlayerID` is an i32; an id beyond it cannot be named, and is made visible
                    // (review M-11).
                    tracing::warn!(
                        character_id = self.character.0,
                        "character id beyond i32; PlayerID 0 in BeaconTeleportUser"
                    );
                    0
                }),
                player_ses_idx: session_idx
                    .and_then(|idx| i32::try_from(idx).ok())
                    .unwrap_or_default(),
                zone_id: issued.wire_zone.0,
                zone_port: i32::from(issued.address.port()),
                zone_adress: FString::new(&issued.address.ip().to_string()),
                zone_kanal_id: ZONE_KANAL_ID,
            }),
            zone_name_packet: Some(FString::new(&zone_name_packet)),
        }
    }

    /// `Client_ReceiveSystemMessage` on the PlayerController's `SocialSystemComponent` sub-object:
    /// the zone-entry line, `Alert` and "You have entered <zone name> <channel>" (official frame
    /// 1547: "You have entered Dorion 1"; K136, G-P3-24). The name and channel are the ones
    /// [`Player::zone_name`] sends in `SetZoneName`.
    pub fn zone_entry_message(
        &self,
        zone_name: &str,
        channel: u32,
    ) -> social::ClientReceiveSystemMessageParams {
        social::ClientReceiveSystemMessageParams {
            system_message_type: Some(MmoESystemMessageType::Alert),
            message: Some(FString::new(&format!(
                "{}{zone_name} {channel}",
                facts::UDP_ZONE_ENTRY_MESSAGE_PREFIX
            ))),
        }
    }

    /// `SetZoneName` on the PlayerState: "<zone> <channel>" (the 0x35 name of the TCP login:
    /// "Dorion 1" and "Dorion 2" official), the channel's wire zone number (`zone + channel - 1`,
    /// K113 Q2) and its event flag.
    pub fn zone_name(
        &self,
        wire_zone: ZoneId,
        zone_name: &str,
        channel: u32,
        is_event_zone: bool,
    ) -> ps::SetZoneNameParams {
        ps::SetZoneNameParams {
            zone_name: Some(FString::new(&format!("{zone_name} {channel}"))),
            zone_number: Some(wire_zone.0),
            is_event_zone,
        }
    }
}

/// The answer to a whisper to a player that is not online (Phase 6 Task 5; the server body of
/// `Server_CreatePrivateMessage`): a line of the type 6, `Status`.
pub(crate) fn whisper_not_online() -> social::ClientReceiveSystemMessageParams {
    social::ClientReceiveSystemMessageParams {
        system_message_type: Some(MmoESystemMessageType::Status),
        message: Some(FString::new(facts::UDP_WHISPER_TEXT_NOT_ONLINE)),
    }
}

/// An `ExtraBonusInfo` without bonus.
fn no_bonus() -> ExtraBonusInfo {
    ExtraBonusInfo {
        tag: EExternalBonusTypes::None,
        value: 0,
        is_percent: false,
    }
}

/// `ExternalTitleBonuses` without title: every bonus empty.
fn no_title_bonuses() -> ExternalTitleBonuses {
    ExternalTitleBonuses {
        title_tag: EExternalTitleTag::None,
        stat_str: no_bonus(),
        stat_dex: no_bonus(),
        stat_hp: no_bonus(),
        stat_int: no_bonus(),
        stat_mp: no_bonus(),
        max_hp: no_bonus(),
        max_mp: no_bonus(),
        weight_bonus: no_bonus(),
        physical_ap: no_bonus(),
        physical_defense: no_bonus(),
        against_warrior_phy_ap: no_bonus(),
        against_rogue_phy_ap: no_bonus(),
        against_mage_phy_ap: no_bonus(),
        against_priest_phy_ap: no_bonus(),
        against_all_monsters_phy_ap: no_bonus(),
        against_warrior_phy_def: no_bonus(),
        against_rogue_phy_def: no_bonus(),
        against_mage_phy_def: no_bonus(),
        against_priest_phy_def: no_bonus(),
        against_all_monsters_phy_def: no_bonus(),
        fire_resistance: no_bonus(),
        cold_resistance: no_bonus(),
        light_resistance: no_bonus(),
        magic_resistance: no_bonus(),
        disease_resistance: no_bonus(),
        poison_resistance: no_bonus(),
        fire_damage: no_bonus(),
        ice_damage: no_bonus(),
        lightning_damage: no_bonus(),
        poison_damage: no_bonus(),
        healing_booster: no_bonus(),
        battle_point_bonus: no_bonus(),
        gathering_xp_bonus: no_bonus(),
        crafting_xp_bonus: no_bonus(),
        xp_bonus: no_bonus(),
        gold_bonus: no_bonus(),
        free_ah_tax: false,
        free_merchant_tax: false,
        free_all_tax: false,
        crafting_cooldown_reduce: no_bonus(),
        crafting_cost_price_reduce: no_bonus(),
        gathering_turn_speed_bonus: no_bonus(),
        crafting_process_time_bonus: no_bonus(),
        different_gathering_reduce_bonus: no_bonus(),
        gathering_double_drop_rate_bonus: no_bonus(),
        gathering_double_xp_rate_bonus: no_bonus(),
        crafting_double_xp_rate_bonus: no_bonus(),
    }
}

// ------------------------------------------------------------------------------------------------
// RPCs of the connection, not of the character
// ------------------------------------------------------------------------------------------------

/// `ClientSetHUD(NewHUDClass)`: the HUD class object (exported by path).
pub fn set_hud(hud_class: NetGuid) -> pc::ClientSetHudParams {
    pc::ClientSetHudParams {
        new_hud_class: Some(object(hud_class)),
    }
}

/// `ClientVoiceHandshakeComplete()` of PostLogin.
pub fn voice_handshake_complete() -> pc::ClientVoiceHandshakeCompleteParams {
    pc::ClientVoiceHandshakeCompleteParams {}
}

/// `ClientEnableNetworkVoice(bEnable)` of PostLogin (`udp.join.network_voice_enabled`).
pub fn enable_network_voice() -> pc::ClientEnableNetworkVoiceParams {
    pc::ClientEnableNetworkVoiceParams {
        b_enable: facts::UDP_JOIN_NETWORK_VOICE_ENABLED,
    }
}

/// `ClientCapBandwidth(Cap)`: the connection's CurrentNetSpeed.
pub fn cap_bandwidth(net_speed: i32) -> pc::ClientCapBandwidthParams {
    pc::ClientCapBandwidthParams {
        cap: Some(net_speed),
    }
}

/// `ClientRestart(NewPawn)` and `ClientRetryClientRestart(NewPawn)`: the pawn to possess.
pub fn restart(pawn: NetGuid) -> pc::ClientRestartParams {
    pc::ClientRestartParams {
        new_pawn: Some(object(pawn)),
    }
}

/// `Client_ClearInventoryUser(pTarget)` on the controller's `SocialSystemComponent`: the
/// character whose inventory a full GM's `Server_ClearMyInventoryRequest` emptied, its own pawn
/// (Phase 3 Task 19; the meaning is read from the parameter name, `guessed`).
pub fn clear_inventory_user(pawn: NetGuid) -> social::ClientClearInventoryUserParams {
    social::ClientClearInventoryUserParams {
        p_target: Some(object(pawn)),
    }
}

/// `ClientRetryClientRestart(NewPawn)`: the answer to a possession check while the client has not
/// acknowledged its pawn (`ServerCheckClientPossessionReliable`).
pub fn retry_restart(pawn: NetGuid) -> pc::ClientRetryClientRestartParams {
    pc::ClientRetryClientRestartParams {
        new_pawn: Some(object(pawn)),
    }
}

/// `ClientSetViewTarget(A, TransitionParams)` with the engine's default transition.
pub fn set_view_target(target: NetGuid) -> pc::ClientSetViewTargetParams {
    // The catalog facts are f64; the engine's members are floats with exact values (0 and 2).
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the cataloged blend values are small integral floats, exact in f32"
    )]
    let (blend_time, blend_exp) = (
        facts::UDP_VIEW_TARGET_BLEND_TIME_S as f32,
        facts::UDP_VIEW_TARGET_BLEND_EXP as f32,
    );
    pc::ClientSetViewTargetParams {
        a: Some(object(target)),
        transition_params: Some(ViewTargetTransitionParams {
            blend_time,
            blend_function: EViewTargetBlendFunction::VtBlendCubic,
            blend_exp,
            b_lock_outgoing: facts::UDP_VIEW_TARGET_LOCK_OUTGOING,
        }),
    }
}

/// `ClientSetCameraMode(NAME_Default)` (`APlayerController::ResetCameraMode`).
pub fn reset_camera_mode() -> pc::ClientSetCameraModeParams {
    pc::ClientSetCameraModeParams {
        new_cam_mode: Some(Name::Hardcoded(ENAME_DEFAULT)),
    }
}

/// `ClientSetRotation(NewRotation, bResetCamera)` of the restart.
pub fn restart_rotation() -> pc::ClientSetRotationParams {
    pc::ClientSetRotationParams {
        new_rotation: Some(Rotator::from_degrees(0.0, 0.0, 0.0)),
        b_reset_camera: facts::UDP_JOIN_RESTART_RESET_CAMERA,
    }
}

/// `PlayerPostBegin()`.
pub fn post_begin() -> pc::PlayerPostBeginParams {
    pc::PlayerPostBeginParams {}
}

/// `Client_LoadPlayer()`: the answer to `AuthorizeEnterGame`.
pub fn load_player() -> pc::ClientLoadPlayerParams {
    pc::ClientLoadPlayerParams {}
}

/// `Client_UpdateServerTime(dtServerTime)`: the server's UTC clock as `FDateTime` ticks.
///
/// # Errors
/// [`RpcOutError::ClockOutOfRange`] for a clock before the epoch or beyond `FDateTime`.
pub fn update_server_time(
    unix_millis: i64,
) -> Result<pc::ClientUpdateServerTimeParams, RpcOutError> {
    if unix_millis < 0 {
        return Err(RpcOutError::ClockOutOfRange);
    }
    let ticks = unix_millis
        .checked_mul(facts::UDP_DATE_TIME_TICKS_PER_MS)
        .and_then(|t| t.checked_add(facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS))
        .ok_or(RpcOutError::ClockOutOfRange)?;
    Ok(pc::ClientUpdateServerTimeParams {
        dt_server_time: Some(DateTime { ticks }),
    })
}

/// `ClientRecvEventStatusMap(ClientEventsStatus)`: the answer to `ServerGetEventStatusMap`, empty
/// (no event system in Phase 1).
pub fn event_status_map() -> ps::ClientRecvEventStatusMapParams {
    ps::ClientRecvEventStatusMapParams {
        client_events_status: Some(Vec::new()),
    }
}
