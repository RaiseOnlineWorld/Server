#![allow(clippy::unwrap_used, reason = "tests")]

use std::collections::BTreeMap;
use std::num::NonZeroU16;

use ro_content::ValueStatus;
use ro_content::event::config::{EventConfig, SevenfoldConfig};
use ro_content::event::definition::{EventDefinition, EventModuleKind, RunMode};
use ro_protocol::enums::{ECastleDefenseWarStatement, ESevenFoldState};
use ro_util::EventId;

use super::*;
use crate::event::castle_war::war::{WarClan, WarEnd, WarRefusal};

const START: i64 = 1_797_000_000;
const MINUTE: i64 = 60;

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(START + seconds).unwrap()
}

fn sevenfold() -> EventDefinition {
    EventDefinition {
        id: EventId(-11),
        code: "sevenfold".to_owned(),
        name: "Sevenfold".to_owned(),
        module: EventModuleKind::Sevenfold,
        room_type: None,
        zone: None,
        level_path: None,
        run_mode: RunMode::Attach,
        minimum_level: Some(84),
        maximum_level: Some(85),
        minimum_battle_point: None,
        duration_minutes: Some(120),
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: None,
        priority: 0,
        exclusive_group: None,
        rule_override: BTreeMap::new(),
        config: EventConfig::Sevenfold(SevenfoldConfig {
            monument_minutes: NonZeroU16::new(30).unwrap(),
            owner_clan_minutes: NonZeroU16::new(5).unwrap(),
            owner_nation_minutes: NonZeroU16::new(5).unwrap(),
            nation_excess_percent: 20,
        }),
        is_enabled: true,
        row_status: ValueStatus::Guessed,
        plain_settings: Default::default(),
    }
}

fn state(events: &WorldEvents) -> Option<ESevenFoldState> {
    events.sevenfold().map(|view| view.status.state)
}

#[test]
fn a_sevenfold_run_waits_for_its_monument_and_is_cancelled_when_it_stands() {
    let mut events = WorldEvents::default();
    assert_eq!(state(&events), None, "vacuum guard: nothing ran yet");
    events.begin(RunTicket(1), &sevenfold(), CastleOwner::default(), at(0));
    let view = events.sevenfold().unwrap();
    assert_eq!(view.status.state, ESevenFoldState::WaitingDestroy);
    assert_eq!(view.status.next_change, Some(at(30 * MINUTE)));
    assert_eq!(view.owner_clan_name, "");
    events.advance(at(30 * MINUTE - 1));
    assert_eq!(state(&events), Some(ESevenFoldState::WaitingDestroy));
    events.advance(at(30 * MINUTE));
    assert_eq!(state(&events), Some(ESevenFoldState::Cancelled));
}

#[test]
fn the_end_of_its_run_stops_it_and_another_run_changes_nothing() {
    let mut events = WorldEvents::default();
    events.begin(RunTicket(1), &sevenfold(), CastleOwner::default(), at(0));
    events.end(RunTicket(2));
    assert_eq!(state(&events), Some(ESevenFoldState::WaitingDestroy));
    events.end(RunTicket(1));
    assert_eq!(state(&events), Some(ESevenFoldState::Cancelled));
    // Another kind of event is no world event.
    let mut other = WorldEvents::default();
    let team_war = EventDefinition {
        module: EventModuleKind::TeamWar,
        config: EventConfig::TeamWar(Default::default()),
        ..sevenfold()
    };
    other.begin(RunTicket(3), &team_war, CastleOwner::default(), at(0));
    assert_eq!(state(&other), None);
}

#[test]
fn the_monument_falls_once_to_its_first_hitter_and_the_machine_ends_its_run() {
    use ro_content::Nation;
    use ro_util::ClanId;

    let mut events = WorldEvents::default();
    let lions = Owner {
        clan: Some(ClanId(7)),
        nation: Nation::Elmorad,
    };
    assert!(
        !events.monument_fell(lions, "Lions".to_owned(), at(0)),
        "no occurrence waits"
    );
    events.begin(RunTicket(1), &sevenfold(), CastleOwner::default(), at(0));
    assert_eq!(events.over(), None, "vacuum guard: it runs");
    assert!(events.monument_fell(lions, "Lions".to_owned(), at(10 * MINUTE)));
    let wolves = Owner {
        clan: Some(ClanId(8)),
        nation: Nation::Karus,
    };
    assert!(
        !events.monument_fell(wolves, "Wolves".to_owned(), at(10 * MINUTE + 1)),
        "a second kill in another channel changes nothing"
    );
    let view = events.sevenfold().unwrap();
    assert_eq!(view.status.state, ESevenFoldState::JoinableOnlyOwnerClan);
    assert_eq!(view.status.owner, Some(lions));
    assert_eq!(view.owner_clan_name, "Lions");
    // Clan 5 min, nation 5 min, then everybody until the 120 minutes of the occurrence after the fall are used.
    events.advance(at(15 * MINUTE));
    assert_eq!(
        state(&events),
        Some(ESevenFoldState::JoinableOnlyOwnerNation)
    );
    events.advance(at(20 * MINUTE));
    assert_eq!(state(&events), Some(ESevenFoldState::JoinableAllPlayers));
    events.advance(at(130 * MINUTE));
    assert_eq!(state(&events), Some(ESevenFoldState::Completed));
    assert_eq!(events.over(), Some((RunTicket(1), true)));
}

#[test]
fn a_cancelled_occurrence_ends_its_run_as_cancelled() {
    let mut events = WorldEvents::default();
    events.begin(RunTicket(4), &sevenfold(), CastleOwner::default(), at(0));
    events.advance(at(30 * MINUTE));
    assert_eq!(events.over(), Some((RunTicket(4), false)));
}

/// K399 (1): the castle war's level, an event level of zone 5000.
const CASTLE_LEVEL: &str = "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar";

fn castle_war() -> EventDefinition {
    use std::num::{NonZeroU8, NonZeroU16};

    use ro_content::event::config::CastleWarConfig;

    EventDefinition {
        id: EventId(-23),
        code: "castle_defence_war".to_owned(),
        name: "Castle Defence War".to_owned(),
        module: EventModuleKind::CastleWar,
        zone: Some(ro_util::ZoneId(5000)),
        duration_minutes: Some(60),
        preparation_minutes: Some(10),
        config: EventConfig::CastleWar(CastleWarConfig {
            hold_minutes: NonZeroU16::new(30).unwrap(),
            maximum_clans: NonZeroU8::new(15).unwrap(),
            clan_seats: NonZeroU16::new(30).unwrap(),
            maximum_players: NonZeroU16::new(500).unwrap(),
            tax_share_percent: 3,
            maximum_tax_balance: None,
            level_path: Some(CASTLE_LEVEL.to_owned()),
        }),
        level_path: Some(CASTLE_LEVEL.to_owned()),
        ..sevenfold()
    }
}

fn clan(id: i32, place: u32) -> Option<(WarClan, String)> {
    Some((
        WarClan {
            id: ro_util::ClanId(id),
            alliance: None,
            place: Some(place),
        },
        format!("Clan{id}"),
    ))
}

#[test]
fn a_castle_war_takes_the_first_fifteen_clans_and_puts_out_the_rest() {
    let mut events = WorldEvents::default();
    assert_eq!(
        events.war_entry(clan(1, 1), false, at(0)),
        Err(WarRefusal::Closed),
        "vacuum guard: no war"
    );
    events.begin(RunTicket(9), &castle_war(), CastleOwner::default(), at(0));
    assert_eq!(
        events.war_entry(None, false, at(MINUTE)),
        Err(WarRefusal::NoClan)
    );
    assert_eq!(
        events.war_entry(clan(16, 16), false, at(MINUTE)),
        Err(WarRefusal::Rank)
    );
    assert_eq!(events.war_entry(clan(1, 1), false, at(MINUTE)), Ok(()));
    let view = events.castle_war().unwrap();
    assert_eq!(view.zone, Some(ro_util::ZoneId(5000)));
    assert_eq!(view.level_path.as_deref(), Some(CASTLE_LEVEL), "K399 (1)");
    assert_eq!(
        view.status.statement,
        ECastleDefenseWarStatement::WaitingPrepare
    );
    assert_eq!(view.status.next_change, Some(at(10 * MINUTE)));
}

#[test]
fn the_last_destroyer_owns_the_castle_and_ends_the_run() {
    let mut events = WorldEvents::default();
    events.begin(RunTicket(9), &castle_war(), CastleOwner::default(), at(0));
    events.war_entry(clan(1, 1), false, at(MINUTE)).unwrap();
    events.war_entry(clan(2, 2), false, at(MINUTE)).unwrap();
    events.advance(at(10 * MINUTE));
    assert_eq!(events.war_over(), None, "the fight runs");
    assert!(events.crystal_destroyed(ro_util::ClanId(1), at(20 * MINUTE)));
    assert_eq!(events.castle_war().unwrap().owner_clan_name, "Clan1");
    // A recapture resets the hold; clan 2 holds it until the end of the hour.
    assert!(events.crystal_destroyed(ro_util::ClanId(2), at(45 * MINUTE)));
    events.advance(at(70 * MINUTE));
    assert_eq!(
        events.war_over(),
        Some((
            RunTicket(9),
            EventId(-23),
            Some(ro_util::ZoneId(5000)),
            WarEnd::Decided(Some(ro_util::ClanId(2)))
        ))
    );
    assert_eq!(
        events.castle_war().unwrap().status.statement,
        ECastleDefenseWarStatement::Finished
    );
}

#[test]
fn thirty_minutes_held_win_early() {
    let mut events = WorldEvents::default();
    events.begin(RunTicket(9), &castle_war(), CastleOwner::default(), at(0));
    events.war_entry(clan(1, 1), false, at(0)).unwrap();
    events.advance(at(10 * MINUTE));
    assert!(events.crystal_destroyed(ro_util::ClanId(1), at(12 * MINUTE)));
    events.advance(at(42 * MINUTE));
    assert_eq!(
        events.war_over().map(|(_, _, _, end)| end),
        Some(WarEnd::Decided(Some(ro_util::ClanId(1))))
    );
}

fn five_clan() -> EventDefinition {
    use std::num::NonZeroU8;

    use ro_content::event::config::FiveClanConfig;

    EventDefinition {
        id: EventId(-105),
        code: "five_clan_crystal".to_owned(),
        name: "Five Clan Crystal".to_owned(),
        module: EventModuleKind::FiveClan,
        zone: Some(ro_util::ZoneId(2500)),
        duration_minutes: Some(60),
        preparation_minutes: Some(10),
        config: EventConfig::FiveClan(FiveClanConfig {
            maximum_clans: NonZeroU8::new(5).unwrap(),
            clan_seats: NonZeroU16::new(5).unwrap(),
            crystal_losses: NonZeroU8::new(3).unwrap(),
            out_hours: NonZeroU16::new(5).unwrap(),
            crystal_npc_id: 4317,
            death_rights: NonZeroU8::new(5).unwrap(),
            boss_npc_id: 21005,
            closed_below_percent: 50,
            last_clan_below_percent: 20,
            dead_out_seconds: NonZeroU16::new(120).unwrap(),
            bases: Vec::new(),
        }),
        ..sevenfold()
    }
}

fn entrant(id: i32, place: u32) -> Option<crate::event::five_clan::FiveClanEntrant> {
    Some(crate::event::five_clan::FiveClanEntrant {
        id: ro_util::ClanId(id),
        place: Some(place),
    })
}

/// A character of clan `id`.
fn fighter(id: i32) -> ro_util::CharacterId {
    ro_util::CharacterId(i64::from(id) * 100)
}

/// The run of a Five Clan definition begins its fight; the first five clans take bases, a sixth is put out, and the
/// instances learn the zone, the crystal, the boss and the clans by base.
#[test]
fn a_five_clan_run_seats_the_first_five_clans_on_their_bases() {
    use crate::event::five_clan::FiveClanRefusal;

    let mut events = WorldEvents::default();
    assert_eq!(
        events.five_clan_entry(fighter(1), entrant(1, 1), false, at(0)),
        Err(FiveClanRefusal::Closed),
        "vacuum guard: no fight"
    );
    assert_eq!(events.five_clan(at(0)), None);
    // Another event begins no fight.
    events.begin(RunTicket(8), &castle_war(), CastleOwner::default(), at(0));
    assert_eq!(events.five_clan(at(0)), None);
    events.begin(RunTicket(9), &five_clan(), CastleOwner::default(), at(0));
    assert_eq!(
        events.castle_war().unwrap().zone,
        Some(ro_util::ZoneId(5000))
    );
    assert_eq!(
        events.five_clan_entry(fighter(7), entrant(7, 3), false, at(MINUTE)),
        Ok(1)
    );
    assert_eq!(
        events.five_clan_entry(fighter(8), entrant(8, 1), false, at(MINUTE)),
        Ok(2)
    );
    assert_eq!(
        events.five_clan_entry(fighter(9), entrant(9, 6), false, at(MINUTE)),
        Err(FiveClanRefusal::Rank)
    );
    let view = events.five_clan(at(MINUTE)).unwrap();
    assert!(view.is_running);
    assert_eq!(view.zone, Some(ro_util::ZoneId(2500)));
    assert_eq!(
        (view.crystal_npc, view.boss_npc),
        (ro_util::NpcId(4317), ro_util::NpcId(21005))
    );
    assert_eq!(
        view.bases,
        [(1, ro_util::ClanId(7)), (2, ro_util::ClanId(8))].into()
    );
}

/// The official rules: the boss below 20 % leaves the clan with the most players; its death to that clan ends the run
/// with the clan as the winner; a fifth death puts a character out.
#[test]
fn the_boss_dies_to_the_clan_that_stayed_and_ends_the_run() {
    use crate::event::five_clan::{BossStage, FiveClanEnd};

    let mut events = WorldEvents::default();
    events.begin(RunTicket(9), &five_clan(), CastleOwner::default(), at(0));
    events
        .five_clan_entry(fighter(7), entrant(7, 1), false, at(0))
        .unwrap();
    for n in 0..2 {
        events
            .five_clan_entry(ro_util::CharacterId(800 + n), entrant(8, 2), false, at(0))
            .unwrap();
    }
    assert_eq!(
        events.five_clan_boss(40, at(MINUTE)),
        None,
        "the preparation runs"
    );
    assert_eq!(events.five_clan_death(fighter(7), at(MINUTE)), None);
    events.advance(at(10 * MINUTE));
    for deaths in 1..5 {
        let count = events.five_clan_death(fighter(7), at(11 * MINUTE)).unwrap();
        assert_eq!((count.deaths, count.is_out), (deaths, false));
    }
    assert!(
        events
            .five_clan_death(fighter(7), at(12 * MINUTE))
            .unwrap()
            .is_out
    );
    assert_eq!(
        events.five_clan_boss(45, at(13 * MINUTE)),
        Some(BossStage::Closed)
    );
    assert_eq!(
        events.five_clan_boss(15, at(14 * MINUTE)),
        Some(BossStage::LastClan(ro_util::ClanId(8)))
    );
    assert_eq!(events.five_clan_over(), None, "the boss lives");
    assert!(events.five_clan_boss_died(Some(ro_util::ClanId(8)), at(15 * MINUTE)));
    assert_eq!(
        events.five_clan_over(),
        Some((
            RunTicket(9),
            EventId(-105),
            FiveClanEnd::Decided(Some(ro_util::ClanId(8)))
        ))
    );
    let view = events.five_clan(at(15 * MINUTE)).unwrap();
    assert!(!view.is_running);
    assert_eq!(view.out, [ro_util::ClanId(7)].into());
    assert_eq!(view.out_characters, [fighter(7)].into());
    // The end of its run keeps the last view of a fight that is over.
    events.end(RunTicket(9));
    assert!(events.five_clan(at(16 * MINUTE)).is_some());
}

/// A crystal costs its clan a loss; the third one puts the clan out.
#[test]
fn three_crystals_put_a_clan_out() {
    let mut events = WorldEvents::default();
    events.begin(RunTicket(9), &five_clan(), CastleOwner::default(), at(0));
    events
        .five_clan_entry(fighter(7), entrant(7, 1), false, at(0))
        .unwrap();
    assert_eq!(
        events.five_clan_crystal(1, at(MINUTE)),
        None,
        "the preparation runs"
    );
    events.advance(at(10 * MINUTE));
    for minute in 11..13 {
        assert!(
            !events
                .five_clan_crystal(1, at(minute * MINUTE))
                .unwrap()
                .is_out
        );
    }
    let fall = events.five_clan_crystal(1, at(13 * MINUTE)).unwrap();
    assert_eq!(
        (fall.clan, fall.losses, fall.is_out),
        (ro_util::ClanId(7), 3, true)
    );
    assert_eq!(events.five_clan_over(), None, "the boss decides");
}

/// An operator's stop cuts a running fight short: it is forgotten.
#[test]
fn a_five_clan_run_cut_short_is_forgotten() {
    let mut events = WorldEvents::default();
    events.begin(RunTicket(9), &five_clan(), CastleOwner::default(), at(0));
    events.end(RunTicket(8));
    assert!(events.five_clan(at(0)).is_some(), "another run's end");
    events.end(RunTicket(9));
    assert_eq!(events.five_clan(at(0)), None);
}
