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

/// The level of the Sevenfold zone 7500 (`ro-import level-spawner`, event −11).
const SEVENFOLD_LEVEL: &str = "/Game/Maps/SevenFold/L_SevenFold";

fn seventh(id: i64) -> ro_util::CharacterId {
    ro_util::CharacterId(id)
}

/// P11-098, punishment kind 29: who enters the Sevenfold zone follows the doors of the machine (PN 11.0.0, PN 15.0.0),
/// a Sevenfold punishment keeps the player out, and once everybody may enter, the service counts the players of each
/// nation inside, so the larger nation stays within 20 percent of the other (PN 12.0.0). A player that leaves frees its
/// place; a player asking again does not count itself.
#[test]
fn the_sevenfold_doors_count_each_nation_inside() {
    use crate::event::sevenfold::EntryRefusal;
    use ro_content::Nation;
    use ro_util::ClanId;

    let lions = Some(ClanId(7));
    let wolves = Some(ClanId(8));
    let mut events = WorldEvents::default();
    assert_eq!(
        events.sevenfold_entry(seventh(1), lions, Nation::Elmorad, false, at(0)),
        Err(EntryRefusal::Closed),
        "no occurrence"
    );
    events.begin(RunTicket(1), &sevenfold(), CastleOwner::default(), at(0));
    assert_eq!(
        events.sevenfold_entry(seventh(1), lions, Nation::Elmorad, false, at(MINUTE)),
        Err(EntryRefusal::Closed),
        "the monument stands"
    );
    let owner = Owner {
        clan: lions,
        nation: Nation::Elmorad,
    };
    assert!(events.monument_fell(owner, "Lions".to_owned(), at(10 * MINUTE)));
    let clan_minutes = at(11 * MINUTE);
    assert_eq!(
        events.sevenfold_entry(seventh(1), lions, Nation::Elmorad, false, clan_minutes),
        Ok(())
    );
    assert_eq!(
        events.sevenfold_entry(seventh(2), wolves, Nation::Elmorad, false, clan_minutes),
        Err(EntryRefusal::OwnerClanOnly)
    );
    assert_eq!(
        events.sevenfold_entry(seventh(3), lions, Nation::Elmorad, true, clan_minutes),
        Err(EntryRefusal::Punished),
        "kind 29"
    );
    // Everybody from minute 10 after the fall: Elmorad 1 inside (character 1).
    let open = at(21 * MINUTE);
    assert_eq!(
        events.sevenfold_entry(seventh(10), None, Nation::Karus, false, open),
        Ok(()),
        "Karus 0 against Elmorad 1"
    );
    assert_eq!(
        events.sevenfold_entry(seventh(4), wolves, Nation::Elmorad, false, open),
        Ok(()),
        "Elmorad 1 against Karus 1"
    );
    assert_eq!(
        events.sevenfold_entry(seventh(5), None, Nation::Elmorad, false, open),
        Err(EntryRefusal::NationIsLarger),
        "a third Elmorad against one Karus is more than 20 percent"
    );
    assert_eq!(
        events.sevenfold_entry(seventh(1), lions, Nation::Elmorad, false, open),
        Ok(()),
        "character 1 asks again and does not count itself"
    );
    events.sevenfold_left(seventh(4));
    assert_eq!(
        events.sevenfold_entry(seventh(5), None, Nation::Elmorad, false, open),
        Ok(()),
        "character 4 left: Elmorad 1 against Karus 1"
    );
    events.begin(
        RunTicket(2),
        &sevenfold(),
        CastleOwner::default(),
        at(200 * MINUTE),
    );
    assert!(events.monument_fell(owner, "Lions".to_owned(), at(201 * MINUTE)));
    events.advance(at(211 * MINUTE));
    assert_eq!(
        events.sevenfold_entry(seventh(6), None, Nation::Karus, false, at(211 * MINUTE)),
        Ok(()),
        "a new occurrence begins with nobody inside"
    );
}

/// The status the instances are told names the occurrence's level, and only there, from the monument's wait to the end of
/// the last door, does the instance ask for its players' places; a cancelled one asks nothing.
#[test]
fn the_sevenfold_view_guards_its_own_level_while_it_runs() {
    let mut events = WorldEvents::default();
    let definition = EventDefinition {
        level_path: Some(SEVENFOLD_LEVEL.to_owned()),
        ..sevenfold()
    };
    events.begin(RunTicket(1), &definition, CastleOwner::default(), at(0));
    let view = events.sevenfold().unwrap();
    assert_eq!(view.level_path.as_deref(), Some(SEVENFOLD_LEVEL));
    assert!(view.guards(SEVENFOLD_LEVEL), "the monument stands");
    assert!(!view.guards(CASTLE_LEVEL), "another level");
    events.advance(at(30 * MINUTE));
    assert_eq!(state(&events), Some(ESevenFoldState::Cancelled));
    assert!(!events.sevenfold().unwrap().guards(SEVENFOLD_LEVEL));
    events.begin(
        RunTicket(2),
        &sevenfold(),
        CastleOwner::default(),
        at(MINUTE),
    );
    assert!(
        !events.sevenfold().unwrap().guards(SEVENFOLD_LEVEL),
        "an occurrence without a level is nowhere"
    );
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
            tax_percent: None,
            maximum_tax_balance: None,
            level_path: Some(CASTLE_LEVEL.to_owned()),
            refused_skills: Vec::new(),
            refused_on_war_objects: Vec::new(),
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

/// PN 12.0.0: the clan that holds the castle defends it with its ally. The view names the holder's alliance for the
/// sides of the room, and the winner's alliance is known when the war is over, so the new owner keeps its ally.
#[test]
fn the_holders_alliance_is_shown_and_the_winners_is_kept() {
    let allied = |id: i32, leader: i32| {
        Some((
            WarClan {
                id: ro_util::ClanId(id),
                alliance: Some(ro_util::ClanId(leader)),
                place: Some(1),
            },
            format!("Clan{id}"),
        ))
    };
    let mut events = WorldEvents::default();
    assert_eq!(
        events.war_alliance_of(ro_util::ClanId(1)),
        None,
        "vacuum guard: no war"
    );
    events.begin(RunTicket(9), &castle_war(), CastleOwner::default(), at(0));
    events.war_entry(allied(1, 1), false, at(0)).unwrap();
    events.war_entry(allied(3, 1), false, at(0)).unwrap();
    events.war_entry(clan(2, 2), false, at(0)).unwrap();
    events.advance(at(10 * MINUTE));
    assert_eq!(
        events.castle_war().unwrap().holder_alliance,
        None,
        "nobody holds it"
    );
    assert!(events.crystal_destroyed(ro_util::ClanId(1), at(12 * MINUTE)));
    assert!(
        !events.crystal_destroyed(ro_util::ClanId(3), at(13 * MINUTE)),
        "its ally takes nothing from it"
    );
    let view = events.castle_war().unwrap();
    assert_eq!(view.holder_alliance, Some(ro_util::ClanId(1)));
    events.advance(at(42 * MINUTE));
    assert_eq!(
        events.war_over().map(|(_, _, _, end)| end),
        Some(WarEnd::Decided(Some(ro_util::ClanId(1))))
    );
    assert_eq!(
        events.war_alliance_of(ro_util::ClanId(1)),
        Some(ro_util::ClanId(1))
    );
    assert_eq!(events.war_alliance_of(ro_util::ClanId(2)), None);
}

/// Review event-3: the castle row names clan 1's alliance 1, but clan 1's players come without an ally. Clan 3, of
/// alliance 1 and without a place in the ranking, came in first on the owner's side; it is put out once, when they
/// arrive. Vacuum guard: nothing before, and nothing without a war.
#[test]
fn a_former_ally_outside_the_ranking_is_put_out_when_the_owner_arrives() {
    let entering = |id: i32, alliance: Option<i32>, place: Option<u32>| {
        Some((
            WarClan {
                id: ro_util::ClanId(id),
                alliance: alliance.map(ro_util::ClanId),
                place,
            },
            format!("Clan{id}"),
        ))
    };
    let mut events = WorldEvents::default();
    assert_eq!(events.war_put_out(), [], "no war");
    let owner = CastleOwner {
        clan: Some(ro_util::ClanId(1)),
        alliance: Some(1),
    };
    events.begin(RunTicket(9), &castle_war(), owner, at(0));
    events
        .war_entry(entering(3, Some(1), None), false, at(0))
        .unwrap();
    assert_eq!(events.war_put_out(), [], "it came in on the owner's side");
    events
        .war_entry(entering(1, None, None), false, at(MINUTE))
        .unwrap();
    assert_eq!(events.war_put_out(), [ro_util::ClanId(3)]);
    assert_eq!(events.war_put_out(), [], "told once");
    assert_eq!(
        events.war_entry(entering(3, Some(1), None), false, at(MINUTE)),
        Err(WarRefusal::Rank)
    );
}

/// K425 (b), K424 (5): the clan that holds the castle disbands during the war: the castle is free, and the clans of
/// its side outside the ranking are put out once. Vacuum guards: nothing without a war, and nothing for the disband of
/// another clan.
#[test]
fn the_owners_disband_frees_the_castle_and_puts_out_its_side() {
    let entering = |id: i32, alliance: Option<i32>, place: Option<u32>| {
        Some((
            WarClan {
                id: ro_util::ClanId(id),
                alliance: alliance.map(ro_util::ClanId),
                place,
            },
            format!("Clan{id}"),
        ))
    };
    let mut events = WorldEvents::default();
    assert!(!events.war_owner_disbanded(ro_util::ClanId(1)), "no war");
    let owner = CastleOwner {
        clan: Some(ro_util::ClanId(1)),
        alliance: Some(1),
    };
    events.begin(RunTicket(9), &castle_war(), owner, at(0));
    events
        .war_entry(entering(1, Some(1), None), false, at(0))
        .unwrap();
    events
        .war_entry(entering(3, Some(1), None), false, at(0))
        .unwrap();
    events
        .war_entry(entering(4, None, Some(1)), false, at(0))
        .unwrap();
    assert_eq!(events.war_put_out(), [], "the owner's side came in");
    assert!(
        !events.war_owner_disbanded(ro_util::ClanId(4)),
        "not the owner"
    );
    assert_eq!(events.war_put_out(), [], "vacuum guard: nobody out");
    assert!(events.war_owner_disbanded(ro_util::ClanId(1)));
    assert_eq!(
        events.war_put_out(),
        [ro_util::ClanId(1), ro_util::ClanId(3)],
        "the disbanded clan and its former ally, both without a place"
    );
    assert!(
        !events.war_owner_disbanded(ro_util::ClanId(1)),
        "the castle has no owner any more"
    );
    assert_eq!(
        events.war_entry(entering(3, Some(1), None), false, at(MINUTE)),
        Err(WarRefusal::Rank)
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
        // The boss's delay is a setting of its own (content 0985).
        preparation_minutes: None,
        config: EventConfig::FiveClan(FiveClanConfig {
            maximum_clans: NonZeroU8::new(5).unwrap(),
            nation_places: NonZeroU8::new(1).unwrap(),
            clan_seats: NonZeroU16::new(5).unwrap(),
            crystal_losses: NonZeroU8::new(3).unwrap(),
            out_hours: NonZeroU16::new(5).unwrap(),
            crystal_npc_id: 4317,
            death_rights: None,
            boss_npc_id: 21005,
            closed_below_percent: 50,
            last_clan_below_percent: 20,
            dead_out_seconds: NonZeroU16::new(120).unwrap(),
            boss_delay_seconds: [300, 420],
            boss_respawn_hours: NonZeroU16::new(72).unwrap(),
            boss_spawn_group: "L_ClanBoss_5v5/titan_boss".to_owned(),
            refused_skills: Vec::new(),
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

/// The run of a Five Clan definition begins its fight; the first clan of each nation's ranking takes a base, the second
/// of a ranking is put out (PN 12.0.1), and the instances learn the zone, the crystal, the boss and the clans by base.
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
        events.five_clan_entry(fighter(7), entrant(7, 1), false, at(MINUTE)),
        Ok(1)
    );
    assert_eq!(
        events.five_clan_entry(fighter(8), entrant(8, 1), false, at(MINUTE)),
        Ok(2)
    );
    assert_eq!(
        events.five_clan_entry(fighter(9), entrant(9, 2), false, at(MINUTE)),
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
/// with the clan as the winner; deaths are counted and put nobody out (F20957: no death limit).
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
            .five_clan_entry(ro_util::CharacterId(800 + n), entrant(8, 1), false, at(0))
            .unwrap();
    }
    assert_eq!(
        events.five_clan_boss(40, at(MINUTE)),
        None,
        "the preparation runs"
    );
    assert_eq!(events.five_clan_death(fighter(7), at(MINUTE)), None);
    events.advance(at(10 * MINUTE));
    for deaths in 1..=6 {
        let count = events.five_clan_death(fighter(7), at(11 * MINUTE)).unwrap();
        assert_eq!((count.deaths, count.is_out), (deaths, false));
    }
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
    assert!(view.out_characters.is_empty(), "no death limit");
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

/// F20957: the boss of a run appears between 5 and 7 minutes after the map opens, drawn for that run only; PN 10.0.4: a
/// boss slain in one run is not due in the next run within 72 hours.
#[test]
fn the_boss_comes_late_and_stays_slain_into_the_next_run() {
    use rand::SeedableRng;
    use rand::rngs::Xoshiro256PlusPlus;

    let mut rng = Xoshiro256PlusPlus::seed_from_u64(3);
    let mut events = WorldEvents::default();
    events.begin(RunTicket(9), &five_clan(), CastleOwner::default(), at(0));
    events.draw_five_clan_boss(RunTicket(8), &mut rng);
    events
        .five_clan_entry(fighter(7), entrant(7, 1), false, at(0))
        .unwrap();
    events.advance(at(5 * MINUTE));
    assert!(
        events.five_clan(at(5 * MINUTE)).unwrap().boss_due,
        "undrawn (another run's draw): the shortest delay"
    );
    let mut events = WorldEvents::default();
    events.begin(RunTicket(9), &five_clan(), CastleOwner::default(), at(0));
    events.draw_five_clan_boss(RunTicket(9), &mut rng);
    events
        .five_clan_entry(fighter(7), entrant(7, 1), false, at(0))
        .unwrap();
    events.advance(at(5 * MINUTE - 1));
    assert!(!events.five_clan(at(5 * MINUTE - 1)).unwrap().is_fighting);
    events.advance(at(7 * MINUTE));
    assert!(events.five_clan(at(7 * MINUTE)).unwrap().boss_due);
    assert!(events.five_clan_boss_died(Some(ro_util::ClanId(7)), at(8 * MINUTE)));
    events.end(RunTicket(9));
    // The next run, a day later: the boss is not back.
    let day = 24 * 60 * MINUTE;
    events.begin(RunTicket(10), &five_clan(), CastleOwner::default(), at(day));
    events
        .five_clan_entry(fighter(7), entrant(7, 1), false, at(day))
        .unwrap();
    events.advance(at(day + 7 * MINUTE));
    let view = events.five_clan(at(day + 7 * MINUTE)).unwrap();
    assert!(view.is_fighting && !view.boss_due);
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

/// BATCH18-G (RE 15cb255dc): the gate window's travel asks the same doors as an arrival and names the occurrence's zone;
/// it counts nobody inside, so whoever travels takes its place only on its arrival.
#[test]
fn the_gate_travel_asks_the_doors_and_names_the_zone() {
    use crate::event::sevenfold::EntryRefusal;
    use ro_content::Nation;
    use ro_util::{ClanId, ZoneId};

    let lions = Some(ClanId(7));
    let wolves = Some(ClanId(8));
    let zone = ZoneId(7500);
    let mut events = WorldEvents::default();
    assert_eq!(
        events.sevenfold_travel(seventh(1), lions, Nation::Elmorad, false, at(0)),
        Err(EntryRefusal::Closed),
        "no occurrence"
    );
    let definition = EventDefinition {
        zone: Some(zone),
        ..sevenfold()
    };
    events.begin(RunTicket(1), &definition, CastleOwner::default(), at(0));
    assert_eq!(
        events.sevenfold_travel(seventh(1), lions, Nation::Elmorad, false, at(MINUTE)),
        Err(EntryRefusal::Closed),
        "the monument stands"
    );
    let owner = Owner {
        clan: lions,
        nation: Nation::Elmorad,
    };
    assert!(events.monument_fell(owner, "Lions".to_owned(), at(10 * MINUTE)));
    let clan_minutes = at(11 * MINUTE);
    assert_eq!(
        events.sevenfold_travel(seventh(1), lions, Nation::Elmorad, false, clan_minutes),
        Ok(zone),
        "vacuum guard: the owner's clan goes in"
    );
    assert_eq!(
        events.sevenfold_travel(seventh(2), wolves, Nation::Elmorad, false, clan_minutes),
        Err(EntryRefusal::OwnerClanOnly)
    );
    assert_eq!(
        events.sevenfold_travel(seventh(3), lions, Nation::Elmorad, true, clan_minutes),
        Err(EntryRefusal::Punished)
    );
    // Everybody: two Elmorad travelled, but none arrived, so a Karus and an Elmorad still find the doors open.
    let open = at(21 * MINUTE);
    assert_eq!(
        events.sevenfold_travel(seventh(4), None, Nation::Elmorad, false, open),
        Ok(zone)
    );
    assert_eq!(
        events.sevenfold_entry(seventh(10), None, Nation::Karus, false, open),
        Ok(()),
        "the travels counted nobody"
    );
    // An occurrence that names no zone has nowhere to go.
    events.begin(
        RunTicket(2),
        &sevenfold(),
        CastleOwner::default(),
        at(200 * MINUTE),
    );
    assert!(events.monument_fell(owner, "Lions".to_owned(), at(201 * MINUTE)));
    assert_eq!(
        events.sevenfold_travel(seventh(1), lions, Nation::Elmorad, false, at(202 * MINUTE)),
        Err(EntryRefusal::Closed)
    );
}
