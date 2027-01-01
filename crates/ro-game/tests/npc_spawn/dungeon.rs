//! A dungeon's room (Phase 7 Task 11a): the monsters of its difficulty, the final boss after the last of
//! them, and the word to the desk when it is dead.

use ro_content::event::dungeon::{
    DungeonDifficultyRow, DungeonFeatureRow, DungeonMonster, DungeonRow, DungeonRows, WaveSpawner,
    WaveTimes,
};
use ro_game::event::dungeon::port::{DungeonDesk, DungeonInput, DungeonRequest, DungeonStart};
use ro_game::instance::InstanceInput;
use ro_game::world::RoomKey;

use super::*;

const ZONE: ZoneId = ZoneId(common::DORION);
const ROOM: RoomKey = RoomKey {
    zone: ZONE,
    room: 4,
};
const HARD: u8 = 1;

fn monster(slot: &str, n: u16, difficulty: u8, npc: NpcId, count: u16) -> DungeonMonster {
    let point = field(slot, n, Vec::new());
    DungeonMonster {
        point: point.id,
        placement: point.placement,
        radius_cm: point.radius_cm,
        is_final_boss: false,
        is_held: false,
        source: None,
        difficulty: Some(difficulty),
        npc,
        count,
        corpse_ms: 1_000,
    }
}

fn final_boss(difficulty: u8) -> DungeonMonster {
    DungeonMonster {
        is_final_boss: true,
        ..monster("Final", 9, difficulty, BOSS, 1)
    }
}

/// Two difficulties: the easy one spawns [`MONSTER`], the hard one [`OTHER_MONSTER`].
fn monsters() -> Vec<DungeonMonster> {
    vec![
        monster("A", 1, 0, MONSTER, 5),
        monster("A", 1, HARD, OTHER_MONSTER, 2),
        monster("B", 2, HARD, OTHER_MONSTER, 1),
        final_boss(0),
        final_boss(HARD),
    ]
}

struct Dungeon {
    w: World,
    desk: DungeonDesk,
    told: mpsc::Receiver<DungeonRequest>,
}

/// The room of `difficulty`, one tick after its start; the first tick reads what it is.
fn dungeon(
    monsters: Vec<DungeonMonster>,
    ready: &[NpcId],
    difficulty: u8,
    queue: usize,
) -> Dungeon {
    dungeon_with(monsters, Vec::new(), ready, difficulty, queue)
}

fn dungeon_with(
    monsters: Vec<DungeonMonster>,
    waves: Vec<WaveSpawner>,
    ready: &[NpcId],
    difficulty: u8,
    queue: usize,
) -> Dungeon {
    let rows = DungeonRows {
        dungeons: vec![DungeonRow {
            zone: ZONE,
            title: "A dungeon".to_owned(),
            maximum_players: [1, 0, 0, 0],
        }],
        difficulties: (0..=1)
            .map(|difficulty| DungeonDifficultyRow {
                zone: ZONE,
                difficulty,
                level_range: "1-85".to_owned(),
            })
            .collect(),
        features: vec![DungeonFeatureRow {
            zone: ZONE,
            feature_list: "HardDungeonFeatures".to_owned(),
            feature_text: "160% XP Bonus".to_owned(),
        }],
        monsters,
        waves,
    };
    let mut w = World::of(content(Vec::new(), ready).dungeons(rows));
    let (desk, told) = mpsc::channel(queue);
    let start = DungeonStart {
        room: ROOM,
        level_path: common::DORION_LEVEL.to_owned(),
        difficulty,
        roster: Vec::new(),
    };
    for input in [
        DungeonInput::Connect(desk.clone()),
        DungeonInput::Start(start),
    ] {
        w.inbound
            .try_send(InstanceInput::Dungeon(Box::new(input)))
            .unwrap();
    }
    w.tick_at(ms(33));
    assert!(w.npcs().is_empty(), "the bodies come with the next tick");
    w.tick_at(ms(66));
    Dungeon { w, desk, told }
}

fn templates(w: &World) -> Vec<NpcId> {
    w.alive()
        .into_iter()
        .map(|key| w.npc(key).template)
        .collect()
}

#[test]
fn spawner_uses_the_difficulty_index() {
    let ready = [MONSTER, OTHER_MONSTER, BOSS];
    let easy = dungeon(monsters(), &ready, 0, 4);
    assert_eq!(templates(&easy.w), [MONSTER; 5]);
    let hard = dungeon(monsters(), &ready, HARD, 4);
    assert_eq!(templates(&hard.w), [OTHER_MONSTER; 3]);
}

#[test]
fn final_boss_appears_once_and_its_death_is_told_once() {
    let mut d = dungeon(monsters(), &[MONSTER, OTHER_MONSTER, BOSS], HARD, 4);
    let bodies = d.w.alive();
    for (killed, body) in (1_u64..).zip(bodies) {
        assert!(!templates(&d.w).contains(&BOSS), "after {killed} deaths");
        d.w.kill(body);
        d.w.tick_at(ms(100 * killed));
    }
    assert_eq!(templates(&d.w), [BOSS]);
    // Nobody respawns, and no second boss comes.
    d.w.tick_at(secs(3_600));
    assert_eq!(templates(&d.w), [BOSS]);
    assert!(d.told.try_recv().is_err(), "not finished yet");
    let boss = d.w.alive()[0];
    d.w.kill(boss);
    d.w.tick_at(secs(3_601));
    assert_eq!(
        d.told.try_recv().unwrap(),
        DungeonRequest::Finished { room: ROOM }
    );
    d.w.tick_at(secs(3_700));
    assert!(d.told.try_recv().is_err(), "told once");
    assert_eq!(templates(&d.w), []);
}

#[test]
fn a_monster_that_cannot_be_spawned_does_not_keep_the_boss_away() {
    // The easy monster has no combat values: what is left of the difficulty is the boss.
    let d = dungeon(monsters(), &[OTHER_MONSTER, BOSS], 0, 4);
    assert_eq!(templates(&d.w), [BOSS]);
}

/// A switched-off slot the room brings itself (RE P9-015), in the easy difficulty.
fn held(slot: &str, n: u16, npc: NpcId, count: u16) -> DungeonMonster {
    DungeonMonster {
        is_held: true,
        ..monster(slot, n, 0, npc, count)
    }
}

/// Kills every living body, a tick each, and ticks once more for what the deaths call.
fn kill_everyone(d: &mut Dungeon, at: &mut u64) {
    for body in d.w.alive() {
        d.w.kill(body);
        *at += 100;
        d.w.tick_at(ms(*at));
    }
    *at += 100;
    d.w.tick_at(ms(*at));
}

/// RE P9-015: a `2ndBoss` slot comes only when the boss before it is dead, and once; the final boss after the
/// last of them.
#[test]
fn a_second_boss_comes_after_the_boss_before_it_and_only_once() {
    let monsters = vec![
        monster("A", 1, 0, MONSTER, 2),
        held("2ndBoss", 3, OTHER_MONSTER, 1),
        held("2ndBoss2", 4, OTHER_MONSTER, 2),
        final_boss(0),
    ];
    let mut d = dungeon(monsters, &[MONSTER, OTHER_MONSTER, BOSS], 0, 4);
    assert_eq!(templates(&d.w), [MONSTER; 2], "the held slots wait");
    let mut at = 100;
    kill_everyone(&mut d, &mut at);
    assert_eq!(templates(&d.w), [OTHER_MONSTER], "the first held slot");
    // It comes once: nothing more, and no boss, however long the room waits.
    at = 600_000;
    d.w.tick_at(ms(at));
    assert_eq!(templates(&d.w), [OTHER_MONSTER]);
    kill_everyone(&mut d, &mut at);
    assert_eq!(templates(&d.w), [OTHER_MONSTER; 2], "the second held slot");
    kill_everyone(&mut d, &mut at);
    assert_eq!(templates(&d.w), [BOSS]);
    d.w.tick_at(secs(3_600));
    assert_eq!(templates(&d.w), [BOSS], "no held slot comes again");
    assert!(d.told.try_recv().is_err(), "not finished yet");
    let boss = d.w.alive()[0];
    d.w.kill(boss);
    d.w.tick_at(secs(3_601));
    assert_eq!(
        d.told.try_recv().unwrap(),
        DungeonRequest::Finished { room: ROOM }
    );
}

#[test]
fn a_full_desk_is_told_later() {
    let mut d = dungeon(vec![final_boss(HARD)], &[BOSS], HARD, 1);
    d.desk
        .try_send(DungeonRequest::Finished {
            room: RoomKey { room: 1, ..ROOM },
        })
        .unwrap();
    let boss = d.w.alive()[0];
    d.w.kill(boss);
    d.w.tick_at(ms(200));
    assert!(matches!(
        d.told.try_recv(),
        Ok(DungeonRequest::Finished { room }) if room.room == 1
    ));
    d.w.tick_at(ms(1_100));
    assert!(d.told.try_recv().is_err(), "tried again after a second");
    d.w.tick_at(ms(1_200));
    assert_eq!(
        d.told.try_recv().unwrap(),
        DungeonRequest::Finished { room: ROOM }
    );
}

/// A wave spawner at point 20 of the difficulty [`HARD`]: a wave every 30 s, a break of 10 s each minute.
fn arena(waves: &[(NpcId, u16)]) -> WaveSpawner {
    let seconds = Duration::from_secs;
    let waves: Vec<DungeonMonster> = waves
        .iter()
        .map(|(npc, count)| monster("Arena", 20, HARD, *npc, *count))
        .collect();
    WaveSpawner {
        point: waves[0].point.clone(),
        times: WaveTimes {
            interval: seconds(30),
            break_every: seconds(60),
            break_length: seconds(10),
            door_after: seconds(230),
        },
        waves,
    }
}

#[test]
fn waves_begin_with_the_first_player_in_the_arena_and_an_empty_one_goes_on() {
    // The second wave has no combat values.
    let missing = NpcId(1);
    let waves = arena(&[(MONSTER, 2), (missing, 3), (OTHER_MONSTER, 1)]);
    let ready = [MONSTER, OTHER_MONSTER, BOSS];
    let mut d = dungeon_with(monsters(), vec![waves], &ready, HARD, 4);
    let before = d.w.alive().len();
    d.w.tick_at(secs(100));
    assert_eq!(d.w.alive().len(), before, "nobody is in the arena");

    let mut player = common::player(&common::warrior_row(), 1);
    player.unit.position = position(20);
    player.room = Some(ro_game::world::RoomSeat {
        run: ro_db::EventRoomRunId(5),
        key: ROOM,
        event: ro_util::EventId(-1),
        room_type: ro_protocol::enums::RoomType::Event,
        team: None,
        home: ro_game::world::HomePlace {
            zone: ZONE,
            channel: None,
            place: ro_game::world::RoomPlace {
                position: Vec3::ZERO,
                rotation_yaw: 0.0,
            },
        },
    });
    let admission = ro_game::world::AdmissionId::new(1);
    d.w.instance.add_player(player, admission).unwrap();
    d.w.tick_at(secs(101));
    let of_waves = |w: &World| w.alive().len() - before;
    d.w.tick_at(secs(130));
    d.w.tick_at(ms(130_033));
    assert_eq!(of_waves(&d.w), 0, "30 s after the entry");
    d.w.tick_at(secs(131));
    d.w.tick_at(ms(131_033));
    assert_eq!(of_waves(&d.w), 2);
    // The turn after a minute comes at the end of the break, and its wave is left out.
    d.w.tick_at(secs(172));
    d.w.tick_at(ms(172_033));
    assert_eq!(of_waves(&d.w), 2);
    d.w.tick_at(secs(192));
    d.w.tick_at(ms(192_033));
    assert_eq!(of_waves(&d.w), 3);
    // The waves are no points of the run: the final boss waits for the slots.
    assert!(!templates(&d.w).contains(&BOSS));
}
