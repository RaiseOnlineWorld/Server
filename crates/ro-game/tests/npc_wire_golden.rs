//! Spawned NPCs on the wire against the captures (plan Phase 3 Task 20, golden; R-PROTO-8,
//! R-TEST-3/4): every record a spawned NPC writes is written again by an NPC whose state holds the
//! captured values (constructed from the decoded capture, never copied into the server, R-PROTO-9)
//! and must be the captured bits. No tolerance; the sample counts come first.
//!
//! - The dynamic opens of `BP_NPC_Base_C` of the official session 2026-12-12
//!   (`tests/golden/2026-12-04/phase3/official/udp-opens.jsonl`, Task 17's `convert-opens`): the
//!   property tape of each open.
//! - The property updates of `BP_NPC_Base_C` of the same session (`udp-npc-updates.jsonl`, P11-103's
//!   `convert-npc-updates`): `hp` alone, `bHidden` true alone, `bHidden` false with `hp`.
//! - The monster entries of s2c 0x03/0x05 of the twelve existing kills
//!   (`tests/golden/2026-12-04/phase3/existing/combat-*.jsonl`, Task 15a's `convert-combat`).
//! - The monsters' movement states s2c 0x02/0x02 of the same kills
//!   (`tests/golden/2026-12-04/phase3/existing/combat-s3moves.jsonl`, Task 20).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::num::NonZeroU32;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use ro_bitstream::{BitReader, BitWriter};
use ro_content::{
    NpcStat, NpcTemplate, Placement, RawBoxLife, Rotation, SpawnEntryDef, SpawnGroupRef,
    SpawnPointDef, SpawnPointId, SpawnerClass, Stat, ValueStatus,
};
use ro_game::instance::{ActorIdRange, Instance, InstanceDef, InstanceId};
use ro_game::movement::broadcast::{SyncParts, velocity_of, yaw_from_byte};
use ro_game::npc::broadcast::StateTimes;
use ro_game::npc::{NpcConfig, NpcKey, NpcLife, NpcNet};
use ro_game::pet::rules::Errand;
use ro_game::pet::{Pet, PetId};
use ro_game::unit::{ActorId, PlayerId};
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuid;
use ro_pcap::{assert_non_vacuous, load_fixture_from};
use ro_protocol::enums::EMovementMode;
use ro_protocol::rep::{FieldMask, RepContext, Replicated, ReplicatedClass};
use ro_protocol::tcp::{ActorSpawnFullList, PositionSmoothsyncBroadcast};
use ro_protocol::udp::{self, BpNpcBaseCRep};
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, Dir, EncodeError, TcpMessage, decode_tcp, facts};
use ro_util::{Clock, ManualClock, NpcId, ZoneId};
use serde_json::Value;
use tokio::sync::mpsc;

/// The captured opens of spawned NPCs: the first 120 of the official session 2026-12-12.
const NPC_OPENS: usize = 120;
/// Of them, the opens that carry exactly the fields the server sets.
const NPC_OPENS_EXACT: usize = 50;
/// The kills of the existing captures, each with the monster's 0x03/0x05 entry (offline §1.6).
const MONSTER_ENTRIES: usize = 12;

const MONSTER: NpcId = NpcId(52021);
const FIRST_DELAY: Duration = Duration::from_millis(15_000);

/// A `RepContext` that takes every reference.
struct AnyRefs;

impl RepContext for AnyRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

fn bits_of(bytes: &[u8], n: usize) -> Vec<bool> {
    let mut r = BitReader::new(bytes, n);
    (0..n).map(|_| r.read_bit().unwrap()).collect()
}

fn golden_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3")
}

/// An instance of the Dorion zone with one spawned monster (an invented stat row): the NPC whose
/// state each comparison sets to the captured values.
fn instance_with_a_monster() -> (Instance, NpcKey) {
    let guessed = |value| {
        Some(Stat {
            value,
            status: ValueStatus::Guessed,
        })
    };
    let stat = NpcStat {
        level: guessed(10),
        maximum_health: guessed(100),
        damage: guessed(20),
        defense: guessed(15),
        ..NpcStat::empty(MONSTER)
    };
    let slot = SpawnPointDef {
        id: SpawnPointId {
            level_path: common::DORION_LEVEL.to_owned(),
            slot_object_name: "Pack".to_owned(),
        },
        class: SpawnerClass::FieldSlot,
        group: SpawnGroupRef {
            code: "L_Dorion/level".to_owned(),
            is_enabled: true,
            is_level_group: true,
        },
        placement: Placement {
            location_cm: Vec3::new(-100_000.0, -3000.0, -50.0),
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                roll_deg: 0.0,
            },
        },
        radius_cm: 200.0,
        is_enabled: true,
        is_map_npc: true,
        is_dungeon: false,
        entries: vec![SpawnEntryDef {
            npc: MONSTER,
            count: 1,
            respawn_min_ms: 10_000,
            respawn_max_ms: 10_000,
            corpse_ms: 6000,
        }],
        untimed_entries: Vec::new(),
        locations: Vec::new(),
    };
    let content = common::content_builder(common::dorion())
        .spawn_point(slot)
        .npc_stat(stat)
        .build()
        .unwrap();
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(common::DORION),
        1,
        None,
        ActorIdRange {
            first: 257,
            last: 1023,
        },
        ActorIdRange {
            first: 1024,
            last: 4095,
        },
    )
    .unwrap();
    let clock = Arc::new(ManualClock::new(1_796_000_000_000));
    let mut deps = zone_join::instance_deps(clock.clone(), 9000);
    deps.session.content = Arc::new(content);
    let (_tx, rx) = mpsc::channel(zone_join::QUEUE);
    let mut instance = Instance::new(
        InstanceId(1),
        InstanceDef {
            name: "Dorion 1".to_owned(),
            zone: ZoneId(common::DORION),
            channel: 1,
        },
        deps,
        rx,
    );
    instance.set_zone(setup).unwrap();
    instance.populate_zone_npcs(NpcConfig {
        max_per_instance: NonZeroU32::new(10).unwrap(),
    });
    clock.advance(FIRST_DELAY);
    instance.tick(clock.now());
    let key = instance.npcs().iter().next().map(|(key, _)| key).unwrap();
    (instance, key)
}

// ------------------------------------------------------------------------------------------------
// The dynamic opens
// ------------------------------------------------------------------------------------------------

#[test]
fn dynamic_open_matches_the_captured_opens() {
    let fx = load_fixture_from(&golden_root(), "official", "udp-opens").unwrap();
    let opens: Vec<&Value> = fx
        .records
        .iter()
        .filter(|r| r["class"] == "BP_NPC_Base_C")
        .collect();
    assert_eq!(opens.len(), NPC_OPENS);
    let (mut instance, key) = instance_with_a_monster();
    let unmodelled = ["RemoteViewPitch16", "IsNpcSleep"];
    let mut falling_opens = 0;
    let mut exact = 0;
    let mut compared = 0;
    for record in opens {
        let source = record["source_ref"].as_str().unwrap();
        let n = usize::try_from(record["tape_bits"].as_u64().unwrap()).unwrap();
        let bytes = hex::decode(record["tape_hex"].as_str().unwrap()).unwrap();
        let tape = BpNpcBaseCRep::read_props(&mut BitReader::new(&bytes, n), &mut AnyRefs).unwrap();
        let v = &tape.values;
        // The NPC holds the captured state: its NetGUIDs, actor id, HP, NPC id and life.
        let hp = *v.hp.value().unwrap();
        let hidden = *v.b_hidden.value().unwrap();
        {
            let npc = instance.npc_mut(key).unwrap();
            npc.net.net_guid = NetGuid(v.instigator.value().unwrap().net_guid);
            npc.net.controller = NetGuid(v.owner.value().unwrap().net_guid);
            npc.actor_id = ActorId::new(u64::try_from(*v.i_rep.value().unwrap()).unwrap()).unwrap();
            npc.unit.health = hp;
            npc.unit.max_health = *v.max_hp.value().unwrap();
            npc.template = NpcId(*v.spawn_s_sid.value().unwrap());
            npc.life = match (hp, hidden) {
                (_, true) => NpcLife::AwaitingRespawn {
                    at: std::time::Instant::now(),
                },
                (0, false) => NpcLife::Corpse {
                    until: std::time::Instant::now(),
                },
                _ => NpcLife::Alive,
            };
        }
        let mut rep = BpNpcBaseCRep::default();
        instance.npc(key).unwrap().replicate(&mut rep);
        let ours = rep.dirty_mask();
        let theirs = tape.received;
        // Every field the server writes is in the capture with the captured value.
        assert_eq!(ours.intersection(&theirs), ours, "{source}");
        let extra: Vec<&str> = theirs
            .iter()
            .filter(|i| !ours.contains(*i))
            .map(|i| udp::BP_NPC_BASE_C.fields[i].name)
            .collect();
        assert!(
            extra.iter().all(|name| unmodelled.contains(name)),
            "{source}: {extra:?}"
        );
        // The values of every field the server writes, in all 120 opens: each field written from
        // the NPC and from the captured tape, bit for bit.
        // A monster caught falling (MOVE_Falling as it lands after a spawn or a respawn) carries
        // that mode; the server's NPCs never fall (no navmesh, D-5) and always write walking.
        let falling =
            v.replicated_movement_mode.value() == Some(&u8::from(EMovementMode::MoveFalling));
        if falling {
            falling_opens += 1;
        }
        let differing: Vec<&str> = ours
            .iter()
            .filter(|index| {
                !(falling && udp::BP_NPC_BASE_C.fields[*index].name == "ReplicatedMovementMode")
            })
            .filter(|index| {
                let one = FieldMask::of_names(
                    &udp::BP_NPC_BASE_C,
                    &[udp::BP_NPC_BASE_C.fields[*index].name],
                )
                .unwrap();
                let mut a = BitWriter::new();
                rep.write_props(&mut a, &one, &mut AnyRefs).unwrap();
                let mut b = BitWriter::new();
                tape.values.write_props(&mut b, &one, &mut AnyRefs).unwrap();
                let (m, k) = (a.num_bits(), b.num_bits());
                bits_of(&a.finish(false), m) != bits_of(&b.finish(false), k)
            })
            .map(|index| udp::BP_NPC_BASE_C.fields[index].name)
            .collect();
        assert!(
            differing.is_empty(),
            "{source}: the values of {differing:?}"
        );
        // The spawn information every open carries: a location and a rotation, never a scale.
        let spawn = &record["spawn"];
        assert_eq!(
            (spawn["location"].as_bool(), spawn["scale"].as_bool()),
            (Some(true), Some(false)),
            "{source}"
        );
        if extra.is_empty() {
            let mut w = BitWriter::new();
            rep.write_props(&mut w, &ours, &mut AnyRefs).unwrap();
            let m = w.num_bits();
            assert_eq!(bits_of(&w.finish(false), m), bits_of(&bytes, n), "{source}");
            exact += 1;
        }
        compared += 1;
    }
    // 70 of the 120 also carry RemoteViewPitch16 (0) and 14 of them IsNpcSleep (false), which the
    // server never sets (`npc::replicated`). The fixture's loot boxes are Task 30's.
    assert_eq!(exact, NPC_OPENS_EXACT);
    assert_eq!(falling_opens, 1, "one open of a falling monster");
    assert_eq!(compared, NPC_OPENS);
}

// ------------------------------------------------------------------------------------------------
// The property updates (P11-103, G-P3-48)
// ------------------------------------------------------------------------------------------------

/// The captured property updates of each kind in `udp-npc-updates.jsonl` (`ro-pcap convert-npc-updates --per-kind 3`).
const NPC_UPDATES_PER_KIND: usize = 3;

/// A maximum HP above every captured HP: it stays the same through an update, as the monster's does.
const UPDATE_MAX_HP: i32 = 10_000_000;

/// P11-103 (G-P3-48, R-PROTO-8): the property updates of the spawned NPCs' channels of the official session 2026-12-12
/// (`udp-npc-updates.jsonl`, `ro-pcap convert-npc-updates`) are the updates our NPC writes when its state changes as
/// the update says, bit for bit: `hp` alone after a hit or a regeneration tick (a corpse at 0), `bHidden` true alone
/// when the corpse time ends, `bHidden` false with `hp` at the respawn. The NPC replicates its state before the change,
/// the sent state is taken as clean, and the change's dirty fields are written. The sample counts come first.
#[test]
fn an_npc_writes_the_captured_property_updates() {
    let fx = load_fixture_from(&golden_root(), "official", "udp-npc-updates").unwrap();
    assert_non_vacuous(fx.records.len(), &fx);
    let (mut instance, key) = instance_with_a_monster();
    let mut per_kind: std::collections::BTreeMap<String, usize> = Default::default();
    for record in &fx.records {
        let source = record["source_ref"].as_str().unwrap();
        let kind = record["kind"].as_str().unwrap();
        let n = usize::try_from(record["tape_bits"].as_u64().unwrap()).unwrap();
        let bytes = hex::decode(record["tape_hex"].as_str().unwrap()).unwrap();
        let tape = BpNpcBaseCRep::read_props(&mut BitReader::new(&bytes, n), &mut AnyRefs).unwrap();
        let v = &tape.values;
        let now = std::time::Instant::now();
        let corpse = NpcLife::Corpse { until: now };
        let gone = NpcLife::AwaitingRespawn { at: now };
        let (before, after) = match kind {
            "hp" => {
                let hp = *v.hp.value().unwrap();
                let life = if hp == 0 { corpse } else { NpcLife::Alive };
                ((hp.saturating_add(1), NpcLife::Alive), (hp, life))
            }
            "corpse_end" => ((0, corpse), (0, gone)),
            "respawn" => ((0, gone), (*v.hp.value().unwrap(), NpcLife::Alive)),
            other => panic!("{source}: an unknown kind {other}"),
        };
        let mut rep = BpNpcBaseCRep::default();
        {
            let npc = instance.npc_mut(key).unwrap();
            npc.unit.max_health = UPDATE_MAX_HP;
            npc.unit.health = before.0;
            npc.life = before.1;
        }
        instance.npc(key).unwrap().replicate(&mut rep);
        rep.clear_dirty();
        {
            let npc = instance.npc_mut(key).unwrap();
            npc.unit.health = after.0;
            npc.life = after.1;
        }
        instance.npc(key).unwrap().replicate(&mut rep);
        let ours = rep.dirty_mask();
        assert_eq!(ours, tape.received, "{source}: the fields of the update");
        let mut w = BitWriter::new();
        rep.write_props(&mut w, &ours, &mut AnyRefs).unwrap();
        let m = w.num_bits();
        assert_eq!(bits_of(&w.finish(false), m), bits_of(&bytes, n), "{source}");
        *per_kind.entry(kind.to_owned()).or_default() += 1;
    }
    let expected: std::collections::BTreeMap<String, usize> = ["corpse_end", "hp", "respawn"]
        .into_iter()
        .map(|kind| (kind.to_owned(), NPC_UPDATES_PER_KIND))
        .collect();
    assert_eq!(per_kind, expected);
}

/// P11-102 (G-P3-33, R-PROTO-8): the s2c 0x26 of window W5 that `ro-pcap convert-combat` cut from the official session
/// 2026-12-12 (`manifest-windows.toml`, `combat-windows.jsonl`) are the records the monster writes itself with the
/// captured actor and montage index, byte for byte. The window's record count is checked first.
// covers: tcp:0x26:ai_play_montage
#[test]
fn a_monster_writes_the_captured_window_montages() {
    let fx = load_fixture_from(&golden_root(), "official", "combat-windows").unwrap();
    let captured: Vec<Vec<u8>> = fx
        .records
        .iter()
        .filter(|row| row["kill"] == "W5")
        .map(|row| hex::decode(row["payload_hex"].as_str().unwrap()).unwrap())
        .collect();
    assert_eq!(captured.len(), 3, "the manifest's first");
    let (mut instance, key) = instance_with_a_monster();
    for bytes in captured {
        let Ok(TcpMessage::AiPlayMontage(montage)) = decode_tcp(Dir::S2C, &bytes) else {
            panic!("W5 holds montages only");
        };
        let body = instance.npc_mut(key).unwrap();
        body.actor_id = ActorId::new(montage.actor_id).unwrap();
        let record = body.animation_record(ro_game::npc::NpcAnimationKind::BasicAttack {
            variant: montage.montage_index,
        });
        let mut ours = Vec::new();
        record.encode(&mut ours).unwrap();
        assert_eq!(ours, bytes);
    }
}

// ------------------------------------------------------------------------------------------------
// The monster entries of s2c 0x03/0x05
// ------------------------------------------------------------------------------------------------

/// The captured monster entries: (source, payload of a one-entry list).
fn captured_entries() -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for tag in ["combat-d6b", "combat-s3"] {
        let fx = load_fixture_from(&golden_root(), "existing", tag).unwrap();
        for record in &fx.records {
            if record["role"] == "spawn" {
                out.push((
                    record["source_ref"].as_str().unwrap().to_owned(),
                    hex::decode(record["payload_hex"].as_str().unwrap()).unwrap(),
                ));
            }
        }
    }
    out
}

// covers: tcp:0x03:actor_spawn_full_list
#[test]
fn monster_entry_matches_the_captured_entries() {
    let captured = captured_entries();
    assert_eq!(captured.len(), MONSTER_ENTRIES);
    let (mut instance, key) = instance_with_a_monster();
    let mut compared = 0;
    for (source, bytes) in &captured {
        let Ok(TcpMessage::ActorSpawnFullList(list)) = decode_tcp(Dir::S2C, bytes) else {
            panic!("{source}: not a spawn list");
        };
        assert_eq!(list.entries.len(), 1, "{source}");
        let theirs = &list.entries[0];
        let c = &theirs.character;
        let short = c.short_body.as_ref().unwrap();
        // The NPC holds the captured state; its template and stat row the captured name and level.
        {
            let npc = instance.npc_mut(key).unwrap();
            npc.actor_id = ActorId::new(theirs.actor_id).unwrap();
            npc.unit.max_health = i32::try_from(c.max_hp).unwrap();
            npc.unit.health = i32::try_from(c.hp).unwrap();
            npc.unit.max_mana = i32::try_from(c.max_mana).unwrap();
            npc.unit.mana = i32::try_from(c.mana).unwrap();
        }
        let template = NpcTemplate {
            npc_id: MONSTER,
            name: short.player_name.to_ascii().unwrap().to_owned(),
            actor_class_path: String::new(),
            skeletal_mesh_path: String::new(),
            animation_instance_path: String::new(),
            capsule_height_cm: 0.0,
            capsule_radius_cm: 0.0,
            pawn_capsule_height_cm: 0.0,
            pawn_capsule_radius_cm: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            scale_z: 1.0,
            family_type: 0,
            npc_title: 0,
            is_target_select_disabled: false,
            box_life: RawBoxLife(0.0),
        };
        let stat = NpcStat {
            level: Some(Stat {
                value: i32::from(short.level),
                status: ValueStatus::Observed,
            }),
            ..NpcStat::empty(MONSTER)
        };
        let ours = instance
            .npc(key)
            .unwrap()
            .spawn_list_entry(&template, &stat)
            .unwrap();
        // The kind byte the client keys the entry by (K148): NPCs' and monsters'.
        assert_eq!(theirs.selector, 1, "{source}");
        assert_eq!(ours.selector, theirs.selector, "{source}");
        let mut written = Vec::new();
        TcpMessage::ActorSpawnFullList(ActorSpawnFullList {
            entries: vec![ours],
        })
        .encode(&mut written)
        .unwrap();
        assert_eq!(&written, bytes, "{source}");
        compared += 1;
    }
    assert_eq!(compared, MONSTER_ENTRIES);
}

// ------------------------------------------------------------------------------------------------
// The monsters' movement states s2c 0x02/0x02
// ------------------------------------------------------------------------------------------------

fn bit(flags: u8, fact: i64) -> bool {
    flags & u8::try_from(fact).unwrap() != 0
}

/// The parts a captured state's sync flags announce.
fn parts_of(flags: u8) -> SyncParts {
    SyncParts {
        position: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_POSITION),
        rotation: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_ROTATION),
        velocity: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_VELOCITY),
        movement_mode: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_MOVEMENT_MODE),
        at_position_rest: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_AT_POSITION_REST),
        at_rotation_rest: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_AT_ROTATION_REST),
    }
}

/// The captured monster states of the movement fixture: (source, state, bytes).
fn captured_states() -> Vec<(String, PositionSmoothsyncBroadcast, Vec<u8>)> {
    let fx = load_fixture_from(&golden_root(), "existing", "combat-s3moves").unwrap();
    fx.records
        .iter()
        .filter(|r| r["dir"] == "s2c")
        .filter_map(|r| {
            let bytes = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
            match decode_tcp(Dir::S2C, &bytes) {
                Ok(TcpMessage::PositionSmoothsyncBroadcast(b)) => {
                    Some((r["source_ref"].as_str().unwrap().to_owned(), b, bytes))
                }
                _ => None,
            }
        })
        .collect()
}

/// The captured monster states in the fixture (Task 20's manifest `manifest-s3moves.toml`).
const MONSTER_STATES: usize = 24;

#[test]
fn monster_movement_state_matches_the_captured_states() {
    let all = captured_states();
    assert_eq!(all.len(), MONSTER_STATES);
    let (mut instance, key) = instance_with_a_monster();
    let mut compared = 0;
    for (source, theirs, bytes) in &all {
        // The kind byte the client keys the state by (K148): NPCs' and monsters'.
        assert_eq!(theirs.actor_kind, 1, "{source}");
        let s = &theirs.smooth_sync_state;
        let parts = parts_of(s.sync_flags);
        // The forms the server writes: moving straight (171), moving and turning (43) and the
        // settled state (235).
        assert!(
            [43, 171, 235].contains(&s.sync_flags),
            "{source}: {}",
            s.sync_flags
        );
        {
            let npc = instance.npc_mut(key).unwrap();
            npc.actor_id = ActorId::new(theirs.actor_id).unwrap();
            npc.unit.position = Vec3::new(
                s.position_x.unwrap(),
                s.position_y.unwrap(),
                s.position_z.unwrap(),
            );
            npc.unit.yaw_deg = yaw_from_byte(s.yaw_byte.unwrap());
            npc.unit.motion.velocity =
                velocity_of(&ro_protocol::tcp::PositionSmoothsyncStateSmoothSyncState {
                    sync_flags: s.sync_flags,
                    owner_timestamp: s.owner_timestamp,
                    world_time_seconds: s.world_time_seconds,
                    movement_mode: s.movement_mode,
                    position_x: s.position_x,
                    position_y: s.position_y,
                    position_z: s.position_z,
                    yaw_byte: s.yaw_byte,
                    velocity_x_byte: s.velocity_x_byte,
                    velocity_y_byte: s.velocity_y_byte,
                    velocity_z_byte: s.velocity_z_byte,
                    angular_velocity_x: None,
                    angular_velocity_y: None,
                    angular_velocity_z: None,
                });
        }
        let ours = instance.npc(key).unwrap().position_broadcast(
            parts,
            StateTimes {
                owner: s.owner_timestamp,
                world: s.world_time_seconds,
            },
        );
        assert_eq!(&ours, theirs, "{source}");
        let mut written = Vec::new();
        TcpMessage::PositionSmoothsyncBroadcast(ours)
            .encode(&mut written)
            .unwrap();
        assert_eq!(&written, bytes, "{source}");
        compared += 1;
    }
    assert_eq!(compared, MONSTER_STATES);
    let fx = load_fixture_from(&golden_root(), "existing", "combat-s3moves").unwrap();
    assert_non_vacuous(compared, &fx);
}

/// The pet of the official session 2026-12-12 whose open is frame 4959 and whose entry is frame 5197,
/// with its runtime ids; its owner's name and pawn NetGUID are replaced by ones as long.
fn official_pet() -> Pet {
    let mut net = NpcNet::default();
    net.net_guid = NetGuid(46_886);
    net.controller = NetGuid(46_888);
    Pet {
        id: PetId {
            owner: PlayerId::default(),
            number: 1,
        },
        label: ro_game::pet::label("Owner"),
        owner_pawn: NetGuid(46_000),
        npc: NpcId(100_211),
        actor_id: ActorId::new(2048).unwrap(),
        net,
        position: Vec3::ZERO,
        yaw_deg: 0.0,
        velocity: None,
        errand: Errand::Rest,
        visited: Vec::new(),
        stepped_at: std::time::Instant::now(),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn a_pets_state_is_the_official_open_bit_for_bit() {
    // capture phase3-official-20261212-173003, frame 4959: 344 bits.
    let open =
        "14a211d54dc0318fb0670293a86e02a348017000080000000000007e0600000080060000008c7387010000";
    let mut rep = BpNpcBaseCRep::default();
    official_pet().replicate(&mut rep);
    let mut w = BitWriter::new();
    rep.write_props(&mut w, &rep.dirty_mask(), &mut AnyRefs)
        .unwrap();
    assert_eq!(w.num_bits(), 344);
    assert_eq!(hex(&w.finish(false)), open);
}

#[test]
fn a_pets_entry_is_the_official_one_byte_for_byte() {
    // capture phase3-official-20261212-173003, frame 5197: the entry of actor 2048.
    let entry = "0100080000000000000600000006000000d0070000d0070000000307003c4f776e65723e3200000600000006000000ffffffff0300000000";
    let list = TcpMessage::ActorSpawnFullList(ActorSpawnFullList {
        entries: vec![official_pet().spawn_list_entry().unwrap()],
    });
    let mut out = Vec::new();
    list.encode(&mut out).unwrap();
    assert_eq!(hex(&out), format!("030501000000{entry}"));
}
