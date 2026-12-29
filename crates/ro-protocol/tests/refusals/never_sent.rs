//! The messages the server never sends on purpose (catalog key `never_sent`, Phase 8 Tasks 13, 15 and
//! 17, K320, and the matrix gate: K276 (1), K136, K210 (5)): no production source names the generated
//! type of one, so none can be written. The scan reads the text of `crates/*/src` without the
//! generated code.

use ro_protocol::refusal::never_sent;
use ro_protocol::rpcs::RPCS;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().unwrap() != "generated" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The hand-written production sources, by path.
fn sources() -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(crates_dir()).unwrap() {
        let src = entry.unwrap().path().join("src");
        if src.is_dir() {
            rust_files(&src, &mut files);
        }
    }
    files
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path).unwrap();
            (path, text)
        })
        .collect()
}

/// `rpc:<class>.<name>` to the module and the parameter type the generator wrote for it. An RPC
/// without a codec has no type.
fn parameter_types() -> BTreeMap<String, (String, String)> {
    let path = crates_dir().join("ro-protocol/src/generated/rpcs.rs");
    let text = std::fs::read_to_string(path).unwrap();
    let (mut module, mut record) = (String::new(), None);
    let mut out = BTreeMap::new();
    let ident = |rest: &str| -> String {
        rest.chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect()
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("pub mod ") {
            module = ident(rest);
        } else if let Some(rest) = line.trim_start().strip_prefix("/// catalog: rpc `") {
            record = Some(format!("rpc:{}", rest.trim_end_matches('`')));
        } else if let Some(rest) = line.strip_prefix("    pub struct ")
            && let Some(id) = record.take()
        {
            out.insert(id, (module.clone(), ident(rest)));
        }
    }
    out
}

/// The names under which the sources use each module of `ro_protocol::rpcs`: its own and every
/// `use … as` name. A child module takes such a name from its parent, so they count everywhere.
fn module_names(sources: &[(PathBuf, String)]) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (_, text) in sources {
        for rest in text.split("rpcs::").skip(1) {
            let Some(end) = rest.find([';', '{', '(', ',', '\n']) else {
                continue;
            };
            let mut words = rest[..end].split_whitespace();
            let module = words.next().unwrap_or_default();
            let module = module.split("::").next().unwrap_or_default().to_owned();
            let names = out.entry(module.clone()).or_default();
            names.insert(module);
            if let (Some("as"), Some(alias)) = (words.next(), words.next()) {
                names.insert(alias.to_owned());
            }
        }
    }
    out
}

/// Whether `text` holds `name` as a whole path end: no longer identifier starts or ends with it.
fn names(text: &str, name: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name).any(|(at, _)| {
        !text[..at].chars().next_back().is_some_and(part)
            && !text[at + name.len()..].chars().next().is_some_and(part)
    })
}

/// The files that use the type of `record`.
fn users(
    module: &str,
    ty: &str,
    aliases: &BTreeMap<String, BTreeSet<String>>,
    sources: &[(PathBuf, String)],
) -> Vec<PathBuf> {
    let own = BTreeSet::from([module.to_owned()]);
    let aliases = aliases.get(module).unwrap_or(&own);
    let braces = format!("rpcs::{module}::{{");
    sources
        .iter()
        .filter(|(_, text)| {
            text.contains(ty)
                && (aliases.iter().any(|a| names(text, &format!("{a}::{ty}")))
                    || text
                        .split(braces.as_str())
                        .skip(1)
                        .any(|list| names(list.split('}').next().unwrap_or_default(), ty)))
        })
        .map(|(path, _)| path.clone())
        .collect()
}

// covers: rpc:MMOPlayerController_C.ClientFlushLevelStreaming
// covers: rpc:MMOPlayerController_C.ClientUpdateLevelStreamingStatus
// covers: rpc:MMOPlayerController_C.ClientUpdateMultipleLevelsStreamingStatus
// covers: rpc:MMOPlayerController_C.ClientSetLocation rpc:MMOPlayerController_C.ClinetSendDeleteNft
// covers: rpc:ModularPlayerCharacter_C.ClientAckGoodMove
// covers: rpc:ModularPlayerCharacter_C.ClientAdjustPosition
// covers: rpc:ModularPlayerCharacter_C.ClientAdjustRootMotionPosition
// covers: rpc:ModularPlayerCharacter_C.ClientAdjustRootMotionSourcePosition
// covers: rpc:ModularPlayerCharacter_C.ClientMoveResponsePacked
// covers: rpc:ModularPlayerCharacter_C.ClientVeryShortAdjustPosition
// covers: rpc:ModularPlayerCharacter_C.MulticastResetLocation rpc:NPC_C.AllPointChangeClinet
// covers: rpc:ModularPlayerCharacter_C.multiCastSetMovementMode rpc:ModularPlayerCharacter_C.DebugDrawCinet
// covers: rpc:ModularPlayerCharacter_C.RootMotionDebugClientPrintOnScreen
// covers: rpc:MMOPlayerController_C.OnServerStartedVisualLogger
// covers: rpc:NPC_C.AllSkillPointChangeClinet rpc:NPC_C.BankaGoldIslemClinet rpc:NPC_C.ChangeAbilty
// covers: rpc:NPC_C.ChangeExpClinet rpc:NPC_C.ChangeGoldClinetSend rpc:NPC_C.ChangePlayerClass
// covers: rpc:NPC_C.ChangePlayerHelper rpc:NPC_C.ChangePlayerLevelMulticast
// covers: rpc:NPC_C.ChangePlayerLvlClinet rpc:NPC_C.ChangePlayerLvlMultiCast
// covers: rpc:NPC_C.ClassChangeClinet rpc:NPC_C.ClientAckGoodMove rpc:NPC_C.ClientAdjustPosition
// covers: rpc:NPC_C.ClientAdjustRootMotionPosition rpc:NPC_C.ClientAdjustRootMotionSourcePosition
// covers: rpc:NPC_C.ClientBankaToInventory rpc:NPC_C.ClientCheatFly rpc:NPC_C.ClientCheatGhost
// covers: rpc:NPC_C.ClientCheatWalk rpc:NPC_C.ClientMoveResponsePacked
// covers: rpc:NPC_C.ClientNativeNewOfflineShopItem rpc:NPC_C.ClientNativeOfflineShopInventorty
// covers: rpc:NPC_C.ClientReceiveAuctionMyOrders rpc:NPC_C.ClientReceiveLoot
// covers: rpc:NPC_C.ClientRefreshAuctionHouse rpc:NPC_C.ClientSpyMod
// covers: rpc:NPC_C.ClientVeryShortAdjustPosition rpc:NPC_C.ClientZblock
// covers: rpc:NPC_C.Client_ClanGradeUpdate rpc:NPC_C.Client_CraftingProcessSpeedChange
// covers: rpc:NPC_C.Client_GateTeleportCostError rpc:NPC_C.Client_GiveResultEventCompeteMatchReward
// covers: rpc:NPC_C.Client_JewelryUpgradeResult rpc:NPC_C.Client_ResetPointCallback
// covers: rpc:NPC_C.Client_RewindableUpgradeResult rpc:NPC_C.Client_SetAreaMaxHPBonusResult
// covers: rpc:NPC_C.Client_SkillPointPresetResult rpc:NPC_C.Client_TeleportBlockStatusRep
// covers: rpc:NPC_C.Client_UpdateClanBonusses rpc:NPC_C.Client_UpdatePunishment
// covers: rpc:NPC_C.Client_UpdateSkillCooldownReduceOrAdd rpc:NPC_C.ClinetBagProcess
// covers: rpc:NPC_C.ClinetNativeDeatNotice rpc:NPC_C.ClinetPazarSatinAlNativeFailed
// covers: rpc:NPC_C.ClinetPazarSatinAlNativeSuccesItem rpc:NPC_C.ClinetPlayerClanDoneteNP
// covers: rpc:NPC_C.ClinetTradeItemSuccesOwner rpc:NPC_C.ClinetTradeItemSuccesTarget
// covers: rpc:NPC_C.ClinetUpdateAngerGauge rpc:NPC_C.DebugDrawCinet
// covers: rpc:NPC_C.ExchangeAgreeTradeClinetSend rpc:NPC_C.ExchangeCancelClinetSend
// covers: rpc:NPC_C.ExchangeDecideClinetSend rpc:NPC_C.MulticatNewGmMode
// covers: rpc:NPC_C.PlayerMultiSetRotation rpc:NPC_C.PointChangeClinet rpc:NPC_C.PvpWaitingUI
// covers: rpc:NPC_C.ReadyActivateClinetSend rpc:NPC_C.ReadyDecideClinetSend
// covers: rpc:NPC_C.RootMotionDebugClientPrintOnScreen rpc:NPC_C.SendClientActionPointsChange
// covers: rpc:NPC_C.SendClinetBankaIslem rpc:NPC_C.SendClinetCollectionRacePlusAcceptResult
// covers: rpc:NPC_C.SendClinetCollectionRacePlusCompleteResult
// covers: rpc:NPC_C.SendClinetCollectionRacePlusPartyCountChange rpc:NPC_C.SendClinetLoyaltyChange
// covers: rpc:NPC_C.SendClinetUpdateCollectionRacePlusAll
// covers: rpc:NPC_C.SendClinetUpdateCollectionRacePlusFish
// covers: rpc:NPC_C.SendClinetUpdateCollectionRacePlusGather
// covers: rpc:NPC_C.SendClinetUpdateCollectionRacePlusTask rpc:NPC_C.SendClinetUpdateQuestTask
// covers: rpc:NPC_C.SendMyInfo rpc:NPC_C.SendSkillPoint rpc:NPC_C.ServerTradeItemFailedClinet
// covers: rpc:NPC_C.SetFiveClanCrystalClass rpc:NPC_C.SkillPointChangeClinet
// covers: rpc:NPC_C.SkillRangeDebugClient rpc:NPC_C.TradeRecvGoldChangeSuccesClinet
// covers: rpc:NPC_C.UpdateExpClinet rpc:NPC_C.UpdateInventoryNativeGiveItem
// covers: rpc:NPC_C.UpdateInventoryNativeRobItemClinet rpc:NPC_C.ahmedtest
// covers: rpc:NPC_C.bpf__MultiCast__pf rpc:NPC_C.bpf__runOnOwnerClinet__pf
// covers: rpc:NPC_C.sendPlayerDeathMatchInitPacket
// covers: rpc:SocialSystemComponent_C.Client_GetNFTBonusChangeMenu
// covers: rpc:SocialSystemComponent_C.Client_NFTBonusSetResult tcp:0x02:position_set_facing_yaw
// covers: tcp:0x27:chat_party_message rpc:MMOPlayerState_C.ClinetClanMessagePM
// covers: rpc:MMOPlayerState_C.ClinetSendSeekingPartyStatusUpdate
// covers: rpc:SocialSystemComponent_C.Client_FriendAddRequest
// covers: rpc:SocialSystemComponent_C.Client_FriendAddRequestCall
// covers: rpc:SocialSystemComponent_C.Client_FriendRequestSendStatus
// covers: rpc:SocialSystemComponent_C.Client_UpdateFriendList rpc:NPC_C.Client_ClanCapeSkinUpdate
// covers: rpc:MMOPlayerController_C.BeginClientSetSpectatorCamera
// covers: rpc:MMOPlayerController_C.ClientAckTimeDilation
// covers: rpc:MMOPlayerController_C.ClientAddTextureStreamingLoc
// covers: rpc:MMOPlayerController_C.ClientCancelPendingMapChange
// covers: rpc:MMOPlayerController_C.ClientClearCameraLensEffects
// covers: rpc:MMOPlayerController_C.ClientCommitMapChange
// covers: rpc:MMOPlayerController_C.ClientEndOnlineSession
// covers: rpc:MMOPlayerController_C.ClientForceGarbageCollection
// covers: rpc:MMOPlayerController_C.ClientGotoState rpc:MMOPlayerController_C.ClientIgnoreLookInput
// covers: rpc:MMOPlayerController_C.ClientIgnoreMoveInput rpc:MMOPlayerController_C.ClientMutePlayer
// covers: rpc:MMOPlayerController_C.ClientPlayForceFeedback_Internal
// covers: rpc:MMOPlayerController_C.ClientPlaySound rpc:MMOPlayerController_C.ClientPlaySoundAtLocation
// covers: rpc:MMOPlayerController_C.ClientPrepareMapChange
// covers: rpc:MMOPlayerController_C.ClientPrestreamTextures rpc:MMOPlayerController_C.ClientRepObjRef
// covers: rpc:MMOPlayerController_C.ClientReset rpc:MMOPlayerController_C.ClientSetBlockOnAsyncLoading
// covers: rpc:MMOPlayerController_C.ClientSetCameraFade
// covers: rpc:MMOPlayerController_C.ClientSetCinematicMode
// covers: rpc:MMOPlayerController_C.ClientSetForceMipLevelsToBeResident
// covers: rpc:MMOPlayerController_C.ClientSetSpectatorWaiting
// covers: rpc:MMOPlayerController_C.ClientSetupNetworkPhysicsTimestamp
// covers: rpc:MMOPlayerController_C.ClientSpawnCameraLensEffect
// covers: rpc:MMOPlayerController_C.ClientSpawnGenericCameraLensEffect
// covers: rpc:MMOPlayerController_C.ClientStartCameraShake
// covers: rpc:MMOPlayerController_C.ClientStartOnlineSession
// covers: rpc:MMOPlayerController_C.ClientStopCameraShake
// covers: rpc:MMOPlayerController_C.ClientStopForceFeedback
// covers: rpc:MMOPlayerController_C.ClientTravelInternal rpc:MMOPlayerController_C.ClientUnmutePlayer
// covers: rpc:MMOPlayerController_C.ClientUnmutePlayers
// covers: rpc:SocialSystemComponent_C.Client_GetSpecificCommandStatus
// covers: rpc:SocialSystemComponent_C.Client_GetItemInfoShoutMsg tcp:0x27:chat_gm_message_27
// covers: tcp:0x27:chat_gm_message_28
// covers: rpc:CharacterHelperComponent_C.StartHelperClinet
// covers: rpc:SocialSystemComponent_C.Client_DropTestRequest
// covers: tcp:0x27:chat_say_receive tcp:0x27:chat_yell_receive tcp:0x27:chat_general_receive
// covers: tcp:0x27:chat_clan_receive tcp:0x27:chat_private_receive
// covers: rpc:SocialSystemComponent_C.Client_CreateMessage
// covers: rpc:SocialSystemComponent_C.Client_ReceiveLocalMessage
// covers: rpc:SocialSystemComponent_C.Client_ReceiveNetworkMessage
// covers: rpc:SocialSystemComponent_C.Client_ReceivePMMessage
// covers: rpc:ModularPlayerCharacter_C.ReceiveLoot
// covers: rpc:ModularPlayerCharacter_C.MoveItemFailed rpc:ModularPlayerCharacter_C.MultiCastAHPazar
// covers: tcp:0x84:actor_hp_update
// covers: tcp:0x84:actor_hp_update_alt
// covers: tcp:0x84:actor_res_hp_type_update
// covers: tcp:0x84:actor_mp_update
// covers: tcp:0x84:actor_mp_update_alt
// covers: tcp:0x84:actor_invisibility_update
// covers: tcp:0x84:actor_player_helper_flag_update
// covers: tcp:0x84:actor_team_id_update
// covers: tcp:0x84:actor_ai_hp_turn_update
// covers: tcp:0x84:actor_merchant_state_update
// covers: rpc:ModularPlayerCharacter_C.ClinetMonsterLocation
// covers: rpc:ModularPlayerCharacter_C.Client_UpdateSkillCooldownReduceOrAdd
// covers: tcp:0x07:hp_set tcp:0x07:mp_set tcp:0x13:char_state_full_init tcp:0x15:name_message_hp_1
// covers: tcp:0x15:name_message_mp tcp:0x36:game_loading_screen tcp:0x17:client_mode_flag_toggle
// covers: tcp:0x34:item_durability_update_actor rpc:MMOPlayerController_C.ClinetTravelZone
// covers: rpc:MMOPlayerController_C.ClientMessage rpc:MMOPlayerController_C.ClientTeamMessage
// covers: rpc:ModularPlayerCharacter_C.ClinetDeatNotice
// covers: rpc:ModularPlayerCharacter_C.MoveInventoryStackClinet
// covers: rpc:ChatAreaMaradon_C.ReloadZoneClinet rpc:ChatArea_Base_C.ReloadZoneClinet
// covers: rpc:NPC_C.MulticastAgreeReSpawmEmit rpc:NPC_C.MulticastAgreeReSpawmNiagara
// covers: rpc:NPC_C.Multi_PlayMontage rpc:NPC_C.Multi_PlaySound
// covers: rpc:MMOOnlineBeaconClientServer.ClientGetUserInfo
// covers: rpc:MMOOnlineBeaconClientServer.ClientGetUserInfoFailed
// covers: rpc:ModularPlayerCharacter_C.NationChangeTest rpc:ModularPlayerCharacter_C.RaceTest
#[test]
fn no_production_code_builds_a_message_that_is_never_sent() {
    let sources = sources();
    let types = parameter_types();
    let aliases = module_names(&sources);
    // Vacuum guards: the scan finds messages the server does send, by an RPC type and by a TCP
    // variant, and the table holds the 97 rows of Phase 8 Tasks 13, 15 and 17 and the 38 of the matrix
    // gate (K276 (1), K136, K210 (5)); K368 (4) added `StartHelperClinet`, K372 (1)
    // `Client_DropTestRequest`.
    let find = |record: &str| {
        let (module, ty) = &types[record];
        users(module, ty, &aliases, &sources)
    };
    assert_eq!(find("rpc:MMOPlayerController_C.ClinetSendNft").len(), 1);
    assert!(!find("rpc:NPC_C.DeathNotify").is_empty());
    let tcp = |variant: &str| {
        let name = format!("TcpMessage::{variant}");
        sources.iter().any(|(_, text)| names(text, &name))
    };
    assert!(tcp("ActorInitTransform"));
    assert!(never_sent().len() >= 137, "{}", never_sent().len());

    for row in never_sent() {
        let variant = match row.record {
            "tcp:0x02:position_set_facing_yaw" => Some("PositionSetFacingYaw"),
            "tcp:0x27:chat_party_message" => Some("ChatPartyMessage"),
            "tcp:0x27:chat_gm_message_27" => Some("ChatGmMessage27"),
            "tcp:0x27:chat_gm_message_28" => Some("ChatGmMessage28"),
            // K384 (1): the zone's chat copies.
            "tcp:0x27:chat_say_receive" => Some("ChatSayReceive"),
            "tcp:0x27:chat_yell_receive" => Some("ChatYellReceive"),
            "tcp:0x27:chat_general_receive" => Some("ChatGeneralReceive"),
            "tcp:0x27:chat_clan_receive" => Some("ChatClanReceive"),
            "tcp:0x27:chat_private_receive" => Some("ChatPrivateReceive"),
            // K386: the s2c 0x84 records.
            "tcp:0x84:actor_hp_update" => Some("ActorHpUpdate"),
            "tcp:0x84:actor_hp_update_alt" => Some("ActorHpUpdateAlt"),
            "tcp:0x84:actor_res_hp_type_update" => Some("ActorResHpTypeUpdate"),
            "tcp:0x84:actor_mp_update" => Some("ActorMpUpdate"),
            "tcp:0x84:actor_mp_update_alt" => Some("ActorMpUpdateAlt"),
            "tcp:0x84:actor_invisibility_update" => Some("ActorInvisibilityUpdate"),
            "tcp:0x84:actor_player_helper_flag_update" => Some("ActorPlayerHelperFlagUpdate"),
            "tcp:0x84:actor_team_id_update" => Some("ActorTeamIdUpdate"),
            "tcp:0x84:actor_ai_hp_turn_update" => Some("ActorAiHpTurnUpdate"),
            "tcp:0x84:actor_merchant_state_update" => Some("ActorMerchantStateUpdate"),
            // K398 (1): never seen in the official sessions although their triggers happened.
            "tcp:0x07:hp_set" => Some("HpSet"),
            "tcp:0x07:mp_set" => Some("MpSet"),
            "tcp:0x13:char_state_full_init" => Some("CharStateFullInit"),
            "tcp:0x15:name_message_hp_1" => Some("NameMessageHp1"),
            "tcp:0x15:name_message_mp" => Some("NameMessageMp"),
            "tcp:0x36:game_loading_screen" => Some("GameLoadingScreen"),
            "tcp:0x17:client_mode_flag_toggle" => Some("ClientModeFlagToggle"),
            "tcp:0x34:item_durability_update_actor" => Some("ItemDurabilityUpdateActor"),
            _ => None,
        };
        if let Some(variant) = variant {
            assert!(!tcp(variant), "{}", row.record);
            continue;
        }
        // K403 (1): the engine control messages without a server-side trigger. A sender would name the message's
        // variant; `DestructionInfo` has no codec, so nothing can build it.
        if let Some(name) = row.record.strip_prefix("nmt:") {
            let variant = match name {
                "NetGUIDAssign" => Some("NmtMessage::NetGuidAssign"),
                "GameSpecific" => Some("NmtMessage::GameSpecific"),
                "DestructionInfo" => None,
                _ => panic!("tell this test how the server would build {}", row.record),
            };
            if let Some(variant) = variant {
                let used = sources.iter().any(|(path, text)| {
                    !path.components().any(|c| c.as_os_str() == "generated") && names(text, variant)
                });
                assert!(!used, "{}", row.record);
            }
            continue;
        }
        let Some(rpc) = row.record.strip_prefix("rpc:") else {
            panic!("tell this test how the server would build {}", row.record);
        };
        if types.contains_key(row.record) {
            let users = find(row.record);
            assert!(users.is_empty(), "{} in {users:?}", row.record);
        } else {
            let (class, name) = rpc.split_once('.').unwrap();
            let info = RPCS
                .iter()
                .find(|r| r.class == class && r.name == name)
                .unwrap();
            assert!(!info.has_codec, "{} has no type to look for", row.record);
        }
    }
}

/// P6-C1 (Phase 6 closing scan): the Phase 6 messages that the sockets carry instead stay socket-only
/// by K308 (4) until a recording shows them on official (recording item 27), and an NPC wears no
/// clan cape (K207 (1)). Each is a decided `never_sent` row, so the matrix counts it as implemented.
#[test]
fn the_phase_6_messages_the_sockets_carry_are_never_sent() {
    let expected = [
        ("rpc:MMOPlayerState_C.ClinetClanMessagePM", "K308"),
        (
            "rpc:MMOPlayerState_C.ClinetSendSeekingPartyStatusUpdate",
            "K308",
        ),
        ("rpc:NPC_C.Client_ClanCapeSkinUpdate", "K207"),
        (
            "rpc:SocialSystemComponent_C.Client_FriendAddRequest",
            "K308",
        ),
        (
            "rpc:SocialSystemComponent_C.Client_FriendAddRequestCall",
            "K308",
        ),
        (
            "rpc:SocialSystemComponent_C.Client_FriendRequestSendStatus",
            "K308",
        ),
        (
            "rpc:SocialSystemComponent_C.Client_UpdateFriendList",
            "K308",
        ),
        ("tcp:0x27:chat_party_message", "K308"),
    ];
    let found: Vec<(&str, &str)> = expected
        .iter()
        .filter_map(|(record, _)| {
            never_sent()
                .iter()
                .find(|row| row.record == *record)
                .map(|row| (row.record, row.decision))
        })
        .collect();
    // Vacuum guard: every one of the eight rows is in the table, with its decision.
    assert_eq!(found, expected);
    // The cape of a player is sent (`ModularPlayerCharacter_C`); only the NPC's copy is not.
    assert!(
        !never_sent()
            .iter()
            .any(|row| row.record == "rpc:ModularPlayerCharacter_C.Client_ClanCapeSkinUpdate")
    );
}
