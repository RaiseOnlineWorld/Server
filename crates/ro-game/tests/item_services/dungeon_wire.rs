//! What a dungeon's room tells its players over the wire (Phase 7 Tasks 10 and 11a): the pool, the window that
//! waits for the group, the swamp's poison and its sources, and the answer to a world object the server does not
//! know. The test plays the desk: it starts the room and says what the desk would say.

use std::num::NonZeroU32;
use std::time::Duration;

use glam::Vec3;
use ro_content::event::dungeon::{DungeonMonster, DungeonRows, WaveSpawner, WaveTimes};
use ro_content::{
    Nation, NpcStat, Placement, PlayerClass, Race, Rotation, SpawnPointId, Stat, ValueStatus,
};
use ro_db::EventRoomRunId;
use ro_game::effect::Effect;
use ro_game::event::dungeon::port::{DungeonInput, DungeonNotice, DungeonStart, RosterMember};
use ro_game::npc::{NpcConfig, NpcLife};
use ro_game::unit::UnitRef;
use ro_game::world::{HomePlace, RoomKey, RoomPlace, RoomSeat};
use ro_protocol::FString;
use ro_protocol::enums::{EDungeonDifficulty, EObjectErrorMessageType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;
use ro_util::{CharacterId, EventId, NpcId, ZoneId};

use crate::{FREE_MINUTES, Services, common, content_rows, serve_content, services};

const ZONE: ZoneId = ZoneId(common::DORION);
const ROOM: RoomKey = RoomKey {
    zone: ZONE,
    room: 4,
};
/// The two sources of the swamp's poison.
const SOURCE_A: NpcId = NpcId(9_101);
const SOURCE_B: NpcId = NpcId(9_102);
/// A monster of the arena's waves.
const WAVE_MONSTER: NpcId = NpcId(9_103);
/// The window that waits for the group closes after this (`LOADING_TIME`, the client's countdown).
const LOADING_TIME: Duration = Duration::from_secs(60);
/// A member of the group that never comes.
const ABSENT: CharacterId = CharacterId(999_999);

fn stat(npc: NpcId) -> NpcStat {
    let guessed = |value| {
        Some(Stat {
            value,
            status: ValueStatus::Guessed,
        })
    };
    NpcStat {
        level: guessed(10),
        maximum_health: guessed(100),
        maximum_mana: guessed(100),
        damage: guessed(20),
        defense: guessed(15),
        ..NpcStat::empty(npc)
    }
}

/// A monster of the room at `slot`, `n` km out along X and 1 km along Y: far from the player, it neither sees nor
/// is seen.
fn monster(slot: &str, n: u16, npc: NpcId, source: Option<&str>) -> DungeonMonster {
    DungeonMonster {
        point: SpawnPointId {
            level_path: common::DORION_LEVEL.to_owned(),
            slot_object_name: slot.to_owned(),
        },
        placement: Placement {
            location_cm: Vec3::new(100_000.0 * f32::from(n), 100_000.0, 0.0),
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                roll_deg: 0.0,
            },
        },
        radius_cm: 100.0,
        is_final_boss: false,
        is_held: false,
        source: source.map(str::to_owned),
        difficulty: Some(0),
        npc,
        count: 1,
        corpse_ms: 1_000,
    }
}

/// The services with `rows` as the dungeon tables, the player seated in [`ROOM`].
async fn room_with(rows: DungeonRows) -> Services {
    let mut s = serve_content(None, true, move || {
        content_rows(None, FREE_MINUTES)
            .npc_stat(stat(SOURCE_A))
            .npc_stat(stat(SOURCE_B))
            .npc_stat(stat(WAVE_MONSTER))
            .dungeons(rows.clone())
            .build()
            .unwrap()
    })
    .await;
    // The spawn schedule of the level; without it no body of the room comes.
    s.h.instance.populate_zone_npcs(NpcConfig {
        max_per_instance: NonZeroU32::new(100).unwrap(),
    });
    s.player_mut().room = Some(RoomSeat {
        run: EventRoomRunId(5),
        key: ROOM,
        event: EventId(-1),
        room_type: ro_protocol::enums::RoomType::Event,
        team: None,
        home: HomePlace {
            zone: ZONE,
            channel: None,
            place: RoomPlace {
                position: Vec3::ZERO,
                rotation_yaw: 0.0,
            },
        },
    });
    s
}

impl Services {
    fn tell_dungeon(&mut self, input: DungeonInput) {
        self.h
            .inbound
            .try_send(ro_game::instance::InstanceInput::Dungeon(Box::new(input)))
            .unwrap();
        self.h.tick();
        self.h.ack();
        self.h.ack();
    }

    fn start_dungeon(&mut self, roster: Vec<RosterMember>) {
        let (desk, _asked) = tokio::sync::mpsc::channel(4);
        self.tell_dungeon(DungeonInput::Connect(desk));
        self.tell_dungeon(DungeonInput::Start(DungeonStart {
            room: ROOM,
            level_path: common::DORION_LEVEL.to_owned(),
            difficulty: 0,
            roster,
        }));
    }

    /// Kills the living body of `npc` and lets the room hear of it.
    fn kill_body_of(&mut self, npc: NpcId) {
        let bodies: Vec<_> = self
            .h
            .instance
            .npcs()
            .iter()
            .filter(|(_, body)| body.template == npc && body.life == NpcLife::Alive)
            .map(|(key, _)| key)
            .collect();
        assert_eq!(bodies.len(), 1, "one body of {npc:?}");
        self.h.instance.apply(&mut vec![Effect::Kill {
            unit: UnitRef::Npc(bodies[0]),
            killer: None,
        }]);
        self.h.ack();
        self.h.ack();
    }

    fn slots_defeated(&self, mark: usize) -> Vec<String> {
        self.h
            .state_calls_since::<ps::UpdateSwampBigMapParams>(mark)
            .into_iter()
            .map(|call| {
                call.slot_name
                    .map(|name| name.to_text().unwrap())
                    .unwrap_or_default()
            })
            .collect()
    }

    fn poison(&self, mark: usize) -> Vec<bool> {
        self.h
            .state_calls_since::<ps::ClientZehirNotifyParams>(mark)
            .into_iter()
            .map(|call| call.open)
            .collect()
    }
}

fn member(character: CharacterId, name: &str) -> RosterMember {
    RosterMember {
        character,
        name: name.to_owned(),
        level: 60,
        class: PlayerClass::LunaskarPriest,
        race: Race::try_from(12_u8).unwrap(),
        nation: Nation::Karus,
        clan: None,
    }
}

// covers: rpc:MMOPlayerState_C.ClientGroupDungeonPoolNotify
#[tokio::test]
async fn the_state_of_the_pool_reaches_the_player() {
    let mut s = services().await;
    let character = s.player().character;
    let mark = s.mark();
    s.tell_dungeon(DungeonInput::Tell {
        character,
        notice: DungeonNotice::Pool {
            current: 3,
            maximum: 5,
            difficulty: EDungeonDifficulty::Hard,
        },
    });
    assert_eq!(
        s.h.state_calls_since::<ps::ClientGroupDungeonPoolNotifyParams>(mark),
        [ps::ClientGroupDungeonPoolNotifyParams {
            cuurent_count: Some(3),
            max_count: Some(5),
            dungeon_difficulty: Some(EDungeonDifficulty::Hard),
        }]
    );
}

// covers: rpc:MMOPlayerController_C.ServerRecvObjeTrigger
#[tokio::test]
async fn a_world_object_the_server_does_not_know_is_refused() {
    let mut s = services().await;
    let mark = s.mark();
    s.controller_rpc(&pc::ServerRecvObjeTriggerParams {
        trigger_actor: Some(ObjectRef::new(5)),
    });
    s.h.ack();
    assert_eq!(
        s.controller_calls::<social::ClientObjectEventLogMessageParams>(mark),
        [social::ClientObjectEventLogMessageParams {
            err_type: Some(EObjectErrorMessageType::ObjectHasBeenDestoreyed),
        }]
    );
}

// covers: rpc:MMOPlayerState_C.ClientZehirNotify rpc:MMOPlayerState_C.FireTheLight rpc:MMOPlayerState_C.UpdateSwampBigMap
#[tokio::test]
async fn the_swamp_tells_its_poison_and_each_source_that_falls() {
    let rows = DungeonRows {
        monsters: vec![
            monster("SourceA", 1, SOURCE_A, Some("SourceA")),
            monster("SourceB", 2, SOURCE_B, Some("SourceB")),
        ],
        ..DungeonRows::default()
    };
    let mut s = room_with(rows).await;
    let mark = s.mark();
    s.start_dungeon(Vec::new());
    s.h.ack();
    // Told once, however many ticks pass.
    assert_eq!(s.poison(mark), [true]);
    assert_eq!(
        s.h.state_calls_since::<ps::FireTheLightParams>(mark).len(),
        1
    );
    assert_eq!(s.slots_defeated(mark), Vec::<String>::new());

    let mark = s.mark();
    s.kill_body_of(SOURCE_A);
    assert_eq!(s.slots_defeated(mark), ["SourceA"]);
    assert_eq!(s.poison(mark), Vec::<bool>::new(), "a source is left");

    let mark = s.mark();
    s.kill_body_of(SOURCE_B);
    assert_eq!(s.slots_defeated(mark), ["SourceB"]);
    assert_eq!(s.poison(mark), [false]);
    assert!(
        s.h.state_calls_since::<ps::FireTheLightParams>(mark)
            .is_empty()
    );
}

// covers: rpc:MMOPlayerState_C.kalebWidget rpc:MMOPlayerState_C.kalebWidgetRemove
#[tokio::test]
async fn the_window_waits_for_the_group_until_its_time_is_over() {
    let arena = monster("Arena", 3, WAVE_MONSTER, None);
    let rows = DungeonRows {
        waves: vec![WaveSpawner {
            point: arena.point.clone(),
            times: WaveTimes {
                interval: Duration::from_secs(30),
                break_every: Duration::from_secs(60),
                break_length: Duration::from_secs(10),
                door_after: Duration::from_secs(230),
            },
            waves: vec![arena],
        }],
        ..DungeonRows::default()
    };
    let mut s = room_with(rows).await;
    let me = s.player().character;
    let mark = s.mark();
    s.start_dungeon(vec![member(me, "Present"), member(ABSENT, "Absent")]);
    s.h.ack();
    let windows = s.h.state_calls_since::<ps::KalebWidgetParams>(mark);
    assert_eq!(windows.len(), 1, "shown once while nobody else comes");
    let window = &windows[0];
    let users = window.registered_users.as_deref().unwrap_or_default();
    // `ZoneID` 1 = loaded.
    let marks: Vec<(i32, i32)> = users.iter().map(|u| (u.player_id, u.zone_id)).collect();
    assert_eq!(
        marks,
        [
            (i32::try_from(me.0).unwrap(), 1),
            (i32::try_from(ABSENT.0).unwrap(), 0)
        ]
    );
    // Normal is 0, which the engine does not send.
    assert_eq!(window.difficality, None);
    assert_eq!(window.zone_name_packet, Some(FString::new("L_Dorion")));
    assert!(
        s.h.state_calls_since::<ps::KalebWidgetRemoveParams>(mark)
            .is_empty()
    );

    let mark = s.mark();
    s.h.clock.advance(LOADING_TIME);
    s.h.ack();
    s.h.ack();
    assert_eq!(
        s.h.state_calls_since::<ps::KalebWidgetRemoveParams>(mark)
            .len(),
        1
    );
    assert!(
        s.h.state_calls_since::<ps::KalebWidgetParams>(mark)
            .is_empty()
    );
}
