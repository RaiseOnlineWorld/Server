//! Every Phase 3 GM panel call and the spawn command, written as the client writes them.

use super::*;

/// Every Phase 3 GM RPC of the panel with test values (`target` the object of a kill), and the
/// pawn's `GMMonsterSpawn`.
pub(super) fn every_phase3_call(target: ObjectRef, player: &str) -> (Vec<BitWriter>, BitWriter) {
    let panel = vec![
        call(
            &social::ServerGmSpawnMonsterParams {
                proto_id: Some(world::MONSTER.0),
                count: Some(2),
                radius: Some(100.0),
                is_map_monster: false,
                box_death_time: None,
                monster_respawn_time: None,
                monster_respawn_time_max: None,
                slot_radius: None,
            },
            component(),
        ),
        call(
            &social::ServerGmKillNpcParams {
                p_target: Some(target.clone()),
                force_kill: true,
                all_ssid: false,
            },
            component(),
        ),
        call(
            &social::ServerCommandNpckillParams {
                target: Some(target.clone()),
            },
            component(),
        ),
        call(
            &social::ServerGmKillPlayerParams {
                str_player_name: name(player),
            },
            component(),
        ),
        call(
            &social::ServerGmChangeLevelParams {
                str_player_name: name(player),
                new_level: Some(10),
                new_awake_level: Some(0),
            },
            component(),
        ),
        call(
            &social::ServerGmChangeClassParams {
                str_player_name: name(player),
                class_index: Some(110),
            },
            component(),
        ),
        call(
            &social::ServerGmChangeNationParams {
                str_player_name: name(player),
                new_nation: Some(Nation::Elmorad),
            },
            component(),
        ),
        call(
            &social::ServerGmChangeRaceParams {
                str_player_name: name(player),
                race_index: Some(1),
            },
            component(),
        ),
        call(
            &social::ServerGmResetPlayerStatSkillParams {
                str_player_name: name(player),
                b_is_stat: true,
            },
            component(),
        ),
        call(
            &social::ServerUpdateForceDamageGmEventParams {
                target_user_name: name(player),
                n_damage: Some(100),
            },
            component(),
        ),
        call(
            &social::ServerGmGiveRewardItemParams {
                str_player_name: name(player),
                item_id: Some(POTION.0),
                i_reward_count: Some(5),
                rune_slot_data: Some(no_runes()),
                i_reward_duration: None,
                expiration_time: None,
                rental_time: None,
                item_flag: None,
            },
            component(),
        ),
        call(
            &social::ServerGmGetUserInventoryParams {
                str_player_name: name(player),
            },
            component(),
        ),
        // A row whose meaning is open (`iRewardType`), the added attack and the values of one target
        // (Phase 8 Task 22c), the class damage switch: all GM calls.
        call(
            &social::ServerGmGiveRewardExParams {
                str_player_name: name(player),
                i_reward_type: Some(1),
                i_reward_count: Some(100),
            },
            component(),
        ),
        call(
            &social::ServerUpdateForceAttackDamageGmEventParams {
                target_user_name: name(player),
                n_add_attack_damage: Some(10),
            },
            component(),
        ),
        call(
            &social::ServerChangeDamageOverrideByClassToClassParams { b_value: true },
            component(),
        ),
        call(
            &social::SetTargetResistancesParams {
                p_target: Some(target.clone()),
                s_fire_r: Some(1.0),
                s_cold_r: Some(1.0),
                s_light_r: Some(1.0),
                s_magic_r: Some(1.0),
                s_disease_r: Some(1.0),
                s_poison_r: Some(1.0),
            },
            component(),
        ),
        call(
            &social::GetTargetAttackRateDeffenceParams {
                p_target: Some(target.clone()),
            },
            component(),
        ),
        call(
            &social::SetTargetAttackRateDeffenceParams {
                p_target: Some(target.clone()),
                f_hit_rate: Some(2.5),
                f_evade_rate: Some(3.5),
                s_damage: Some(70),
                s_ac: Some(20),
                i_hp_point: Some(900),
                by_family: Some(4),
                by_rank: Some(2),
            },
            component(),
        ),
        call(
            &social::GetTargetResistancesParams {
                p_target: Some(target.clone()),
            },
            component(),
        ),
    ];
    let spawn = call(
        &pawn::GmMonsterSpawnParams {
            gm_name: name(player),
            proto_id: Some(world::MONSTER.0),
            count: Some(2),
            radius: Some(100.0),
            is_map_monster: true,
            box_death_time: None,
            monster_respawn_time: None,
            max_monster_respawn_time: None,
            slot_radiou: None,
        },
        &udp::MODULAR_PLAYER_CHARACTER_C,
    );
    (panel, spawn)
}
