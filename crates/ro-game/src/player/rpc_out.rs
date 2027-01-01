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
use crate::world::room_name;
use ro_net_ue::NetGuid;
use ro_protocol::enums::{
    CharacterNftMintOpcodes, EViewTargetBlendFunction, MmoESystemMessageType,
};
use ro_protocol::packet::ENAME_DEFAULT;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{BeaconTeleportUser, ViewTargetTransitionParams};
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

    /// `ClinetSendNft`: the character's NFT list. It is empty and stays so: NFT is not offered
    /// (Phase 8 Task 17), so no character has one.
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
    ///
    /// In a room the line names the room as `SetZoneName` does ("<Name>-<zone>"): `guessed` (R-PROTO-10), no
    /// recording holds the line of a room entry.
    pub fn zone_entry_message(
        &self,
        zone_name: &str,
        wire_zone: ZoneId,
        channel: u32,
    ) -> social::ClientReceiveSystemMessageParams {
        social::ClientReceiveSystemMessageParams {
            system_message_type: Some(MmoESystemMessageType::Alert),
            message: Some(FString::new(&format!(
                "{}{}",
                facts::UDP_ZONE_ENTRY_MESSAGE_PREFIX,
                self.wire_zone_name(zone_name, wire_zone, channel)
            ))),
        }
    }

    /// `SetZoneName` on the PlayerState: the zone's name as this player's server sends it
    /// ([`Player::wire_zone_name`]: "Dorion 1" and "Dorion 2" official on a channel, "LandOfDespair-15000" in a
    /// room), the channel's wire zone number (`zone + channel - 1`, K113 Q2) and its event flag.
    pub fn zone_name(
        &self,
        wire_zone: ZoneId,
        zone_name: &str,
        channel: u32,
        is_event_zone: bool,
    ) -> ps::SetZoneNameParams {
        ps::SetZoneNameParams {
            zone_name: Some(FString::new(
                &self.wire_zone_name(zone_name, wire_zone, channel),
            )),
            zone_number: Some(wire_zone.0),
            is_event_zone,
        }
    }

    /// The zone's name as this player's server sends it in 0x35 `zone_name`, `SetZoneName` and the zone-entry
    /// line: on a channel "`<Zone> n`" (official "Dorion 1", "Dorion 2"); for a member of a room, whose server is
    /// the room's, "`<Name>-<zone>`" ([`room_name`], K409 (11): official "LandOfDespair-15000",
    /// "SnowWar-18501"). `wire_zone` is the channel's wire zone number; a room runs as channel 1, so it is the
    /// zone's own (K349).
    pub fn wire_zone_name(&self, zone_name: &str, wire_zone: ZoneId, channel: u32) -> String {
        if self.room.is_some() {
            room_name(zone_name, wire_zone)
        } else {
            format!("{zone_name} {channel}")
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

// ------------------------------------------------------------------------------------------------
// RPCs of the connection, not of the character
// ------------------------------------------------------------------------------------------------

/// `ClientSetHUD(NewHUDClass)`: the HUD class object (exported by path).
pub fn set_hud(hud_class: NetGuid) -> pc::ClientSetHudParams {
    pc::ClientSetHudParams {
        new_hud_class: Some(object(hud_class)),
    }
}

/// `ClientReceiveLocalizedMessage(Message, Switch, ...)` after a gameplay event (P9-509 group G12): the message
/// class `class` (`ModularPlayerCharacter_C`), `Switch` 4 as in every official call, and no player states and no
/// context object (`guessed`: the recorded names are masked).
pub fn localized_message(class: NetGuid) -> pc::ClientReceiveLocalizedMessageParams {
    pc::ClientReceiveLocalizedMessageParams {
        message: Some(object(class)),
        switch: i32::try_from(facts::UDP_LOCALIZED_MESSAGE_SWITCH).ok(),
        related_player_state_1: None,
        related_player_state_2: None,
        optional_object: None,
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

/// `ClientUpdateMultipleLevelsStreamingStatus(LevelStatuses)` of `AGameModeBase::ReplicateStreamingStatus`,
/// with the list left empty: every official send carries 1 bit, the parameter at its default (K385 section F,
/// guessed), and no level of ours streams a sublevel from the server (`zone::streaming`).
pub fn levels_streaming_status() -> pc::ClientUpdateMultipleLevelsStreamingStatusParams {
    pc::ClientUpdateMultipleLevelsStreamingStatusParams {
        level_statuses: None,
    }
}

/// `ClientFlushLevelStreaming()`, the end of `AGameModeBase::ReplicateStreamingStatus` (K385 section F).
pub fn flush_level_streaming() -> pc::ClientFlushLevelStreamingParams {
    pc::ClientFlushLevelStreamingParams {}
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

/// `Client_CharacterNFTMintResult(ResultCode)` on the controller's `SocialSystemComponent`: the
/// answer to every `CreateNftCharter` (Phase 8 Task 17). NFT is not offered, so no wallet is ever
/// registered; the client shows "Character conversion process has failed, Your wallet not
/// registered." for this code, and its window stops waiting.
pub fn nft_mint_refused() -> social::ClientCharacterNftMintResultParams {
    social::ClientCharacterNftMintResultParams {
        result_code: Some(CharacterNftMintOpcodes::CnftMintWalletNotRegistered),
    }
}

/// `B9C2B9E()`: the client closes its game (`QuitGame`, read from its bytecode). The official server sends
/// it to a client that claims to be a GM and is none (Phase 8 Task 19).
pub fn quit_game() -> pc::B9C2B9EParams {
    pc::B9C2B9EParams {}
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
    Ok(pc::ClientUpdateServerTimeParams {
        dt_server_time: Some(date_time(unix_millis)?),
    })
}

/// `unix_millis` as an `FDateTime`.
fn date_time(unix_millis: i64) -> Result<DateTime, RpcOutError> {
    if unix_millis < 0 {
        return Err(RpcOutError::ClockOutOfRange);
    }
    let ticks = unix_millis
        .checked_mul(facts::UDP_DATE_TIME_TICKS_PER_MS)
        .and_then(|t| t.checked_add(facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS))
        .ok_or(RpcOutError::ClockOutOfRange)?;
    Ok(DateTime { ticks })
}

/// `Client_GetServerTime(GameGlobalDate, GameGlobalDateUTC, GameGlobalUnixTime)`: the answer to
/// `Server_GetServerTimes` (Phase 8 Task 24). Never captured; the three meanings follow from the names. The
/// local one is in the server's zone (`server_utc_offset_hours`, UTC+3 as officially, K219 (5)).
///
/// # Errors
/// [`RpcOutError::ClockOutOfRange`] for a clock one of the three cannot hold.
pub fn server_times(
    unix_millis: i64,
    zone: crate::server_zone::ServerZone,
) -> Result<social::ClientGetServerTimeParams, RpcOutError> {
    let ahead = zone
        .wire_s(0)
        .checked_mul(1000)
        .and_then(|ahead_ms| unix_millis.checked_add(ahead_ms))
        .ok_or(RpcOutError::ClockOutOfRange)?;
    let seconds = i32::try_from(unix_millis.div_euclid(1000));
    Ok(social::ClientGetServerTimeParams {
        game_global_date: Some(date_time(ahead)?),
        game_global_date_utc: Some(date_time(unix_millis)?),
        game_global_unix_time: Some(seconds.map_err(|_| RpcOutError::ClockOutOfRange)?),
    })
}

/// `Client_ForceCaptchaReason(dataType, TerminationInterval)`: the client opens its captcha window.
pub fn force_captcha(kind: ro_protocol::enums::ECaptchaType) -> pc::ClientForceCaptchaReasonParams {
    pc::ClientForceCaptchaReasonParams {
        data_type: Some(kind),
        termination_interval: Some(crate::captcha::TOLD_INTERVAL_S),
    }
}

/// `ClientForceUpgradeCaptcha()`: the captcha window of the anvil (kind 3).
pub fn upgrade_captcha() -> pc::ClientForceUpgradeCaptchaParams {
    pc::ClientForceUpgradeCaptchaParams {}
}

/// `OnClientRandomMacroCaptcha()`: the captcha window of the random check (kind 5).
pub fn random_captcha() -> pc::OnClientRandomMacroCaptchaParams {
    pc::OnClientRandomMacroCaptchaParams {}
}

/// `ClinetPing()`: the answer to `ServerPing` (Phase 8 Task 24); the client measures the time between.
pub fn ping() -> social::ClinetPingParams {
    social::ClinetPingParams {}
}
