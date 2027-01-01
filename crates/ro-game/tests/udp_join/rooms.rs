//! A player moved into a room or home from one (Phase 7 Task 4a): what the client is told, and which place
//! every save writes.

use super::*;
use ro_db::{CharacterSnapshot, EventRoomRunId};
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::teleport::gate::TRANSFER_LEAVE_DELAY;
use ro_game::unit::Life;
use ro_game::world::{
    HomePlace, RoomKey, RoomOrder, RoomPlace, RoomSeat, RoomStep, TransferIssued, TransferRefusal,
};
use ro_util::EventId;

const HASH: &str = "0123ABCD-4567EF01-89ABCDEF-01234567";
const HOME: glam::Vec3 = glam::Vec3::new(4_321.0, -1_234.0, 900.0);

type Jobs = mpsc::Receiver<PersistJob>;

async fn joined() -> (Harness, Jobs) {
    let (persist, jobs) = PersistHandle::unattached(std::num::NonZeroUsize::new(16).unwrap());
    let mut h = Harness::with_deps(move |deps| deps.persist = persist).await;
    h.join();
    (h, jobs)
}

fn issued(zone: i32, channel: u16) -> TransferIssued {
    TransferIssued {
        hash: ro_util::credential::TeleportHash::new(HASH.to_owned()),
        zone: ZoneId(zone),
        channel: ChannelNo::new(channel).unwrap(),
        wire_zone: ZoneId(zone),
        address: std::net::SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 42), 2000),
    }
}

fn order(h: &Harness, step: RoomStep) -> InstanceInput {
    InstanceInput::Room(Box::new(RoomOrder {
        character: h.character,
        admission: h.admission,
        step,
    }))
}

/// Puts the player into a room it came to from Lunaskar channel 2.
fn seat(h: &mut Harness) {
    let id = h.instance.player_id(h.character).unwrap();
    h.instance.player_mut(id).unwrap().room = Some(RoomSeat {
        run: EventRoomRunId(5),
        key: RoomKey {
            zone: ZoneId(common::DORION),
            room: 3,
        },
        event: EventId(-12),
        room_type: ro_protocol::enums::RoomType::Event,
        team: None,
        home: HomePlace {
            zone: ZoneId(common::LUNASKAR),
            channel: ChannelNo::new(2),
            place: RoomPlace {
                position: HOME,
                rotation_yaw: 45.0,
            },
        },
    });
}

fn told(h: &Harness, mark: usize) -> bool {
    h.rpcs_since(mark)
        .iter()
        .any(|(_, name, ..)| *name == "TeleportUserSucces")
}

fn final_save(jobs: &mut Jobs) -> CharacterSnapshot {
    loop {
        if let PersistJob::FinalSave { snapshot, .. } = jobs.try_recv().expect("a final save") {
            return snapshot;
        }
    }
}

fn leave_after_the_delay(h: &mut Harness) {
    h.clock.advance(TRANSFER_LEAVE_DELAY);
    h.tick();
    h.tick();
    assert_eq!(h.instance.player_id(h.character), None, "left");
}

#[tokio::test]
async fn the_way_into_a_room_saves_the_place_the_player_leaves() {
    let (mut h, mut jobs) = joined().await;
    let id = h.instance.player_id(h.character).unwrap();
    let here = h.instance.player(id).unwrap().player.unit.position;
    let mark = h.mark();
    let enter = order(&h, RoomStep::Enter(issued(17_000, 1)));
    h.input(enter);
    assert!(told(&h, mark), "the client is sent to the room");
    leave_after_the_delay(&mut h);
    let saved = final_save(&mut jobs);
    assert_eq!(saved.zone_id, common::DORION, "never the room");
    assert_eq!(saved.position, here);
}

#[tokio::test]
async fn an_order_into_a_room_is_dropped_while_the_player_moves_or_is_dead() {
    let (mut h, _jobs) = joined().await;
    let id = h.instance.player_id(h.character).unwrap();
    h.instance.player_mut(id).unwrap().unit.life = Life::Dead {
        since: h.clock.now(),
    };
    let mark = h.mark();
    let enter = order(&h, RoomStep::Enter(issued(17_000, 1)));
    h.input(enter);
    assert!(!told(&h, mark));
    assert!(!h.instance.player(id).unwrap().transfer_pending());

    h.instance.player_mut(id).unwrap().unit.life = Life::Alive;
    let first = order(&h, RoomStep::Enter(issued(17_000, 1)));
    h.input(first);
    assert!(h.instance.player(id).unwrap().transfer_pending());
    let mark = h.mark();
    let second = order(&h, RoomStep::Enter(issued(16_500, 1)));
    h.input(second);
    assert!(!told(&h, mark), "the first move stands");
}

#[tokio::test]
async fn save_in_a_room_keeps_the_old_zone() {
    // covers the periodic and the final save alike: both are the player's snapshot
    let (mut h, mut jobs) = joined().await;
    seat(&mut h);
    let id = h.instance.player_id(h.character).unwrap();
    h.instance.player_mut(id).unwrap().unit.position = glam::Vec3::new(1.0, 2.0, 3.0);
    let snapshot = h.instance.player(id).unwrap().player.snapshot();
    assert_eq!(snapshot.zone_id, common::LUNASKAR);
    assert_eq!(snapshot.channel, Some(2));
    assert_eq!(snapshot.position, HOME);
    assert_eq!(snapshot.rotation_yaw, 45.0);
    // The connection is lost inside the room.
    h.input(InstanceInput::PlayerLeave {
        character: h.character,
        admission: h.admission,
        reason: LeaveReason::Disconnected,
    });
    let saved = final_save(&mut jobs);
    assert_eq!(saved.zone_id, common::LUNASKAR);
    assert_eq!(saved.channel, Some(2));
    assert_eq!(saved.position, HOME);
}

#[tokio::test]
async fn dead_player_returns_alive() {
    let (mut h, mut jobs) = joined().await;
    seat(&mut h);
    let id = h.instance.player_id(h.character).unwrap();
    let player = h.instance.player_mut(id).unwrap();
    player.unit.life = Life::Dead {
        since: h.clock.now(),
    };
    player.unit.health = 0;
    let full = player.unit.max_health;
    assert!(full > 0);
    let mark = h.mark();
    let home = order(
        &h,
        RoomStep::Return {
            issued: issued(common::LUNASKAR, 1),
            place: RoomPlace {
                position: HOME,
                rotation_yaw: 45.0,
            },
        },
    );
    h.input(home);
    assert!(told(&h, mark));
    leave_after_the_delay(&mut h);
    let saved = final_save(&mut jobs);
    assert_eq!(saved.health, full);
    // The channel World found, which need not be the old one.
    assert_eq!((saved.zone_id, saved.channel), (common::LUNASKAR, Some(1)));
    assert_eq!(saved.position, HOME);
}

#[tokio::test]
async fn a_player_no_zone_takes_is_disconnected_alive_at_its_old_place() {
    let (mut h, mut jobs) = joined().await;
    seat(&mut h);
    let id = h.instance.player_id(h.character).unwrap();
    let player = h.instance.player_mut(id).unwrap();
    player.unit.life = Life::Dead {
        since: h.clock.now(),
    };
    player.unit.health = 0;
    let full = player.unit.max_health;
    let out = order(&h, RoomStep::Disconnect(TransferRefusal::ChannelsFull));
    h.input(out);
    h.tick();
    assert_eq!(h.instance.player_id(h.character), None);
    let saved = final_save(&mut jobs);
    assert_eq!(saved.health, full);
    assert_eq!((saved.zone_id, saved.channel), (common::LUNASKAR, Some(2)));
    assert_eq!(saved.position, HOME);
}

#[tokio::test]
async fn who_dies_on_the_way_home_or_with_the_room_is_saved_alive() {
    for shutdown in [false, true] {
        let (mut h, mut jobs) = joined().await;
        seat(&mut h);
        let id = h.instance.player_id(h.character).unwrap();
        if !shutdown {
            let home = order(
                &h,
                RoomStep::Return {
                    issued: issued(common::LUNASKAR, 1),
                    place: RoomPlace {
                        position: HOME,
                        rotation_yaw: 45.0,
                    },
                },
            );
            h.input(home);
        }
        let player = h.instance.player_mut(id).unwrap();
        player.unit.life = Life::Dead {
            since: h.clock.now(),
        };
        player.unit.health = 0;
        let full = player.unit.max_health;
        if shutdown {
            h.input(InstanceInput::Shutdown);
        } else {
            leave_after_the_delay(&mut h);
        }
        let saved = final_save(&mut jobs);
        assert_eq!(saved.health, full, "shutdown: {shutdown}");
        assert_eq!(saved.zone_id, common::LUNASKAR);
        assert_eq!(saved.position, HOME);
    }
}

#[tokio::test]
async fn who_loses_the_connection_dead_comes_back_dead() {
    let (mut h, mut jobs) = joined().await;
    seat(&mut h);
    let id = h.instance.player_id(h.character).unwrap();
    let player = h.instance.player_mut(id).unwrap();
    player.unit.life = Life::Dead {
        since: h.clock.now(),
    };
    player.unit.health = 0;
    h.input(InstanceInput::PlayerLeave {
        character: h.character,
        admission: h.admission,
        reason: LeaveReason::Disconnected,
    });
    assert_eq!(final_save(&mut jobs).health, 0);
}
