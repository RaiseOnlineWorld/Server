//! Spawned NPCs on the wire (plan Phase 3 Task 20): the dynamic actor `BP_NPC_Base_C` (or the gate
//! class a portal's point names, `portal.rs`) opened and closed by interest management, its property updates (HP, the corpse's end, the respawn), its
//! entry of s2c 0x03/0x05 and its movement as s2c 0x02/0x02. Driven through the instance's tick with
//! the simulated engine client (`common/ue_client.rs`) on a real `UeConnection` (harness
//! `common/remote.rs`): the viewer entered over the zone TCP login and joined over UDP; the
//! monsters spawn from a field slot 10 m from the viewer's start, with the content's stat rows and
//! templates (invented values).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/log_lines.rs"]
mod log_lines;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod channels;
mod entry;
mod gate;
mod helper_target;
mod life;
mod meter;
mod movement;
mod party_target;
mod portal;
mod tower;

use std::num::NonZeroU32;
use std::time::Duration;

use glam::Vec3;
use remote::{Harness, VIEWER, new_actor, tuning};
use ro_content::test_support::ContentBuilder;
use ro_content::{
    NpcStat, NpcTemplate, Placement, RawBoxLife, Rotation, SpawnEntryDef, SpawnGroupRef,
    SpawnPointDef, SpawnPointId, SpawnerClass, Stat, ValueStatus,
};
use ro_game::effect::Effect;
use ro_game::instance::ActorIdRange;
use ro_game::movement::broadcast::{velocity_bytes, yaw_byte};
use ro_game::npc::{Npc, NpcConfig, NpcKey, NpcLife};
use ro_game::unit::UnitRef;
use ro_game::zone::dynamic_actors::DynamicKind;
use ro_game::zone::remote_actors::{class_relevancy, update_every_ticks};
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuid;
use ro_net_ue::replication::{
    ContentObject, NewActor, SpawnInfo, read_content_block_header, read_new_actor,
};
use ro_protocol::enums::{EChannelCloseReason, EMovementMode, ENetRole, Nation, UnitType};
use ro_protocol::rep::{FieldMask, FieldUpdates, ReplicatedClass};
use ro_protocol::tcp::{
    ActorListRequest, ActorListRequestEntries, ActorSpawnFullList, ActorSpawnFullListEntries,
    PositionSmoothsyncBroadcast,
};
use ro_protocol::udp::{self, BpNpcBaseCRep};
use ro_protocol::{Dir, TcpMessage, decode_tcp, facts};
use ro_util::{NpcId, ZoneId};
use ue_client::{AnyRefs, Delivered, take};

/// The monster of the tests (an invented stat row and template).
pub const MONSTER: NpcId = NpcId(52021);
pub const MONSTER_NAME: &str = "Testmonster";
pub const MONSTER_LEVEL: i32 = 12;
pub const MAX_HEALTH: i32 = 1500;
pub const MAX_MANA: i32 = 300;
/// The first spawn of a field slot after the start (`SpawnFirstDelayMs`, K146).
pub const FIRST_DELAY: Duration = Duration::from_millis(15_000);
/// `NpcMoveBroadcastIntervalMs` (200 ms by K146/K149, guessed; content 0025).
pub const INTERVAL_MS: u64 = 200;
/// The interval as whole ticks at 30 Hz (`npc::broadcast::interval_ticks`).
pub const INTERVAL_TICKS: u64 = 6;
/// The engine's tick period at 30 Hz (`1 s / 30`, whole nanoseconds, as the instance's).
pub const TICK_PERIOD: Duration = Duration::from_nanos(33_333_333);
/// The spawned NPCs' actor ids of the tests (K148: disjoint from the placed NPCs' and the players').
pub const SPAWNED_IDS: ActorIdRange = ActorIdRange {
    first: 1024,
    last: 4095,
};
pub const PLACED_IDS: ActorIdRange = ActorIdRange {
    first: 257,
    last: 1023,
};
/// The corpse time and the respawn delay of the tests' slot.
pub const CORPSE_S: u32 = 6;
pub const RESPAWN_S: u32 = 10;
/// The tick period of the instance (30 Hz).
pub const TICK_MS: u64 = 1000 / 30;

// ------------------------------------------------------------------------------------------------
// Set-up
// ------------------------------------------------------------------------------------------------

pub fn stat() -> NpcStat {
    let guessed = |value| {
        Some(Stat {
            value,
            status: ValueStatus::Guessed,
        })
    };
    NpcStat {
        level: guessed(MONSTER_LEVEL),
        maximum_health: guessed(MAX_HEALTH),
        maximum_mana: guessed(MAX_MANA),
        damage: guessed(20),
        defense: guessed(15),
        ..NpcStat::empty(MONSTER)
    }
}

pub fn template() -> NpcTemplate {
    NpcTemplate {
        npc_id: MONSTER,
        name: MONSTER_NAME.to_owned(),
        actor_class_path: "/Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_NPC_Base.BP_NPC_Base_C"
            .to_owned(),
        skeletal_mesh_path: String::new(),
        animation_instance_path: String::new(),
        capsule_height_cm: 90.0,
        capsule_radius_cm: 40.0,
        pawn_capsule_height_cm: 90.0,
        pawn_capsule_radius_cm: 40.0,
        scale_x: 1.0,
        scale_y: 1.0,
        scale_z: 1.0,
        family_type: 0,
        npc_title: 0,
        is_target_select_disabled: false,
        box_life: RawBoxLife(0.0),
    }
}

/// A field slot of `count` monsters 10 m from the viewer's start, radius 2 m.
pub fn slot(count: u16) -> SpawnPointDef {
    slot_at(count, VIEWER + Vec3::X * 1000.0)
}

/// Where the far slot stands: 300 m from the viewer's start, outside the grid cells interest
/// management takes its candidates from (88 m around the viewer, 80 m cells).
pub const FAR: Vec3 = Vec3::new(VIEWER.x + 30_000.0, VIEWER.y, VIEWER.z);

/// A field slot of `count` monsters at `location`, radius 2 m.
pub fn slot_at(count: u16, location: Vec3) -> SpawnPointDef {
    SpawnPointDef {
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
            location_cm: location,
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
            count,
            respawn_min_ms: RESPAWN_S * 1000,
            respawn_max_ms: RESPAWN_S * 1000,
            corpse_ms: CORPSE_S * 1000,
        }],
        untimed_entries: Vec::new(),
        locations: Vec::new(),
    }
}

pub fn content(count: u16) -> ContentBuilder {
    content_with(slot(count))
}

pub fn content_with(point: SpawnPointDef) -> ContentBuilder {
    common::content_builder(common::dorion())
        .spawn_point(point)
        .npc_stat(stat())
        .npc(template())
}

/// The viewer with `count` monsters spawned near it and in its view, interest management with the
/// relevant timeout `relevant_timeout_ms`.
pub struct Wire {
    pub h: Harness,
}

impl Wire {
    pub async fn new(count: u16, relevant_timeout_ms: u32) -> Self {
        let mut w = Self::spawning(count, relevant_timeout_ms).await;
        w.update();
        w
    }

    /// [`Wire::new`] with the monsters of `content`.
    pub async fn new_from(content: ContentBuilder, relevant_timeout_ms: u32) -> Self {
        let mut w = Self::spawning_from(content, relevant_timeout_ms).await;
        w.update();
        w
    }

    /// One tick at the engine's tick period later (acknowledged).
    pub fn step(&mut self) {
        self.h.clock.advance(TICK_PERIOD);
        self.h.ack();
    }

    /// Whether the interest grid holds `key` within `radius_cm` of `at`.
    pub fn filed_near(&self, key: NpcKey, at: Vec3, radius_cm: u32) -> bool {
        self.h.instance.view().interest_grid().is_some_and(|grid| {
            grid.candidates(at, radius_cm)
                .any(|u| u == UnitRef::Npc(key))
        })
    }

    /// The players that see `key`.
    pub fn observers(&self, key: NpcKey) -> Vec<ro_game::unit::PlayerId> {
        self.h
            .instance
            .observers()
            .map(|o| o.observers_of(UnitRef::Npc(key)).to_vec())
            .unwrap_or_default()
    }

    /// [`Wire::new`] before the tick that spawns the monsters.
    pub async fn spawning(count: u16, relevant_timeout_ms: u32) -> Self {
        Self::spawning_from(content(count), relevant_timeout_ms).await
    }

    /// [`Wire::spawning`] with the monsters of `content`.
    pub async fn spawning_from(content: ContentBuilder, relevant_timeout_ms: u32) -> Self {
        let content = content.build().unwrap();
        let setup = ZoneSetup::from_content(
            &content,
            ZoneId(common::DORION),
            1,
            None,
            PLACED_IDS,
            SPAWNED_IDS,
        )
        .unwrap();
        let mut h = Harness::with_content(setup, &tuning(128, relevant_timeout_ms), content).await;
        h.instance.populate_zone_npcs(NpcConfig {
            max_per_instance: NonZeroU32::new(2000).unwrap(),
        });
        h.clock.advance(FIRST_DELAY);
        Self { h }
    }

    /// The acknowledged ticks of one interest update and the opens after it.
    pub fn update(&mut self) {
        self.h.update();
    }

    /// Moves the clock by `ms` and runs one acknowledged tick.
    pub fn later(&mut self, ms: u64) {
        self.h.clock.advance(Duration::from_millis(ms));
        self.h.ack();
    }

    /// The spawned NPCs, in key order.
    pub fn npcs(&self) -> Vec<(NpcKey, Npc)> {
        self.h
            .instance
            .npcs()
            .iter()
            .map(|(key, npc)| (key, npc.clone()))
            .collect()
    }

    pub fn npc(&self, key: NpcKey) -> Npc {
        self.h.instance.npc(key).unwrap().clone()
    }

    pub fn only(&self) -> (NpcKey, Npc) {
        let npcs = self.npcs();
        assert_eq!(npcs.len(), 1, "one monster");
        npcs.into_iter().next().unwrap()
    }

    /// Places `key` at `at` facing `yaw_deg` with `velocity` (a move of Task 21's apply).
    pub fn place(&mut self, key: NpcKey, at: Vec3, yaw_deg: f32, velocity: Option<Vec3>) {
        self.h.instance.set_npc_motion(key, at, yaw_deg, velocity);
    }

    /// Kills `key` in an apply pass at the last tick's time.
    pub fn kill(&mut self, key: NpcKey) {
        self.h.instance.apply(&mut vec![Effect::Kill {
            unit: UnitRef::Npc(key),
            killer: None,
        }]);
    }

    /// The bunches on `channel` processed after delivered index `from`, opens excluded.
    pub fn updates(&self, channel: u32, from: usize) -> Vec<FieldUpdates<BpNpcBaseCRep>> {
        self.h.client.delivered[from + 1..]
            .iter()
            .filter(|d| d.channel == channel && !d.open && !d.data.is_empty())
            .filter_map(npc_update)
            .collect()
    }
}

/// The new actor, the property tape and the sub-object blocks of an NPC open.
pub fn npc_open(
    d: &Delivered,
) -> (
    NewActor,
    FieldUpdates<BpNpcBaseCRep>,
    Vec<(ContentObject, usize)>,
) {
    assert!(d.open);
    let mut r = d.data.reader();
    let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    assert_eq!(header.object, ContentObject::Actor);
    assert!(header.has_rep_layout);
    let payload = take(&mut r, header.payload_bits);
    let tape = BpNpcBaseCRep::read_props(&mut payload.reader(), &mut AnyRefs).unwrap();
    let mut subs = Vec::new();
    while r.remaining() > 0 {
        let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
        assert!(!header.has_rep_layout);
        let _ = take(&mut r, header.payload_bits);
        subs.push((header.object, header.payload_bits));
    }
    (actor, tape, subs)
}

/// The property tape of an NPC update; `None` for a bunch without one.
pub fn npc_update(d: &Delivered) -> Option<FieldUpdates<BpNpcBaseCRep>> {
    let mut r = d.data.reader();
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).ok()?;
    if !header.has_rep_layout {
        return None;
    }
    let payload = take(&mut r, header.payload_bits);
    BpNpcBaseCRep::read_props(&mut payload.reader(), &mut AnyRefs).ok()
}

pub fn names(mask: &FieldMask) -> Vec<&'static str> {
    mask.iter()
        .map(|i| udp::BP_NPC_BASE_C.fields[i].name)
        .collect()
}

/// What every captured open of a spawned NPC carries (the official session 2026-12-12), in field
/// order: the fields the server sets.
pub const OPEN_FIELDS: [&str; 12] = [
    "bHidden",
    "RemoteRole",
    "Owner",
    "Role",
    "Instigator",
    "Controller",
    "bProxyIsCharacterMovementActive",
    "ReplicatedMovementMode",
    "IRep",
    "hp",
    "MaxHp",
    "SpawnSSid",
];

/// The name of a stably named object (its export path).
pub fn name_of(h: &Harness, guid: NetGuid) -> Option<String> {
    let path = h.instance.zone()?.netguids().lookup(guid)?.path.as_ref()?;
    path.name.to_text().ok()
}

pub fn at(v: Vec3) -> [f64; 3] {
    [f64::from(v.x), f64::from(v.y), f64::from(v.z)]
}

/// A message out of its 0x04 envelope, if it is in one.
pub fn unwrapped(msg: TcpMessage) -> TcpMessage {
    match msg {
        TcpMessage::ZlibEnvelopeS2c(envelope) => *envelope.compressed_block,
        other => other,
    }
}

/// The messages the viewer's zone TCP connection received since the last call.
pub async fn tcp(w: &mut Wire) -> Vec<TcpMessage> {
    w.h.tcp.drain().await.into_iter().map(unwrapped).collect()
}

/// The movement states of spawned NPCs among `msgs`.
pub fn states(msgs: &[TcpMessage]) -> Vec<PositionSmoothsyncBroadcast> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::PositionSmoothsyncBroadcast(b) if b.actor_kind != 0 => Some(b.clone()),
            _ => None,
        })
        .collect()
}

pub fn request(ids: &[u64]) -> TcpMessage {
    TcpMessage::ActorListRequest(ActorListRequest {
        entries: ids
            .iter()
            .map(|&actor_id| ActorListRequestEntries {
                cached_actor_ptr: 0x7ff6_0000_1000,
                actor_id,
            })
            .collect(),
    })
}

/// The entries of the s2c 0x03/0x05 lists among `msgs`.
pub fn entries(msgs: &[TcpMessage]) -> Vec<ActorSpawnFullListEntries> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::ActorSpawnFullList(ActorSpawnFullList { entries }) => Some(entries.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}
