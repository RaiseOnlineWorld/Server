#![allow(clippy::unwrap_used)]

use std::num::{NonZeroU8, NonZeroU32};

use ro_content::ValueStatus;
use ro_content::event::config::EventConfig;
use ro_content::event::definition::{EventModuleKind, RunMode};
use ro_protocol::enums::EPremiumType;
use ro_util::EventId;

use super::*;

/// Levels 79 to 85 and 10,000 battle points.
fn event() -> EventDefinition {
    EventDefinition {
        id: EventId(-9),
        code: "inferno_temple".to_owned(),
        name: "Inferno Temple".to_owned(),
        module: EventModuleKind::TeamWar,
        room_type: None,
        zone: None,
        level_path: None,
        run_mode: RunMode::Instance,
        minimum_level: Some(79),
        maximum_level: Some(85),
        minimum_battle_point: Some(10_000),
        duration_minutes: Some(40),
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: Some(50),
        priority: 0,
        exclusive_group: None,
        rule_override: BTreeMap::new(),
        config: EventConfig::TeamWar(TeamWarConfig::default()),
        is_enabled: true,
        row_status: ValueStatus::Guessed,
        plain_settings: Default::default(),
    }
}

fn settings() -> TeamWarConfig {
    TeamWarConfig {
        minimum_gear_score: NonZeroU32::new(3000),
        premium_types: vec![
            u8::from(EPremiumType::FarmPremium),
            u8::from(EPremiumType::BattlePremium),
        ],
        ..TeamWarConfig::default()
    }
}

fn applicant(id: i64, class: CharacterClass) -> Applicant {
    Applicant {
        character: CharacterId(id),
        class,
        level: 79,
        battle_points: 10_000,
        gear_score: 3000,
        premiums: vec![u8::from(EPremiumType::BattlePremium)],
        is_barred: false,
        occupied: None,
        has_mount: false,
        is_attack_restricted: false,
    }
}

fn check(applicants: &[Applicant]) -> Result<(), RegistrationRefusal> {
    check_registration(&event(), Some(&settings()), true, applicants)
}

#[test]
fn whoever_meets_every_limit_exactly_registers() {
    let mut highest = applicant(2, CharacterClass::Mage);
    highest.level = 85;
    assert_eq!(
        check(&[applicant(1, CharacterClass::Rogue), highest]),
        Ok(())
    );
}

#[test]
fn a_closed_registration_takes_nobody() {
    let one = [applicant(1, CharacterClass::Rogue)];
    let closed = Err(RegistrationRefusal::Closed);
    assert_eq!(check_registration(&event(), None, false, &one), closed);
    assert_eq!(check(&[]), closed);
}

#[test]
fn each_missing_condition_is_named_with_its_character() {
    type Change = fn(&mut Applicant);
    let cases: [(Change, MemberRefusal); 10] = [
        (|a| a.is_barred = true, MemberRefusal::Barred),
        (
            |a| a.occupied = Some(Occupied::Room),
            MemberRefusal::Occupied(Occupied::Room),
        ),
        (
            |a| a.occupied = Some(Occupied::Duel),
            MemberRefusal::Occupied(Occupied::Duel),
        ),
        (
            |a| a.occupied = Some(Occupied::Trade),
            MemberRefusal::Occupied(Occupied::Trade),
        ),
        (
            |a| a.occupied = Some(Occupied::Registered),
            MemberRefusal::Occupied(Occupied::Registered),
        ),
        (|a| a.level = 78, MemberRefusal::Level),
        (|a| a.level = 86, MemberRefusal::Level),
        (|a| a.battle_points = 9_999, MemberRefusal::BattlePoints),
        (|a| a.gear_score = 2_999, MemberRefusal::GearScore),
        (
            |a| a.premiums = vec![u8::from(EPremiumType::ElitePremium)],
            MemberRefusal::Premium,
        ),
    ];
    for (change, why) in cases {
        let mut second = applicant(2, CharacterClass::Mage);
        change(&mut second);
        assert_eq!(
            check(&[applicant(1, CharacterClass::Rogue), second]),
            Err(RegistrationRefusal::Member {
                character: CharacterId(2),
                why
            })
        );
    }
}

#[test]
fn party_without_a_priest_is_refused() {
    use CharacterClass::{Mage, Priest, Rogue, Warrior};
    let mut team = settings();
    team.party = Some(PartyRule {
        maximum_per_class: NonZeroU8::new(2).unwrap(),
        minimum_priests: 1,
        minimum_mages: 1,
    });
    let party = |classes: &[CharacterClass]| {
        let applicants: Vec<Applicant> = (1..)
            .zip(classes)
            .map(|(id, class)| applicant(id, *class))
            .collect();
        check_registration(&event(), Some(&team), true, &applicants)
    };
    let refused = Err(RegistrationRefusal::Classes);
    assert_eq!(party(&[Priest, Mage, Rogue, Warrior, Warrior]), Ok(()));
    assert_eq!(party(&[Mage, Rogue, Warrior]), refused);
    assert_eq!(party(&[Priest, Rogue, Warrior]), refused);
    assert_eq!(party(&[Priest, Mage, Rogue, Rogue, Rogue]), refused);
}

/// F 18698 (Inferno Temple): the server makes the parties by level, so the party rule refuses no registration there:
/// a warrior registers alone.
#[test]
fn where_the_server_makes_the_parties_a_player_registers_alone() {
    let mut team = settings();
    team.party = Some(PartyRule {
        maximum_per_class: NonZeroU8::new(2).unwrap(),
        minimum_priests: 1,
        minimum_mages: 1,
    });
    let alone = [applicant(1, CharacterClass::Warrior)];
    assert_eq!(
        check_registration(&event(), Some(&team), true, &alone),
        Err(RegistrationRefusal::Classes),
        "vacuum guard: the rule refuses a lone warrior"
    );
    team.parties_by_level = true;
    assert_eq!(
        check_registration(&event(), Some(&team), true, &alone),
        Ok(())
    );
    // The other conditions still hold.
    let mut weak = applicant(2, CharacterClass::Warrior);
    weak.gear_score = 2_999;
    assert_eq!(
        check_registration(&event(), Some(&team), true, &[weak]),
        Err(RegistrationRefusal::Member {
            character: CharacterId(2),
            why: MemberRefusal::GearScore
        })
    );
}

#[test]
fn a_character_is_registered_at_one_place_on_the_server() {
    let ids = [CharacterId(1), CharacterId(2)];
    let evening = Registered::Event(RunTicket(7));
    let pool = Registered::DungeonPool {
        zone: ZoneId(9000),
        difficulty: 0,
    };
    let mut book = RegistrationBook::default();
    book.register(&ids[..1], evening).unwrap();
    // Alone at the event, then with a party in a pool: nobody of the party gets in.
    assert_eq!(book.register(&[ids[1], ids[0]], pool), Err(ids[0]));
    assert_eq!(book.place_of(ids[1]), None);
    assert_eq!(book.register(&ids[..1], evening), Err(ids[0]));
    assert_eq!(book.release(ids[0]), Some(evening));
    assert_eq!(book.release(ids[0]), None);
    book.register(&ids, pool).unwrap();
    book.clear(evening);
    assert_eq!(book.place_of(ids[0]), Some(pool));
    book.clear(pool);
    assert_eq!(book.place_of(ids[0]), None);
}

#[test]
fn squad_list_from_the_client_is_not_trusted() {
    let party: Vec<CharacterId> = (1..=5).map(CharacterId).collect();
    assert_eq!(squad_members(&party[..3], 3), Ok(&party[..3]));
    assert_eq!(
        squad_members(&party[..3], 4),
        Err(SquadRefusal::NotTheParty)
    );
    assert_eq!(squad_members(&[], 0), Err(SquadRefusal::NotTheParty));
    assert_eq!(squad_members(&party, 5), Err(SquadRefusal::TooLarge));
}

#[test]
fn a_role_is_a_wish_of_its_class() {
    use CharacterClass::{Mage, Priest, Rogue, Warrior};
    let fitting = |role| {
        [Warrior, Rogue, Mage, Priest]
            .into_iter()
            .filter(|class| role_fits(role, *class))
            .collect::<Vec<_>>()
    };
    assert_eq!(fitting(ESquadPlayerRole::None).len(), 4);
    assert_eq!(fitting(ESquadPlayerRole::Support), [Priest]);
    assert_eq!(fitting(ESquadPlayerRole::RogueArchery), [Rogue]);
    assert_eq!(fitting(ESquadPlayerRole::Attacker), [Warrior, Rogue]);
    assert_eq!(fitting(ESquadPlayerRole::Mage), [Mage]);
    assert_eq!(fitting(ESquadPlayerRole::SquadPlayerRoleMax).len(), 0);
}

/// K390 (3), official guide F 16917: the mount race wants a mount of the rider's own (the event gives none); the
/// other events do not.
#[test]
fn the_mount_race_wants_a_mount() {
    let race = EventDefinition {
        module: EventModuleKind::MountRace,
        ..event()
    };
    let rider = applicant(1, CharacterClass::Warrior);
    assert_eq!(
        check_registration(&race, None, true, std::slice::from_ref(&rider)),
        Err(RegistrationRefusal::Member {
            character: CharacterId(1),
            why: MemberRefusal::NoMount
        })
    );
    let mounted = Applicant {
        has_mount: true,
        ..rider.clone()
    };
    assert_eq!(check_registration(&race, None, true, &[mounted]), Ok(()));
    assert_eq!(check(&[rider]), Ok(()), "a team war asks for no mount");
}

/// PN 2.0.9: a player whose punishment forbids attacks may not register for Crystal Fortress War or Blood Valley;
/// an event without the rule takes it.
#[test]
fn an_attack_restricted_player_is_refused_where_the_event_says_so() {
    let restricted = Applicant {
        is_attack_restricted: true,
        ..applicant(2, CharacterClass::Mage)
    };
    let applicants = [applicant(1, CharacterClass::Rogue), restricted];
    let refusing = TeamWarConfig {
        refuses_attack_restricted: true,
        ..settings()
    };
    assert_eq!(
        check_registration(&event(), Some(&refusing), true, &applicants),
        Err(RegistrationRefusal::Member {
            character: CharacterId(2),
            why: MemberRefusal::AttackRestricted
        })
    );
    // Vacuum guard: the same two register where the event has no such rule.
    assert_eq!(check(&applicants), Ok(()));
}

/// The notice of an event goes only to who may enter it (user 2026-12-31): the lasting rules of a registration
/// decide, what keeps a player busy now and the database's bars do not.
#[test]
fn the_lasting_rules_decide_who_hears_of_an_event() {
    let event = EventDefinition {
        config: EventConfig::TeamWar(settings()),
        ..event()
    };
    let admits = |change: fn(&mut Applicant)| {
        let mut who = applicant(1, CharacterClass::Rogue);
        change(&mut who);
        super::admits(&event, &who)
    };
    assert!(
        admits(|_| {}),
        "vacuum guard: who meets every rule is admitted"
    );
    assert!(admits(|who| who.level = 85));
    // The level-80 character of the report: the temple wants 84 (here 79..=85, so 78 and 86).
    assert!(!admits(|who| who.level = 78));
    assert!(!admits(|who| who.level = 86));
    assert!(!admits(|who| who.battle_points = 9_999));
    assert!(!admits(|who| who.gear_score = 2_999));
    assert!(!admits(|who| who.premiums.clear()));
    assert!(admits(|who| who.occupied = Some(Occupied::Trade)));
    assert!(admits(|who| who.is_barred = true));
}

/// A player waiting for a dungeon group counts as registered elsewhere; its facts carry over as they are.
#[test]
fn an_applicant_is_made_of_its_instances_facts() {
    let facts = PlayerFacts {
        class: CharacterClass::Priest,
        level: 80,
        nation: ro_content::Nation::Karus,
        race: ro_content::Race::try_from(12_u8).unwrap(),
        battle_points: 7,
        gear_score: 3_100,
        premiums: vec![u8::from(EPremiumType::BattlePremium)],
        is_alive: true,
        occupied: None,
        is_in_pool: true,
        has_given_up: false,
        has_mount: true,
        season_battle_points: 0,
        is_attack_restricted: true,
    };
    let who = Applicant::of(CharacterId(4), &facts, true);
    assert_eq!(
        who,
        Applicant {
            character: CharacterId(4),
            class: CharacterClass::Priest,
            level: 80,
            battle_points: 7,
            gear_score: 3_100,
            premiums: vec![u8::from(EPremiumType::BattlePremium)],
            is_barred: true,
            occupied: Some(Occupied::Registered),
            has_mount: true,
            is_attack_restricted: true,
        }
    );
}
