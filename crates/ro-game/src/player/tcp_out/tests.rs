//! The server events s2c 0x35 announces (P9-492).

use ro_content::event::definition::EventModuleKind;
use ro_db::EventRunId;
use ro_util::{EventId, ZoneId};

use super::ServerEvents;
use crate::event::free_for_all::character_swap::RoomMode;
use crate::event::message::StatusLine;

fn running(event: i32, module: EventModuleKind) -> StatusLine {
    StatusLine {
        event: EventId(event),
        name: format!("event {event}"),
        zone: Some(ZoneId(7000)),
        ends: None,
        module,
        run: EventRunId(1),
        is_listed: true,
    }
}

// Row P9-492.
#[test]
fn a_running_castle_war_sets_the_castle_war_flag() {
    let base = ServerEvents::default();
    assert!(
        !base.with_running(&[]).castle_war,
        "vacuum guard: nothing runs"
    );
    let others = [
        running(1, EventModuleKind::TeamWar),
        running(2, EventModuleKind::Deathmatch),
    ];
    assert_eq!(
        base.with_running(&others),
        base,
        "other events change nothing"
    );
    let war = [
        running(1, EventModuleKind::TeamWar),
        running(-23, EventModuleKind::CastleWar),
    ];
    assert_eq!(
        base.with_running(&war),
        ServerEvents {
            castle_war: true,
            ..base
        }
    );
}

// Row P9-492.
#[test]
fn the_flag_falls_with_the_end_of_the_war_but_not_a_configured_one() {
    let war = [running(-23, EventModuleKind::CastleWar)];
    let during = ServerEvents::default().with_running(&war);
    assert!(during.castle_war);
    // The director's next status no longer lists the war: the next entry hears none.
    assert!(!ServerEvents::default().with_running(&[]).castle_war);
    let configured = ServerEvents {
        castle_war: true,
        global_server: true,
        ..ServerEvents::default()
    };
    assert_eq!(configured.with_running(&[]), configured);
}

/// C8 sweep: in a room of a Snowball War the zone announces the snow war mode and the snowball set, in a death
/// match room the death match mode and the round's set; outside a room nothing changes, and a room without
/// prepared characters keeps the configured preset.
#[test]
fn a_room_announces_its_mode_and_set() {
    let base = ServerEvents::default();
    assert_eq!(base.with_room(None), base);
    let snow = base.with_room(Some(RoomMode {
        snow_war: true,
        preset: Some(3),
    }));
    assert_eq!(
        snow,
        ServerEvents {
            snow_war: true,
            death_match_preset: Some(3),
            ..base
        }
    );
    let death_match = base.with_room(Some(RoomMode {
        snow_war: false,
        preset: Some(2),
    }));
    assert!(death_match.death_match && !death_match.snow_war);
    assert_eq!(death_match.death_match_preset, Some(2));
    let configured = ServerEvents {
        death_match_preset: Some(1),
        ..base
    };
    let own = configured.with_room(Some(RoomMode {
        snow_war: false,
        preset: None,
    }));
    assert!(own.death_match);
    assert_eq!(own.death_match_preset, Some(1));
}
