//! The cases of every Phase 3 RPC with a codec, in catalog order.

use super::*;

/// Every Phase 3 RPC with a codec, with a parameter block in which every parameter is sent. The
/// list follows the catalog (`catalog/udp/rpcs/*.toml`, `phase = 3`).
pub(super) fn cases() -> Vec<Case> {
    vec![
        case!(
            modular_player_character_c::AddDeleteItemLogCppParams,
            [
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Int(5_000_000_000, 64),
                W::Int(0x5A, 8),
                W::Send,
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Int(5_000_000_000, 64),
                W::Int(0x5A, 8),
                W::Send,
                W::Enum(1, 3, Some(5)),
                W::Send,
                W::Enum(1, 5, Some(17))
            ]
        ),
        case!(
            modular_player_character_c::AllPointChangeClinetParams,
            [
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(0x1234, 16),
                W::Send,
                W::Int(0x1234, 16),
                W::Send,
                W::Int(0x1234, 16),
                W::Send,
                W::Int(0x1234, 16),
                W::Send,
                W::Int(0x1234, 16)
            ]
        ),
        case!(
            modular_player_character_c::AllSkillPointChangeClinetParams,
            [W::Send, W::Int(0x5A, 8), W::Send, W::Int(0x5A, 8)]
        ),
        case!(
            modular_player_character_c::AllSkillPointPresetParams,
            [
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32)
            ]
        ),
        case!(
            modular_player_character_c::AllStatPointPresetParams,
            [
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32)
            ]
        ),
        case!(
            modular_player_character_c::BuyingErrorParams,
            [W::Send, W::Enum(112, 32, Some(123_456))]
        ),
        case!(
            modular_player_character_c::ChangeExpClinetParams,
            [W::Send, W::Int(5_000_000_000, 64)]
        ),
        case!(
            modular_player_character_c::ChangeGoldClinetSendParams,
            [
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(5_000_000_000, 64),
                W::Send,
                W::Int(5_000_000_000, 64)
            ]
        ),
        case!(
            modular_player_character_c::ChangePlayerClassParams,
            [W::Send, W::Int(0x5A, 8)]
        ),
        case!(
            modular_player_character_c::ChangePlayerLevelMulticastParams,
            [W::Send, W::Int(0x5A, 8), W::Send, W::Int(0x5A, 8)]
        ),
        case!(
            modular_player_character_c::ChangePlayerLvlClinetParams,
            [
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(5_000_000_000, 64),
                W::Send,
                W::Int(5_000_000_000, 64)
            ]
        ),
        case!(
            modular_player_character_c::ChangePlayerLvlMultiCastParams,
            []
        ),
        case!(
            modular_player_character_c::ClassChangeClinetParams,
            [W::Send, W::Enum(101, 8, Some(0))]
        ),
        case!(
            modular_player_character_c::ClientReceiveLootParams,
            [
                W::Send,
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Int(5_000_000_000, 64),
                W::Int(0x5A, 8),
                W::Bool(true)
            ]
        ),
        case!(
            modular_player_character_c::ClientGateTeleportCostErrorParams,
            [W::Send, W::Int(123_456, 32)]
        ),
        case!(
            modular_player_character_c::ClientSkillPointPresetResultParams,
            [
                W::Bool(true),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8)
            ]
        ),
        case!(
            modular_player_character_c::ClinetNativeDeatNoticeParams,
            [
                W::Send,
                W::Enum(1, 3, Some(5)),
                W::Send,
                W::Str("ab"),
                W::Send,
                W::Str("ab"),
                W::Send,
                W::F64(1.0),
                W::F64(-2.5),
                W::F64(300.0),
                W::Send,
                W::Enum(1, 3, Some(5)),
                W::Send,
                W::Enum(1, 3, Some(5))
            ]
        ),
        case!(
            modular_player_character_c::ClinetRegenePlayerWaitParams,
            [W::Send, W::Str("ab"), W::Send, W::Int(123_456, 32)]
        ),
        case!(
            modular_player_character_c::DeathNotifyParams,
            [W::Send, W::Int(123_456, 32)]
        ),
        case!(
            modular_player_character_c::DestroyInventoryStackParams,
            [W::Send, W::Int(123_456, 32)]
        ),
        case!(
            modular_player_character_c::DestroyInventoryStackClinetParams,
            [W::Bool(true), W::Send, W::Int(123_456, 32)]
        ),
        case!(
            modular_player_character_c::DropItemSuccesParams,
            [W::Send, W::Int(123_456, 32)]
        ),
        case!(
            modular_player_character_c::EquipItemRepairParams,
            [W::Send, W::Enum(1, 8, Some(40)), W::Send, W::Obj(42)]
        ),
        case!(
            modular_player_character_c::GmMonsterSpawnParams,
            [
                W::Send,
                W::Str("ab"),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::F64(2.25),
                W::Bool(true),
                W::Send,
                W::F64(2.25),
                W::Send,
                W::F64(2.25),
                W::Send,
                W::F64(2.25),
                W::Send,
                W::F64(2.25)
            ]
        ),
        case!(
            modular_player_character_c::InventoryFullErrorParams,
            [W::Send, W::Str("ab")]
        ),
        case!(
            modular_player_character_c::InventoryRepairParams,
            [W::Send, W::Int(123_456, 32), W::Send, W::Obj(42)]
        ),
        case!(modular_player_character_c::InventorySortServerParams, []),
        case!(modular_player_character_c::InventoryYenileServerParams, []),
        case!(
            modular_player_character_c::LootItemParams,
            [W::Send, W::Int(123_456, 32)]
        ),
        case!(modular_player_character_c::NpcMesafeErrorParams, []),
        Case {
            class: modular_player_character_c::OpenLootContainerParams::CLASS,
            name: modular_player_character_c::OpenLootContainerParams::NAME,
            spec: open_loot_spec(false),
            roundtrip: |r| {
                let value = modular_player_character_c::OpenLootContainerParams::decode(r)?;
                let mut w = BitWriter::new();
                value.encode(&mut w).expect("a decoded value encodes");
                Ok(w)
            },
        },
        case!(
            modular_player_character_c::PointChangeClinetParams,
            [
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8)
            ]
        ),
        case!(
            modular_player_character_c::PointChangeServerParams,
            [W::Send, W::Int(0x5A, 8)]
        ),
        case!(modular_player_character_c::RegeneServerParams, []),
        case!(modular_player_character_c::RespawnClientParams, []),
        case!(
            modular_player_character_c::SellingErrorParams,
            [W::Send, W::Enum(11, 32, Some(123_456))]
        ),
        case!(
            modular_player_character_c::SendClinetLoyaltyChangeParams,
            [
                W::Send,
                W::Int(5_000_000_000, 64),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32)
            ]
        ),
        case!(
            modular_player_character_c::SendServerShopBuyingParams,
            [
                W::Send,
                W::Int(1, 16),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Send,
                W::Obj(42)
            ]
        ),
        case!(
            modular_player_character_c::SendServerShopSellingParams,
            [
                W::Send,
                W::Int(1, 16),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Send,
                W::Obj(42)
            ]
        ),
        case!(
            modular_player_character_c::ServerRegeneSkillIsOkeyParams,
            [W::Bool(true)]
        ),
        case!(
            modular_player_character_c::ServerClientReviveReadyParams,
            []
        ),
        case!(
            modular_player_character_c::ServerSetDisableXpGainParams,
            [W::Bool(true)]
        ),
        case!(
            modular_player_character_c::ServerSetDisabledSkillUsageParams,
            [W::Send, W::Enum(1, 3, Some(5)), W::Bool(true)]
        ),
        case!(
            modular_player_character_c::SkillPointChangeClinetParams,
            [
                W::Bool(true),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8)
            ]
        ),
        case!(
            modular_player_character_c::SkillPointChangeServerParams,
            [W::Send, W::Int(0x5A, 8)]
        ),
        case!(
            modular_player_character_c::SpawnMonsterMessageParams,
            [
                W::Send,
                W::Str("ab"),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::F64(2.25),
                W::Bool(true)
            ]
        ),
        case!(
            modular_player_character_c::TryToLootBoxParams,
            [W::Send, W::Obj(42)]
        ),
        case!(
            modular_player_character_c::UpdateExpClinetParams,
            [W::Send, W::Int(5_000_000_000, 64)]
        ),
        case!(
            modular_player_character_c::UpdateInventoryParams,
            [
                W::Send,
                W::Int(1, 16),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Int(5_000_000_000, 64),
                W::Int(0x5A, 8)
            ]
        ),
        case!(
            modular_player_character_c::UpdateInventoryNativeGiveItemParams,
            [
                W::Send,
                W::Int(1, 16),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Int(5_000_000_000, 64),
                W::Int(0x5A, 8),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32)
            ]
        ),
        case!(
            modular_player_character_c::UpdateInventoryNativeRobItemClinetParams,
            [
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Bool(true)
            ]
        ),
        case!(
            modular_player_character_c::UpdateSortInventoryParams,
            [
                W::Send,
                W::Int(1, 16),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Int(5_000_000_000, 64),
                W::Int(0x5A, 8)
            ]
        ),
        case!(
            modular_player_character_c::UseItemErrorParams,
            [W::Bool(true)]
        ),
        case!(npc_c::DeathNotifyParams, [W::Send, W::Int(123_456, 32)]),
        case!(
            social_system_component_c::ClientClearInventoryUserParams,
            [W::Send, W::Obj(42)]
        ),
        case!(
            social_system_component_c::ClientCommandNpcKillParams,
            [W::Send, W::Str("ab")]
        ),
        case!(
            social_system_component_c::ClientGmForceDamageEventParams,
            [W::Send, W::Str("ab"), W::Send, W::Int(123_456, 32)]
        ),
        case!(
            social_system_component_c::ClientGetFreeShopParams,
            [W::Bool(true)]
        ),
        case!(
            social_system_component_c::ClientOutputInventoryDetailsParams,
            [
                W::Send,
                W::Str("ab"),
                W::Send,
                W::Int(1, 16),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Int(5_000_000_000, 64),
                W::Int(0x5A, 8),
                W::Send,
                W::Int(1, 16),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Int(5_000_000_000, 64),
                W::Int(0x5A, 8),
                W::Send,
                W::Str("ab")
            ]
        ),
        case!(
            social_system_component_c::ClientReceiveSystemMessageParams,
            [W::Send, W::Enum(1, 4, Some(11)), W::Send, W::Str("ab")]
        ),
        case!(
            social_system_component_c::ServerClearMyInventoryRequestParams,
            []
        ),
        case!(
            social_system_component_c::ServerExchangeItemRunParams,
            [
                W::Send,
                W::Obj(42),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(0x5A, 8)
            ]
        ),
        case!(social_system_component_c::ServerGetFreeShopParams, []),
        case!(
            social_system_component_c::ServerGmChangeClassParams,
            [W::Send, W::Str("ab"), W::Send, W::Int(123_456, 32)]
        ),
        case!(
            social_system_component_c::ServerGmChangeLevelParams,
            [
                W::Send,
                W::Str("ab"),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8)
            ]
        ),
        case!(
            social_system_component_c::ServerGmChangeNationParams,
            [W::Send, W::Str("ab"), W::Send, W::Enum(1, 3, Some(5))]
        ),
        case!(
            social_system_component_c::ServerGmChangeRaceParams,
            [W::Send, W::Str("ab"), W::Send, W::Int(123_456, 32)]
        ),
        case!(
            social_system_component_c::ServerGmGetUserInventoryParams,
            [W::Send, W::Str("ab")]
        ),
        case!(
            social_system_component_c::ServerGmGiveRewardItemParams,
            [
                W::Send,
                W::Str("ab"),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Bool(true),
                W::Bool(true),
                W::Enum(1, 6, Some(45)),
                W::Int(123_456, 32),
                W::Enum(1, 3, None),
                W::Enum(1, 2, None),
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32)
            ]
        ),
        case!(
            social_system_component_c::ServerGmKillNpcParams,
            [W::Send, W::Obj(42), W::Bool(true), W::Bool(true)]
        ),
        case!(
            social_system_component_c::ServerGmKillPlayerParams,
            [W::Send, W::Str("ab")]
        ),
        case!(
            social_system_component_c::ServerGmResetPlayerStatSkillParams,
            [W::Send, W::Str("ab"), W::Bool(true)]
        ),
        case!(
            social_system_component_c::ServerGmSpawnMonsterParams,
            [
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::F32(1.5),
                W::Bool(true),
                W::Send,
                W::F32(1.5),
                W::Send,
                W::F32(1.5),
                W::Send,
                W::F32(1.5),
                W::Send,
                W::F32(1.5)
            ]
        ),
        case!(
            social_system_component_c::ServerSocialCommandResetPointsParams,
            [W::Bool(true), W::Bool(true)]
        ),
        case!(
            social_system_component_c::ServerTestShopGiveRewardItemParams,
            [W::Send, W::Int(123_456, 32), W::Send, W::Int(123_456, 32)]
        ),
        case!(
            social_system_component_c::ServerUpdateForceDamageGmEventParams,
            [W::Send, W::Str("ab"), W::Send, W::Int(123_456, 32)]
        ),
        case!(
            social_system_component_c::ServerCommandNpckillParams,
            [W::Send, W::Obj(42)]
        ),
    ]
}
