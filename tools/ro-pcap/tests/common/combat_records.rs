//! Synthetic zone TCP records of a monster kill, for the combat converter and the TCP walker
//! tests: the own character record, a spawn list, the records of a basic attack and of a skill.
//! Every value is invented for the tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

use ro_protocol::TcpMessage;
use ro_protocol::enums::{Eclanyetki, MagicOpcodeBluePrint, Nation, ReplicationType, UnitType};
use ro_protocol::tcp::{
    ActorSpawnFullList, ActorSpawnFullListEntries, ActorSpawnFullListEntriesCharacter,
    ActorSpawnFullListEntriesCharacterShortBody, ActorSpawnSelfCompact, ActorStateFlagBroadcast,
    ItemDurabilityUpdateSelf, NameMessageHp2, PartyMemberMpUpdate, PlayerAttackEvent,
    SkillCastPhaseBroadcast,
};
use ro_protocol::text::AnsiString;

/// The placeholder the converter gives the first attacker (`combat.rs`).
pub const FIRST_PLACEHOLDER: u64 = 0x5000_0000;

/// Invented identities of the synthetic capture.
pub const OWN_NAME: &str = "Zorblaxor";
pub const OWN_CHARACTER_ID: u32 = 123_456;
pub const OWN_ACTOR_ID: u64 = 97;
pub const CHICKEN: u64 = 505;
pub const BEAST: u64 = 777;
/// Another player of the zone.
pub const STRANGER_ACTOR_ID: u64 = 98;

pub fn enc(message: TcpMessage) -> Vec<u8> {
    let mut bytes = Vec::new();
    message.encode(&mut bytes).unwrap();
    bytes
}

pub fn text(s: &str) -> AnsiString {
    AnsiString::from_ascii(s).unwrap()
}

pub fn own_record() -> Vec<u8> {
    enc(TcpMessage::ActorSpawnSelfCompact(ActorSpawnSelfCompact {
        op_kind: 0,
        name: text(OWN_NAME),
        player_clan_id: 0,
        clan_authority: Eclanyetki::None,
        clan_name: text("_"),
        is_player_clan_leader: 0,
        is_player_vice_chief: 0,
        player_party_id: 0,
        is_player_party_leader: 0,
        session_idx: 7,
        personal_rank: 0,
        knights_rank: 0,
        player_rank: 0,
        from_previous_level: 0,
        start_time: 0,
        player_character_id: OWN_CHARACTER_ID,
        is_party_seeking: 0,
        player_clan_grade: 0,
        player_cape_skin_id: 0,
        player_king_title_id: 0,
        verify_rank: 0,
        clan_alliance_id: 0,
        is_clan_premium: 0,
    }))
}

pub fn monster(actor_id: u64, name: &str, level: u8, hp: u32) -> ActorSpawnFullListEntries {
    ActorSpawnFullListEntries {
        selector: 1,
        actor_id,
        character: ActorSpawnFullListEntriesCharacter {
            max_hp: hp,
            hp,
            mana: 120,
            max_mana: 120,
            nation: Nation::None,
            unit_type: UnitType::UnitMonster,
            full_body: None,
            short_body: Some(ActorSpawnFullListEntriesCharacterShortBody {
                player_name: text(name),
                level,
                box_drop_type: 0,
                ai_hp_turn: 0,
                max_hp: hp,
                hp,
                clan_id: u32::MAX,
            }),
        },
        inner_sub: 0,
        post_state_value: None,
        post_state_byte: None,
        actor_name: None,
    }
}

pub fn spawn_list() -> Vec<u8> {
    enc(TcpMessage::ActorSpawnFullList(ActorSpawnFullList {
        entries: vec![
            monster(CHICKEN, "Chicken", 4, 20),
            monster(504, "Chicken", 4, 20),
            monster(BEAST, "Beast", 38, 2226),
        ],
    }))
}

pub fn name_message(scope: u8, value: i32, name: &str, actor_id: u64, hp: u32) -> Vec<u8> {
    enc(TcpMessage::NameMessageHp2(NameMessageHp2 {
        scope,
        attached_value: value,
        name: text(name),
        event_flag: 0,
        actor_registry: 0,
        actor_id,
        hp,
    }))
}

pub fn attack(target: u64) -> Vec<u8> {
    enc(TcpMessage::PlayerAttackEvent(PlayerAttackEvent {
        attack_kind: 1,
        attacker_actor_id: OWN_ACTOR_ID,
        target_registry: ReplicationType::AiRep,
        target_actor_id: target,
        is_random: 0,
        is_unlock_value: 1,
    }))
}

pub fn skill_hit(target: u64) -> Vec<u8> {
    enc(TcpMessage::SkillCastPhaseBroadcast(
        SkillCastPhaseBroadcast {
            actor_type: ReplicationType::PlayerRep,
            phase: MagicOpcodeBluePrint::MagicCasting,
            caster_actor_id: OWN_ACTOR_ID,
            skill_id: 30_156_912,
            location_x: 0.0,
            location_y: 0.0,
            location_z: 0.0,
            has_secondary_target: 1,
            secondary_target_registry: Some(1),
            secondary_target_actor_id: Some(target),
        },
    ))
}

/// A movement state s2c 0x02/0x02 of the actor `actor_id` of kind `actor_kind` (1: a monster),
/// moving straight (sync flags 171).
pub fn movement_state(actor_kind: u8, actor_id: u64) -> Vec<u8> {
    enc(TcpMessage::PositionSmoothsyncBroadcast(
        ro_protocol::tcp::PositionSmoothsyncBroadcast {
            actor_kind,
            actor_id,
            smooth_sync_state: ro_protocol::tcp::PositionSmoothsyncBroadcastSmoothSyncState {
                sync_flags: 171,
                owner_timestamp: 799_358.25,
                world_time_seconds: 799_357.875,
                movement_mode: Some(ro_protocol::enums::EMovementMode::MoveWalking),
                position_x: Some(185_701.0),
                position_y: Some(12_430.5),
                position_z: Some(2055.25),
                yaw_byte: Some(41),
                velocity_x_byte: Some(140),
                velocity_y_byte: Some(128),
                velocity_z_byte: Some(128),
                angular_velocity_x: None,
                angular_velocity_y: None,
                angular_velocity_z: None,
            },
        },
    ))
}

/// The server's s2c 0x18 with `state_flag` 1, with the actor it is about.
pub fn actor_flag(actor_id: u64) -> Vec<u8> {
    enc(TcpMessage::ActorStateFlagBroadcast(
        ActorStateFlagBroadcast {
            state_flag: 1,
            actor_id,
        },
    ))
}

pub fn durability() -> Vec<u8> {
    enc(TcpMessage::ItemDurabilityUpdateSelf(
        ItemDurabilityUpdateSelf {
            slot_index: 6,
            durability: 11_990,
            slot_type: 2,
        },
    ))
}

pub fn own_mp() -> Vec<u8> {
    enc(TcpMessage::PartyMemberMpUpdate(PartyMemberMpUpdate {
        character_id: OWN_CHARACTER_ID,
        max_mp: 1914,
        mp: 1634,
        need_equip_repair: 0,
        need_weapon_repair: 0,
    }))
}

/// The c2s 0x06 that carries the target, which the catalog has no layout for: opcode, 0x01,
/// registry 1, u64 target.
pub fn client_0x06(target: u64) -> Vec<u8> {
    let mut bytes = vec![0x06, 0x01, 0x01];
    bytes.extend(target.to_le_bytes());
    bytes
}

/// The c2s 0x19 of cast mode 1 (targeted), 40 bytes.
pub fn targeted_cast(target: u64) -> Vec<u8> {
    let mut bytes = vec![0x19, 0x01, 0x01];
    bytes.extend(30_156_912_u32.to_le_bytes());
    bytes.extend(target.to_le_bytes());
    bytes.push(0x01);
    bytes.resize(40, 0);
    bytes
}
