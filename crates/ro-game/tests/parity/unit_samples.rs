//! The sample readers (`support/samples.rs`, `support/recorded.rs`) on synthetic fixtures (Task 34
//! fix round 1): a sit is split at its stand-up, its HP and MP records each kept on their own (I-1);
//! the hits taken are the recording priest's, found by its placeholder actor (I-2).

use ro_pcap::{Fixture, PLACEHOLDER_ACTOR_BASE};
use ro_protocol::TcpMessage;
use ro_protocol::enums::ReplicationType;
use ro_protocol::tcp::{
    ActorStateFlag00, ActorStateFlagBroadcast, ItemDurabilityUpdateSelf, NameMessageHp2,
    PartyMemberHpUpdate, PartyMemberMpUpdate, PlayerAttackEvent, SitDownRequest,
};
use ro_protocol::text::AnsiString;
use serde_json::json;

use crate::recorded::{self, ARMOUR_SLOTS, PriestHp};
use crate::samples::{self, Vital};

/// The placeholder actor of the sitter (the recording priest).
const SITTER: u64 = PLACEHOLDER_ACTOR_BASE;
/// Another player's placeholder actor.
const OTHER: u64 = PLACEHOLDER_ACTOR_BASE + 1;
/// The monster's actor id (kept by the converter).
const MONSTER: u64 = 0x0000_1234;

/// A fixture of one sit or fight `S1` holding `records` (direction, frame, message) in order.
fn fixture(records: &[(&str, u64, TcpMessage)]) -> Fixture {
    Fixture {
        records: records
            .iter()
            .map(|(dir, frame, msg)| {
                let mut bytes = Vec::new();
                msg.encode(&mut bytes).unwrap();
                json!({
                    "kill": "S1",
                    "dir": dir,
                    "payload_hex": hex::encode(bytes),
                    "source_ref": format!("synthetic#{frame}"),
                })
            })
            .collect(),
        min_samples: 1,
    }
}

fn hp(hp: u32) -> TcpMessage {
    TcpMessage::PartyMemberHpUpdate(PartyMemberHpUpdate {
        character_id: 7,
        max_hp: 4154,
        hp,
    })
}

fn mp(mp: u32) -> TcpMessage {
    TcpMessage::PartyMemberMpUpdate(PartyMemberMpUpdate {
        character_id: 7,
        max_mp: 3336,
        mp,
        need_equip_repair: 0,
        need_weapon_repair: 0,
    })
}

fn echo(actor_id: u64, state_flag: u8) -> TcpMessage {
    TcpMessage::ActorStateFlagBroadcast(ActorStateFlagBroadcast {
        state_flag,
        actor_id,
    })
}

fn vital(frame: u64, value: i32, maximum: i32) -> Vital {
    Vital {
        frame,
        value,
        maximum,
    }
}

#[test]
fn a_sit_is_split_at_its_stand_up_and_keeps_hp_and_mp_apart() {
    let fx = fixture(&[
        ("c2s", 10, TcpMessage::SitDownRequest(SitDownRequest {})),
        ("s2c", 11, echo(SITTER, 2)),
        ("s2c", 20, hp(2000)),
        ("s2c", 21, mp(1000)),
        // An MP tick without an HP tick (HP at its maximum is not sent).
        ("s2c", 31, mp(1153)),
        ("s2c", 40, hp(2309)),
        // Another player's flag changes nothing.
        ("s2c", 40, echo(OTHER, 0)),
        ("s2c", 41, mp(1306)),
        // The stand-up: the client's next 0x18 and the sitter's echo leaving the sit flag.
        ("c2s", 50, TcpMessage::ActorStateFlag00(ActorStateFlag00 {})),
        ("s2c", 51, echo(SITTER, 0)),
        ("s2c", 60, mp(1348)),
        ("s2c", 70, mp(1390)),
    ]);
    let sits = samples::sits(&fx);
    assert_eq!(sits.len(), 1);
    let sit = &sits[0];
    assert!(sit.sat && sit.stood_up);
    assert_eq!(sit.sitter, Some(SITTER));
    assert_eq!(sit.hp, vec![vital(20, 2000, 4154), vital(40, 2309, 4154)]);
    assert_eq!(
        sit.mp,
        vec![
            vital(21, 1000, 3336),
            vital(31, 1153, 3336),
            vital(41, 1306, 3336)
        ]
    );
    assert!(sit.standing_hp.is_empty());
    assert_eq!(
        sit.standing_mp,
        vec![vital(60, 1348, 3336), vital(70, 1390, 3336)]
    );
}

/// Each record of a stand-up ends the sitting on its own: the client's next 0x18 (its echo may
/// come in a later frame, or after the next tick) and the sitter's echo (a capture may start after
/// the client's record).
#[test]
fn either_record_of_a_stand_up_ends_the_sitting() {
    let head = [
        ("c2s", 10, TcpMessage::SitDownRequest(SitDownRequest {})),
        ("s2c", 11, echo(SITTER, 2)),
        ("s2c", 20, mp(1000)),
    ];
    for stand_up in [
        ("c2s", 50, TcpMessage::ActorStateFlag00(ActorStateFlag00 {})),
        ("s2c", 51, echo(SITTER, 0)),
    ] {
        let mut records = head.to_vec();
        records.push(stand_up.clone());
        records.push(("s2c", 60, mp(1042)));
        let sit = &samples::sits(&fixture(&records))[0];
        assert!(sit.stood_up, "{:?}", stand_up.2);
        assert_eq!(sit.mp, vec![vital(20, 1000, 3336)]);
        assert_eq!(sit.standing_mp, vec![vital(60, 1042, 3336)]);
    }
}

#[test]
fn a_sit_without_a_stand_up_stays_sitting() {
    // The sit of 2026-12-12 ended with a town return: no record leaves the sit flag.
    let fx = fixture(&[
        ("c2s", 10, TcpMessage::SitDownRequest(SitDownRequest {})),
        ("s2c", 11, echo(SITTER, 2)),
        ("s2c", 20, hp(2000)),
        ("s2c", 21, mp(1000)),
    ]);
    let sit = &samples::sits(&fx)[0];
    assert!(sit.sat && !sit.stood_up);
    assert_eq!((sit.hp.len(), sit.mp.len()), (1, 1));
    // The recorded sit: 5 HP and 5 MP records, no stand-up.
    let recorded = samples::fixture("official", "combat-sit", "Task 29");
    let sit = &samples::sits(&recorded)[0];
    assert!(sit.sat && !sit.stood_up && sit.sitter.is_some());
    assert_eq!((sit.hp.len(), sit.mp.len()), (5, 5));
}

/// An s2c 0x15/0x02 about `actor`: HP `hp` after a change of `change`.
fn hp_record(actor: u64, change: i32, hp: u32) -> TcpMessage {
    TcpMessage::NameMessageHp2(NameMessageHp2 {
        scope: 1,
        attached_value: change,
        name: AnsiString::from_ascii("Nxxxx").unwrap(),
        event_flag: 0,
        actor_registry: 0,
        actor_id: actor,
        hp,
    })
}

/// The armour wear of a melee hit taken (s2c 0x34 on a worn armour slot).
fn wear() -> TcpMessage {
    TcpMessage::ItemDurabilityUpdateSelf(ItemDurabilityUpdateSelf {
        slot_index: ARMOUR_SLOTS[1],
        durability: 9000,
        slot_type: 0,
    })
}

/// An attack record (s2c 0x06) of `attacker` on `target`.
fn attack(attacker: u64, target: u64, target_registry: ReplicationType) -> TcpMessage {
    TcpMessage::PlayerAttackEvent(PlayerAttackEvent {
        attack_kind: 1,
        attacker_actor_id: attacker,
        target_registry,
        target_actor_id: target,
        is_random: 0,
        is_unlock_value: 0,
    })
}

#[test]
fn hits_taken_are_the_placeholder_priests_melee_losses() {
    let fx = fixture(&[
        // A monster's attack record comes first: its kept actor id is no placeholder.
        (
            "s2c",
            5,
            attack(MONSTER, SITTER, ReplicationType::PlayerRep),
        ),
        ("s2c", 10, hp_record(MONSTER, -500, 15_000)),
        ("s2c", 10, attack(SITTER, MONSTER, ReplicationType::AiRep)),
        // A melee hit on the priest: its armour wears in the same frame.
        ("s2c", 20, hp_record(SITTER, -120, 4034)),
        ("s2c", 20, wear()),
        // Another player's hit with a wear in its frame is not the priest's.
        ("s2c", 30, hp_record(OTHER, -90, 3000)),
        ("s2c", 30, wear()),
        // A damage-over-time tick wears nothing; a heal.
        ("s2c", 40, hp_record(SITTER, -40, 3994)),
        ("s2c", 50, hp_record(SITTER, 200, 4154)),
    ]);
    let kill = &samples::combat_kills(&fx)[0].1;
    assert_eq!(recorded::placeholder(kill), Some(SITTER));
    let record = |frame, change, hp_after, melee| PriestHp {
        kill: "S1".to_owned(),
        frame,
        change,
        hp_after,
        melee,
    };
    assert_eq!(
        recorded::priest_hp(&fx),
        vec![
            record(20, -120, 4034, true),
            record(40, -40, 3994, false),
            record(50, 200, 4154, false)
        ]
    );
    assert_eq!(recorded::taken(&fx), vec![120]);
}
