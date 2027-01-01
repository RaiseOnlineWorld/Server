//! The decoding of the GM RPCs Phase 3 serves (plan Task 32; [`super::rpc`] holds the call type,
//! the authority gate's list and Phase 2's decoding): the panel's monster, character, item and
//! inventory calls on `SocialSystemComponent_C` and the pawn's `GMMonsterSpawn`. A parameter whose
//! meaning rests on its name only and that no served behaviour needs is read (every bit of the
//! payload must be) and not used (R-PROTO-1); its bounds are [`GmCall::check`]'s.

use super::not_offered::NotOffered;
use super::rpc::{GmCall, GmDecodeError, params, text};
use ro_net_ue::Bits;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as ssc;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, FString};

/// The pawn's GM RPC `name` (`GMMonsterSpawn`, `TestRandomizeQuestPool`, `RobBagExpansionSlots`) from its parameter bits; `Ok(None)` for any other
/// pawn RPC. Its `GMName` is the client's own and is not read; the other parameters are taken as
/// sent, their bounds are [`GmCall::check`]'s.
///
/// # Errors
/// The parameters do not decode.
pub fn decode_pawn_gm_call(name: &str, payload: &Bits) -> Result<Option<GmCall>, DecodeError> {
    if let Some(which) =
        NotOffered::decode(pawn::TestRandomizeQuestPoolParams::CLASS, name, payload)?
    {
        return Ok(Some(GmCall::NotOffered(which)));
    }
    if name == pawn::RobBagExpansionSlotsParams::NAME {
        let p = params::<pawn::RobBagExpansionSlotsParams>(payload)?;
        return Ok(Some(GmCall::BagExpansion {
            index: p.i_bag_index.unwrap_or(0),
        }));
    }
    if name != pawn::GmMonsterSpawnParams::NAME {
        return Ok(None);
    }
    let p = params::<pawn::GmMonsterSpawnParams>(payload)?;
    Ok(Some(GmCall::SpawnMonster {
        npc: p.proto_id.unwrap_or(0),
        count: p.count.unwrap_or(0),
        radius_cm: p.radius.unwrap_or(0.0),
        echo: Some(p.is_map_monster),
    }))
}

/// The Phase 3 calls of the panel (Task 32); `Ok(None)` for any other name. An absent number is 0.
pub(super) fn decode_phase3(name: &str, payload: &Bits) -> Result<Option<GmCall>, GmDecodeError> {
    let player = |value: Option<&FString>| text(value, "strPlayerName");
    let call = match name {
        ssc::ServerGmSpawnMonsterParams::NAME => {
            let p = params::<ssc::ServerGmSpawnMonsterParams>(payload)?;
            GmCall::SpawnMonster {
                npc: p.proto_id.unwrap_or(0),
                count: p.count.unwrap_or(0),
                radius_cm: f64::from(p.radius.unwrap_or(0.0)),
                echo: None,
            }
        }
        ssc::ServerGmKillNpcParams::NAME => {
            let p = params::<ssc::ServerGmKillNpcParams>(payload)?;
            GmCall::KillTarget {
                target: object(p.p_target),
                all: p.all_ssid,
            }
        }
        ssc::ServerCommandNpckillParams::NAME => GmCall::CommandNpcKill {
            target: object(params::<ssc::ServerCommandNpckillParams>(payload)?.target),
        },
        ssc::ServerGmKillPlayerParams::NAME => {
            let p = params::<ssc::ServerGmKillPlayerParams>(payload)?;
            GmCall::KillPlayer {
                name: player(p.str_player_name.as_ref())?,
            }
        }
        ssc::ServerGmChangeLevelParams::NAME => {
            let p = params::<ssc::ServerGmChangeLevelParams>(payload)?;
            GmCall::ChangeLevel {
                name: player(p.str_player_name.as_ref())?,
                level: p.new_level.unwrap_or(0),
            }
        }
        ssc::ServerGmChangeClassParams::NAME => {
            let p = params::<ssc::ServerGmChangeClassParams>(payload)?;
            GmCall::ChangeClass {
                name: player(p.str_player_name.as_ref())?,
                class: p.class_index.unwrap_or(0),
            }
        }
        ssc::ServerGmChangeNationParams::NAME => {
            let p = params::<ssc::ServerGmChangeNationParams>(payload)?;
            GmCall::ChangeNation {
                name: player(p.str_player_name.as_ref())?,
                // An absent nation is the engine's default, 0 = `Nation::ALL`, which no character can
                // belong to: refused, not read as a nation.
                nation: p.new_nation.ok_or(GmDecodeError::Value("NewNation"))?,
            }
        }
        ssc::ServerGmChangeRaceParams::NAME => {
            let p = params::<ssc::ServerGmChangeRaceParams>(payload)?;
            GmCall::ChangeRace {
                name: player(p.str_player_name.as_ref())?,
                race: p.race_index.unwrap_or(0),
            }
        }
        ssc::ServerGmResetPlayerStatSkillParams::NAME => {
            let p = params::<ssc::ServerGmResetPlayerStatSkillParams>(payload)?;
            GmCall::ResetStatSkill {
                name: player(p.str_player_name.as_ref())?,
                stats: p.b_is_stat,
            }
        }
        ssc::ServerUpdateForceDamageGmEventParams::NAME => {
            let p = params::<ssc::ServerUpdateForceDamageGmEventParams>(payload)?;
            GmCall::ForceDamage {
                name: text(p.target_user_name.as_ref(), "TargetUserName")?,
                damage: p.n_damage.unwrap_or(0),
            }
        }
        ssc::ServerUpdateForceAttackDamageGmEventParams::NAME => {
            let p = params::<ssc::ServerUpdateForceAttackDamageGmEventParams>(payload)?;
            GmCall::AddAttackDamage {
                name: text(p.target_user_name.as_ref(), "TargetUserName")?,
                damage: p.n_add_attack_damage.unwrap_or(0),
            }
        }
        ssc::ServerGmGiveRewardItemParams::NAME => {
            let p = params::<ssc::ServerGmGiveRewardItemParams>(payload)?;
            let plain = p.rune_slot_data.as_ref().is_none_or(|runes| {
                *runes == crate::item::wire::slot_info(&Default::default()).ruin
            }) && [
                p.i_reward_duration,
                p.expiration_time,
                p.rental_time,
                p.item_flag,
            ]
            .iter()
            .all(|v| v.unwrap_or(0) == 0);
            GmCall::GiveItem {
                name: player(p.str_player_name.as_ref())?,
                item: p.item_id.unwrap_or(0),
                count: p.i_reward_count.unwrap_or(0),
                plain,
            }
        }
        // P11-024: the kind and the amount are checked by `GmCall::check` (an absent one is 0, refused).
        ssc::ServerGmGiveRewardExParams::NAME => {
            let p = params::<ssc::ServerGmGiveRewardExParams>(payload)?;
            GmCall::GiveReward {
                name: player(p.str_player_name.as_ref())?,
                kind: p.i_reward_type.unwrap_or(0),
                amount: p.i_reward_count.unwrap_or(0),
            }
        }
        ssc::ServerGmGetUserInventoryParams::NAME => {
            let p = params::<ssc::ServerGmGetUserInventoryParams>(payload)?;
            GmCall::GetUserInventory {
                name: player(p.str_player_name.as_ref())?,
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(call))
}

/// An object parameter as sent; an absent one names nothing (NetGUID 0).
fn object(value: Option<ObjectRef>) -> ObjectRef {
    value.unwrap_or_else(|| ObjectRef::new(0))
}
