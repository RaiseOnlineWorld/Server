//! The cases of the Phase 3 RPCs moved to another phase that keep their codec and its round trip.

use super::*;

/// The nine RPCs of Task 24's rows that Task 24 moved to phase 8 pending evidence (G-P3-72: no call
/// in either direction in the eleven UDP sessions of 2026-12-12), the three of Task 26's fix
/// round 1 (`TownForce`, `Client_TeleportBlockStatusRep`, and `HizliKalk`, which Phase 4 Task 23 took
/// back to phase 4: no call in the 2026-12-12
/// session, D6A or D6B), the one of its fix round 2 (`ClinetDeatNotice`, G-P3-97: never sent;
/// the 14 PvP death notices of D6A all used the native twin) and the three of Task 27's fix round
/// 1 (`ClinetSendPlayerLevel`, `SendMyInfo`, `SendSkillPoint`: no call in any capture; G-P3-100,
/// 101) and the six of Task 32 (`Server_UpdateForceAttackDamageGMEvent` and its answer,
/// `Server_ChangeDamageOverrideByClassToClass`, `SetTargetAttackRateDeffence`,
/// `SetTargetResistances`, `Server_GmGiveRewardEx`: the meaning that decides their effect is read
/// from a name only, or `iRewardType` is open, R-PROTO-1), and the fourteen the final review moved
/// pending evidence (K171 (5), `docs/phase-3/pending-rows.md`): the special box and the magic loot
/// (G-P3-122), `Client_UpdateSkillCooldownReduceOrAdd` (G-P3-87), the `NPC_C` multicasts (no call on a
/// captured monster channel; `AIFlyAtack` went back to phase 4 with Phase 4 Task 38c), `Client_ExchangeItemRunResult` (G-P3-123) and the three
/// saved-magic calls (G-P3-110). `MoveItemFailed` came with Phase 4 Task 23 (no
/// code of the build calls it); `TyLooatMagic` went back to phase 4 with Phase 4 Task 31
/// (its call is decoded end to end by `ro-game`'s `loot` test `magic.rs`), so it is not here. Their codecs stay and keep their round trip.
pub(super) fn moved_cases() -> Vec<Case> {
    vec![
        case!(
            social_system_component_c::ClientGmAddAttackDamageEventParams,
            [W::Send, W::Str("ab"), W::Send, W::Int(123_456, 32)]
        ),
        case!(
            social_system_component_c::ServerChangeDamageOverrideByClassToClassParams,
            [W::Bool(true)]
        ),
        case!(
            social_system_component_c::ServerGmGiveRewardExParams,
            [
                W::Send,
                W::Str("ab"),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(5_000_000_000, 64)
            ]
        ),
        case!(
            social_system_component_c::ServerUpdateForceAttackDamageGmEventParams,
            [W::Send, W::Str("ab"), W::Send, W::Int(123_456, 32)]
        ),
        case!(
            social_system_component_c::SetTargetAttackRateDeffenceParams,
            [
                W::Send,
                W::Obj(42),
                W::Send,
                W::F32(1.5),
                W::Send,
                W::F32(1.5),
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
            social_system_component_c::SetTargetResistancesParams,
            [
                W::Send,
                W::Obj(42),
                W::Send,
                W::F32(1.5),
                W::Send,
                W::F32(1.5),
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
        case!(character_helper_component_c::TownForceParams, []),
        case!(modular_player_character_c::MoveItemFailedParams, []),
        case!(
            modular_player_character_c::ClientTeleportBlockStatusRepParams,
            [W::Bool(true)]
        ),
        case!(
            modular_player_character_c::ClinetDeatNoticeParams,
            [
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
                W::Enum(1, 3, Some(5)),
                W::Send,
                W::Enum(1, 3, Some(5))
            ]
        ),
        case!(
            mmo_player_controller_c::ServerPlayerAnFxParams,
            [W::Send, W::Int(0x5A, 8), W::Send, W::Int(0x5A, 8)]
        ),
        case!(
            modular_player_character_c::ClientGetTargetPlayerParams,
            [W::Send, W::Int(123_456, 32)]
        ),
        case!(
            modular_player_character_c::MultiPlayMontageParams,
            [W::Send, W::Obj(42)]
        ),
        case!(
            modular_player_character_c::MultiCastRunMontageParams,
            [W::Send, W::Obj(42)]
        ),
        case!(
            modular_player_character_c::ServerRunMontageParams,
            [W::Send, W::Obj(42)]
        ),
        case!(
            social_system_component_c::ClientGetTargetAttackRateDeffenceParams,
            [
                W::Send,
                W::F32(1.5),
                W::Send,
                W::F32(1.5),
                W::Send,
                W::Int(123_456, 32),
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
            social_system_component_c::ClientGetTargetResistancesParams,
            [
                W::Send,
                W::F32(1.5),
                W::Send,
                W::F32(1.5),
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
            social_system_component_c::GetTargetAttackRateDeffenceParams,
            [W::Send, W::Obj(42)]
        ),
        case!(
            social_system_component_c::GetTargetResistancesParams,
            [W::Send, W::Obj(42)]
        ),
        case!(
            mmo_player_state_c::ClinetSendPlayerLevelParams,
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
            modular_player_character_c::SendMyInfoParams,
            [
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Str("ab"),
                W::Send,
                W::Str("ab"),
                W::Send,
                W::Int(123_456, 32)
            ]
        ),
        case!(
            modular_player_character_c::SendSkillPointParams,
            [
                W::Send,
                W::Int(1, 16),
                W::Int(0x5A, 8),
                W::Send,
                W::Int(0x5A, 8)
            ]
        ),
        case!(
            mmo_player_controller_c::ItemBoxRecParams,
            [W::Send, W::Obj(42), W::Send, W::Obj(42)]
        ),
        case!(
            modular_player_character_c::ClientUpdateSkillCooldownReduceOrAddParams,
            [W::Send, W::Int(123_456, 32), W::Send, W::Int(123_456, 32)]
        ),
        case!(
            modular_player_character_c::LootItemSpecialParams,
            [W::Send, W::Int(123_456, 32)]
        ),
        case!(
            modular_player_character_c::TryToLootBoxSpecialboxParams,
            [W::Send, W::Obj(42)]
        ),
        case!(
            npc_c::MultiCastAlanEmiterParams,
            [
                W::Send,
                W::Obj(42),
                W::Send,
                W::Int(1, 16),
                W::F64(1.0),
                W::F64(-2.5),
                W::F64(300.0)
            ]
        ),
        case!(
            npc_c::MultiCastAlanNiagraParams,
            [
                W::Send,
                W::Int(1, 16),
                W::F64(1.0),
                W::F64(-2.5),
                W::F64(300.0),
                W::Send,
                W::Obj(42)
            ]
        ),
        case!(npc_c::MultiPlayMontageParams, [W::Send, W::Obj(42)]),
        case!(npc_c::MultiPlaySoundParams, [W::Send, W::Obj(42)]),
        case!(
            social_system_component_c::ClientExchangeItemRunResultParams,
            [
                W::Send,
                W::Int(0x5A, 8),
                W::Send,
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Str("ab"),
                W::Int(123_456, 32),
                W::Int(0x5A, 8),
                W::Int(0x5A, 8),
                W::Int(0x5A, 8),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Int(0x5A, 8),
                W::Int(123_456, 32),
                W::Int(123_456, 32),
                W::Bool(true)
            ]
        ),
        case!(social_system_component_c::ReloadMagicClinetParams, []),
        case!(
            social_system_component_c::ServerRecastSavedMagicParams,
            [W::Send, W::Str("ab"), W::Send, W::Int(123_456, 32)]
        ),
        case!(
            social_system_component_c::ServerSocialCommandReloadMagicParams,
            [W::Send, W::Int(123_456, 32)]
        ),
    ]
}

/// The three bag rows the final review moved to their owning phase 4 pending evidence (K171 (5),
/// G-P3-41: the bag index mapping is open, and stacks split and merge only at the bank). Their
/// codecs stay and keep their round trip.
pub(super) fn moved_to_four_cases() -> Vec<Case> {
    vec![
        case!(
            modular_player_character_c::ClinetBagProcessParams,
            [
                W::Send,
                W::Enum(1, 3, Some(7)),
                W::Send,
                W::Int(123_456, 32),
                W::Send,
                W::Int(123_456, 32),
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
                W::Int(0x5A, 8)
            ]
        ),
        case!(
            modular_player_character_c::RobBagExpansionSlotsParams,
            [W::Send, W::Int(123_456, 32)]
        ),
        case!(
            modular_player_character_c::ServerBagProcessParams,
            [
                W::Send,
                W::Enum(1, 3, Some(7)),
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
    ]
}
