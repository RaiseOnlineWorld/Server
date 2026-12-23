//! The combat records against the captures (plan Phase 3 Task 24, golden): the kills of the earlier
//! official captures that Task 15a converted (`tests/golden/2026-12-04/phase3/existing/combat-*.jsonl`,
//! `observation-offline.md` §1.3, §1.6).
//!
//! - **The records of a lethal basic hit** are written by our writers byte for byte: s2c 0x15/0x02
//!   about the monster (`combat::records::hp_record`) and s2c 0x06 (`records::attack_event`; its
//!   `is_random` is the band guess, so the captured value picks the band).
//! - **The kill follows the request without a flag record:** in every basic kill the c2s 0x06 names
//!   the kill's monster and comes first; the server's hit records answer it whether or not the
//!   client's c2s 0x18/0x01 lies between (it does in some kills, after the durability record).
//! - **The lethal hits are lower bounds only** (P-LB, §1.4): P57's minimum landed damage on a 20-HP
//!   Chicken is at least 20 for every defence up to 1000.
//!
//! The sample counts are written first (R-TEST-3).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use std::path::Path;
use std::time::Instant;

use ro_game::combat::damage::get_damage;
use ro_game::combat::hit_roll::HitBand;
use ro_game::combat::records::{HpSubject, attack_event, hp_record};
use ro_game::combat::stats::{CombatFields, WornItem, WornRow};
use ro_game::combat::{CombatSettings, HitBand as Band};
use ro_game::random_stream::{FRandomStream, UnitStreams};
use ro_game::unit::ActorId;
use ro_pcap::load_fixture_from;
use ro_protocol::enums::{ReplicationType, UnitType};
use ro_protocol::{Dir, TcpMessage, decode_tcp};

fn golden_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3")
}

/// One record of a kill.
struct Rec {
    kill: String,
    dir: Dir,
    role: String,
    bytes: Vec<u8>,
}

fn records() -> Vec<Rec> {
    let mut out = Vec::new();
    for tag in ["combat-d6b", "combat-s3"] {
        let fx = load_fixture_from(&golden_root(), "existing", tag).unwrap();
        for r in &fx.records {
            out.push(Rec {
                kill: r["kill"].as_str().unwrap().to_owned(),
                dir: if r["dir"] == "c2s" {
                    Dir::C2S
                } else {
                    Dir::S2C
                },
                role: r["role"].as_str().unwrap().to_owned(),
                bytes: hex::decode(r["payload_hex"].as_str().unwrap()).unwrap(),
            });
        }
    }
    out
}

/// The kills with a basic attack (K1 – K11): the records of each, in capture order.
fn basic_kills() -> Vec<(String, Vec<Rec>)> {
    let mut kills: Vec<(String, Vec<Rec>)> = Vec::new();
    for rec in records() {
        match kills.iter_mut().find(|(k, _)| *k == rec.kill) {
            Some((_, list)) => list.push(rec),
            None => kills.push((rec.kill.clone(), vec![rec])),
        }
    }
    kills.retain(|(_, list)| {
        list.iter()
            .any(|r| r.dir == Dir::C2S && r.bytes.first() == Some(&0x06))
    });
    kills
}

// covers: tcp:0x15:name_message_hp_2
// covers: tcp:0x06:player_attack_event
#[test]
fn lethal_hit_records_are_written_byte_for_byte() {
    let kills = basic_kills();
    assert_eq!(kills.len(), 11, "K1 … K11");
    let mut compared = 0;
    for (kill, list) in &kills {
        let request = list
            .iter()
            .find_map(|r| match decode_tcp(r.dir, &r.bytes) {
                Ok(TcpMessage::BasicAttackRequest(m)) if r.dir == Dir::C2S => Some(m),
                _ => None,
            })
            .unwrap();
        for rec in list
            .iter()
            .filter(|r| r.dir == Dir::S2C && r.role == "record")
        {
            match decode_tcp(Dir::S2C, &rec.bytes).unwrap() {
                TcpMessage::NameMessageHp2(m) => {
                    // The hit names the request's monster; ours writes the captured bytes.
                    assert_eq!(m.actor_id, request.target_actor_id, "{kill}");
                    let name = m.name.to_ascii().unwrap().to_owned();
                    let ours = hp_record(
                        HpSubject::Monster(ActorId::new(m.actor_id).unwrap()),
                        &name,
                        m.attached_value,
                        i32::try_from(m.hp).unwrap(),
                    );
                    let mut bytes = Vec::new();
                    ours.encode(&mut bytes).unwrap();
                    assert_eq!(bytes, rec.bytes, "{kill}: 0x15/0x02");
                    compared += 1;
                }
                TcpMessage::PlayerAttackEvent(m) => {
                    assert_eq!(m.target_actor_id, request.target_actor_id, "{kill}");
                    let band = if m.is_random == 1 {
                        HitBand::GreatSuccess
                    } else {
                        HitBand::Normal
                    };
                    let ours = attack_event(
                        ActorId::new(m.attacker_actor_id).unwrap(),
                        ActorId::new(m.target_actor_id).unwrap(),
                        ReplicationType::AiRep,
                        band,
                    );
                    let mut bytes = Vec::new();
                    ours.encode(&mut bytes).unwrap();
                    assert_eq!(bytes, rec.bytes, "{kill}: 0x06");
                    compared += 1;
                }
                _ => {}
            }
        }
    }
    // Vacuum guard (R-TEST-3): one 0x15/0x02 and one 0x06 per basic kill.
    eprintln!("compared {compared} combat records");
    assert!(compared >= 22, "{compared} compared, at least 22");
}

#[test]
fn kill_records_follow_a_request_without_a_flag_record() {
    let kills = basic_kills();
    assert!(kills.len() >= 11, "{} kills, at least 11", kills.len());
    for (kill, list) in &kills {
        let order: Vec<(Dir, u8)> = list
            .iter()
            .filter(|r| r.role == "record")
            .map(|r| (r.dir, r.bytes[0]))
            .collect();
        // The request comes first; the durability record and the hit records follow it.
        assert_eq!(order[0], (Dir::C2S, 0x06), "{kill}: {order:?}");
        let hp = order.iter().position(|o| *o == (Dir::S2C, 0x15)).unwrap();
        let event = order.iter().position(|o| *o == (Dir::S2C, 0x06)).unwrap();
        let wear = order.iter().position(|o| *o == (Dir::S2C, 0x34)).unwrap();
        assert!(wear < hp && hp < event, "{kill}: {order:?}");
        // The client's 0x18/0x01 is no part of the hit: in some kills the wear answer is already
        // out before it (K1, K3, K5, K6, K8, K9, K10).
        let flag = order.iter().position(|o| *o == (Dir::C2S, 0x18));
        assert!(flag.is_none_or(|f| f > 0), "{kill}");
    }
    let before_flag = kills
        .iter()
        .filter(|(_, list)| {
            let order: Vec<(Dir, u8)> = list
                .iter()
                .filter(|r| r.role == "record")
                .map(|r| (r.dir, r.bytes[0]))
                .collect();
            let wear = order.iter().position(|o| *o == (Dir::S2C, 0x34));
            let flag = order.iter().position(|o| *o == (Dir::C2S, 0x18));
            matches!((wear, flag), (Some(w), Some(f)) if w < f)
        })
        .count();
    assert!(before_flag >= 7, "{before_flag}");
}

/// P57 (`observation-offline.md` §1.1): level 57, attack 511, rates 52.3, `Paladin Club` in slot 6.
fn p57() -> CombatFields {
    CombatFields {
        unit_type: UnitType::UnitPlayer,
        class_id: 112,
        level: 57,
        hp: 666,
        max_hp: 766,
        total_hit: 511,
        total_ac: 184,
        hit_rate: 52.3,
        evasion_rate: 52.3,
        equipment: ro_game::combat::stats::Equipment {
            right: WornItem {
                item_num: 974_190_236,
                duration: 11_996,
                row: WornRow {
                    num: 974_190_236,
                    kind: 42,
                    damage: 88,
                    delay: 149,
                    range: 0,
                    duration: 12_000,
                    bonus: [0, 0, 0, 0, 42, 0, 0, 0, 0],
                },
                drains: Default::default(),
            },
            ..Default::default()
        },
        ..CombatFields::default()
    }
}

#[test]
fn lethal_hits_respect_the_recorded_lower_bounds() {
    // The ten Chicken kills of P57 (K1, K2, K4 – K11) each show −20: the true damage was at least
    // 20. The Chicken's defence and poison resistance are server data (no stat row yet, Task 35):
    // every landed hit is at least 20 for any defence up to 1000 and poison resistance up to 300.
    let settings = CombatSettings::from_mechanics(&common::content().mechanics);
    let a = p57();
    let mut least = i32::MAX;
    let mut samples = 0;
    for ac in (0..=1000).step_by(50) {
        for resist in [0, 100, 300] {
            let mut chicken = CombatFields {
                unit_type: UnitType::UnitMonster,
                level: 4,
                hp: 20,
                max_hp: 20,
                total_ac: ac,
                hit_rate: 1.0,
                evasion_rate: 1.0,
                ..CombatFields::default()
            };
            chicken.resistances[5] = resist;
            for seed in 0..40 {
                let mut s = UnitStreams {
                    a: FRandomStream::with_seed(seed),
                    b: FRandomStream::with_seed(seed),
                };
                let out =
                    get_damage(&a, &chicken, None, &mut s, &settings, Instant::now()).unwrap();
                if out.band.is_some_and(Band::lands) {
                    least = least.min(out.damage);
                    samples += 1;
                }
            }
        }
    }
    assert!(samples >= 1000, "{samples} landed hits, at least 1000");
    assert!(least >= 20, "{least}");
}

/// G-P3-73 (review I-2): the character's skill-point columns follow the client's array
/// `GetSkillPoint(index)` (`0x1455386D0`: `pawn[0x30DC + index]`, `index < 11`), column k being
/// index k. In every captured s2c 0x31/0x01 the points lie in column 0 (`+0x30DC`, the unspent
/// points `ChangePlayerLvlClinet` writes, `fpl` §3.2) and in the columns of `SkillPointCategory`
/// (5 … 7 the trees, 8 the master) only. Read one column later (`skill_point{k}` = index k − 1), the
/// captured unspent points of column 0 would have no index, so the order is 0-based.
#[test]
fn captured_skill_point_columns_follow_the_clients_array() {
    use ro_protocol::enums::SkillPointCategory;
    let categories = [
        SkillPointCategory::SkillPointFree,
        SkillPointCategory::SkillPointCat1,
        SkillPointCategory::SkillPointCat2,
        SkillPointCategory::SkillPointCat3,
        SkillPointCategory::SkillPointMaster,
    ]
    .map(|c| usize::from(u8::from(c)));
    let fx = ro_pcap::load_fixture("2026-12-04", "tcp-frames");
    let mut syncs = 0usize;
    let mut with_points = 0usize;
    for r in &fx.records {
        if r["dir"] != "s2c" {
            continue;
        }
        let captured = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
        let message = match decode_tcp(Dir::S2C, &captured).unwrap() {
            TcpMessage::ZlibEnvelopeS2c(env) => (*env.compressed_block).clone(),
            other => other,
        };
        let TcpMessage::InventoryFullSync(m) = message else {
            continue;
        };
        syncs += 1;
        let columns = [
            m.skill_po0,
            m.skill_po1,
            m.skill_po2,
            m.skill_po3,
            m.skill_po4,
            m.skill_po5,
            m.skill_po6,
            m.skill_po7,
            m.skill_po8,
            m.skill_po9,
            m.skill_po10,
        ];
        for (k, points) in columns.iter().enumerate() {
            assert!(
                *points == 0 || categories.contains(&k),
                "column {k} holds points outside the client's categories"
            );
        }
        if columns.iter().any(|p| *p != 0) {
            with_points += 1;
        }
    }
    // Vacuum guard: the fixture's three logins, each with its points.
    assert_eq!((syncs, with_points), (3, 3));
}
