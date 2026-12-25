//! The nation, class and sex changes against the real character rows, and their persistence.

use super::*;

/// The 16 rows of the real `content.class_start` (build 2026-12-04,
/// `data/builds/2026-12-04/data/character-creation-rules.json`, `legalCombos`): nation, race,
/// class family, class, and whether the row's `gender` is `Female` (re-review m-D: the sex and
/// family mapping of `gm::character` against the real table, not only this file's test rows).
const REAL_ROWS: [(Nation, Race, CharacterClass, PlayerClass, bool); 16] = [
    (
        Nation::Karus,
        Race::OrcWarriorMale,
        CharacterClass::Warrior,
        PlayerClass::Warlord,
        false,
    ),
    (
        Nation::Karus,
        Race::OrcWarriorFemale,
        CharacterClass::Warrior,
        PlayerClass::Warlord,
        true,
    ),
    (
        Nation::Karus,
        Race::OrcRogueMale,
        CharacterClass::Rogue,
        PlayerClass::BountyHunter,
        false,
    ),
    (
        Nation::Karus,
        Race::OrcRogueFemale,
        CharacterClass::Rogue,
        PlayerClass::BountyHunter,
        true,
    ),
    (
        Nation::Karus,
        Race::OrcMageFemale,
        CharacterClass::Mage,
        PlayerClass::Archmage,
        true,
    ),
    (
        Nation::Karus,
        Race::OrcMageMale,
        CharacterClass::Mage,
        PlayerClass::Archmage,
        false,
    ),
    (
        Nation::Karus,
        Race::OrcPriestFemale,
        CharacterClass::Priest,
        PlayerClass::Paladin,
        true,
    ),
    (
        Nation::Karus,
        Race::OrcPriestMale,
        CharacterClass::Priest,
        PlayerClass::Paladin,
        false,
    ),
    (
        Nation::Elmorad,
        Race::HumanWarriorFemale,
        CharacterClass::Warrior,
        PlayerClass::ProteanKnight,
        true,
    ),
    (
        Nation::Elmorad,
        Race::HumanWarriorBarbar,
        CharacterClass::Warrior,
        PlayerClass::ProteanKnight,
        false,
    ),
    (
        Nation::Elmorad,
        Race::HumanRogueFemale,
        CharacterClass::Rogue,
        PlayerClass::ProteanBountyHunter,
        true,
    ),
    (
        Nation::Elmorad,
        Race::HumanRogueMale,
        CharacterClass::Rogue,
        PlayerClass::ProteanBountyHunter,
        false,
    ),
    (
        Nation::Elmorad,
        Race::HumanMageFemale,
        CharacterClass::Mage,
        PlayerClass::ProteanArchmage,
        true,
    ),
    (
        Nation::Elmorad,
        Race::HumanMageMale,
        CharacterClass::Mage,
        PlayerClass::ProteanArchmage,
        false,
    ),
    (
        Nation::Elmorad,
        Race::HumanPriestFemale,
        CharacterClass::Priest,
        PlayerClass::ProteanPaladin,
        true,
    ),
    (
        Nation::Elmorad,
        Race::HumanPriestMale,
        CharacterClass::Priest,
        PlayerClass::ProteanPaladin,
        false,
    ),
];

/// Content holding exactly the 16 real rows (and the start zone they name); the columns these
/// functions do not read are the test commons'.
fn real_content() -> Content {
    REAL_ROWS
        .iter()
        .fold(
            ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap()).zone(common::dorion()),
            |builder, &(nation, race, character_class, class, _)| {
                builder.class_start(ClassStart {
                    nation,
                    ..common::start(
                        race,
                        character_class,
                        class,
                        [70, 70, 60, 50, 40],
                        (41, 21),
                        ValueStatus::Observed,
                    )
                })
            },
        )
        .build()
        .unwrap()
}

/// The real row of `race`.
fn real_row(race: i32) -> (Nation, Race, CharacterClass, PlayerClass, bool) {
    *REAL_ROWS
        .iter()
        .find(|row| i32::from(u8::from(row.1)) == race)
        .unwrap()
}

#[test]
fn is_female_follows_the_gender_of_the_real_rows() {
    for (_, race, _, _, female) in REAL_ROWS {
        assert_eq!(is_female(race), Some(female), "{race:?}");
    }
    assert_eq!(is_female(Race::ClassRaceMax), None);
}

#[test]
fn a_nation_change_maps_the_real_rows_one_to_one_by_family_and_sex() {
    let content = real_content();
    // K163 (a valid counterpart; the family and sex rule is ours, guessed and registered): Karus
    // to Elmorad, race by race (the class follows the race).
    let expected = [
        (8, 10),
        (15, 0),
        (9, 3),
        (14, 2),
        (11, 4),
        (16, 5),
        (12, 6),
        (13, 7),
    ];
    let mut there: Vec<(i32, i32)> = nation_mapping(&content, Nation::Karus, Nation::Elmorad)
        .iter()
        .map(|m| (m.from, m.race))
        .collect();
    there.sort_unstable();
    let mut want = expected.to_vec();
    want.sort_unstable();
    assert_eq!(there, want);
    for (from, to) in [
        (Nation::Karus, Nation::Elmorad),
        (Nation::Elmorad, Nation::Karus),
    ] {
        let mapping = nation_mapping(&content, from, to);
        let mut sources: Vec<i32> = mapping.iter().map(|m| m.from).collect();
        let mut targets: Vec<i32> = mapping.iter().map(|m| m.race).collect();
        sources.sort_unstable();
        sources.dedup();
        targets.sort_unstable();
        targets.dedup();
        assert_eq!(sources.len(), 8, "every row of {from:?} is mapped");
        assert_eq!(
            targets.len(),
            8,
            "no two rows of {from:?} share a counterpart"
        );
        for m in &mapping {
            let source = real_row(m.from);
            let target = real_row(m.race);
            assert_eq!(source.0, from);
            assert_eq!(target.0, to);
            assert_eq!(target.2, source.2, "the same class family");
            assert_eq!(target.4, source.4, "the same sex");
            assert_eq!(m.class, i32::from(u8::from(target.3)), "the race's class");
        }
    }
    let back = nation_mapping(&content, Nation::Elmorad, Nation::Karus);
    for m in nation_mapping(&content, Nation::Karus, Nation::Elmorad) {
        let returned = back.iter().find(|b| b.from == m.race).unwrap();
        assert_eq!(returned.race, m.from, "the way back is the inverse");
    }
}

#[test]
fn a_class_change_of_a_real_row_keeps_its_nation_and_sex() {
    let content = real_content();
    for (nation, race, _, class, female) in REAL_ROWS {
        let current = Identity {
            nation,
            race,
            class,
        };
        for (_, _, _, wanted, _) in REAL_ROWS.iter().filter(|row| row.0 == nation) {
            let planned = plan_class(&content, current, *wanted).unwrap();
            assert_eq!(planned.nation, nation);
            assert_eq!(planned.class, *wanted);
            assert_eq!(
                is_female(planned.race),
                Some(female),
                "{race:?} to {wanted:?}"
            );
            assert!(
                REAL_ROWS
                    .iter()
                    .any(|row| (row.0, row.1, row.3)
                        == (planned.nation, planned.race, planned.class)),
                "{race:?} to {wanted:?} is a class_start row"
            );
        }
        for (_, _, _, foreign, _) in REAL_ROWS.iter().filter(|row| row.0 != nation) {
            assert_eq!(
                plan_class(&content, current, *foreign),
                Err(IdentityRefusal::NotCreatable),
                "{race:?} to {foreign:?}"
            );
        }
    }
}

/// K163, K165 (review I-1, I-2): a character's race fixes its nation and class, so an identity
/// change keeps a `content.class_start` row and is written to the database first, then applied and
/// resynced (s2c 0x03/0x01 and 0x31/0x01 again, `blk2` R-14):
/// - a class change takes the race of the same sex with the new class in the character's nation,
///   and sends `ClassChangeClinet` and `ChangePlayerClass`;
/// - a race change takes the race's class; a race or class of another nation is refused;
/// - a nation change moves every character of the account, each to its counterpart; the
///   Archmage/Elmorad/OrcMageMale combination is refused; a character without a counterpart refuses
///   the whole change.
///
/// What a reload reads back is checked in the repository every time; nothing refused changes it.
// covers: rpc:SocialSystemComponent_C.Server_GmChangeClass
// covers: rpc:SocialSystemComponent_C.Server_GmChangeNation
// covers: rpc:SocialSystemComponent_C.Server_GmChangeRace
// covers: rpc:ModularPlayerCharacter_C.ClassChangeClinet
// covers: rpc:ModularPlayerCharacter_C.ChangePlayerClass
#[tokio::test]
async fn identity_changes_keep_class_start_and_are_persisted() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let me = g.name();
    let account = g.player().account;
    assert_eq!(
        (g.player().nation, g.player().race, g.player().class),
        (Nation::Karus, Race::OrcWarriorMale, PlayerClass::Warlord)
    );

    // A class change: the man of the new class in the same nation (the panel, through World).
    let mark = g.mark();
    g.panel(&[call(
        &social::ServerGmChangeClassParams {
            str_player_name: name(&me),
            class_index: Some(i32::from(u8::from(PlayerClass::Archmage))),
        },
        component(),
    )]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    g.identity_is(Nation::Karus, Race::OrcMageMale, PlayerClass::Archmage)
        .await;
    assert_eq!(
        g.pawn_rpcs::<pawn::ClassChangeClinetParams>(mark),
        vec![pawn::ClassChangeClinetParams {
            new_class: Some(PlayerClass::Archmage),
        }]
    );
    assert_eq!(
        g.pawn_rpcs::<pawn::ChangePlayerClassParams>(mark),
        vec![pawn::ChangePlayerClassParams {
            class: Some(u8::from(PlayerClass::Archmage)),
        }]
    );
    g.resynced(PlayerClass::Archmage).await;

    // A race change: the race's class comes with it.
    let outcome = g
        .execute(GmCommand::SetRace {
            character: g.h.character,
            race: Race::OrcWarriorFemale,
        })
        .await;
    assert_eq!(outcome, Ok(GmOutcome::Accepted));
    g.identity_is(Nation::Karus, Race::OrcWarriorFemale, PlayerClass::Warlord)
        .await;
    g.resynced(PlayerClass::Warlord).await;

    // A race or class of the other nation is no row of this one: refused, nothing changes.
    for command in [
        GmCommand::SetRace {
            character: g.h.character,
            race: Race::HumanMageMale,
        },
        GmCommand::SetClass {
            character: g.h.character,
            class: PlayerClass::ProteanArchmage,
        },
    ] {
        let refused = g.execute(command.clone()).await;
        assert_eq!(
            refused,
            Err(GmError::Refused(GmRefusal::NotCreatable)),
            "{command:?}"
        );
    }
    g.identity_is(Nation::Karus, Race::OrcWarriorFemale, PlayerClass::Warlord)
        .await;
    assert!(drain(&mut g.h.tcp).await.is_empty(), "no resync");

    // A nation change moves every character of the account (the panel, through World).
    let mage =
        g.h.characters
            .create(&second_character(
                account,
                "Twin_Mage",
                Race::OrcMageMale,
                PlayerClass::Archmage,
                Nation::Karus,
            ))
            .await
            .unwrap();
    // Not while the character leads a clan, and the GM is told so (K306 (4)); a member leaves its clan with
    // the change (`ro-db` `clan_repo`, `social::owner`).
    let viewer = g.h.viewer;
    let clan = ro_game::social::ClanTag {
        id: ro_util::ClanId(1),
        name: "Wolves".to_owned(),
        authority: ro_db::clan::ClanAuthority::Leader,
        grade: 1,
        cape: None,
        alliance: None,
        bonuses: Vec::new(),
    };
    g.h.instance.player_mut(viewer).unwrap().clan = Some(std::sync::Arc::new(clan));
    let refused = g
        .execute(GmCommand::SetNation {
            character: g.h.character,
            nation: Nation::Elmorad,
        })
        .await;
    let leads = GmError::Refused(GmRefusal::LeadsAClan(g.h.character.0));
    assert!(
        leads.to_string().contains("must hand over the leadership"),
        "{leads}"
    );
    assert_eq!(refused, Err(leads));
    g.h.instance.player_mut(viewer).unwrap().clan = None;
    g.panel(&[call(
        &social::ServerGmChangeNationParams {
            str_player_name: name(&me),
            new_nation: Some(Nation::Elmorad),
        },
        component(),
    )]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    g.identity_is(
        Nation::Elmorad,
        Race::HumanWarriorFemale,
        PlayerClass::ProteanKnight,
    )
    .await;
    let stored = g.h.characters.load(mage.id).await.unwrap().unwrap();
    assert_eq!(
        (stored.nation, stored.race, stored.class),
        (
            i32::from(u8::from(Nation::Elmorad)),
            i32::from(u8::from(Race::HumanMageMale)),
            i32::from(u8::from(PlayerClass::ProteanArchmage)),
        ),
        "the other character of the account moved too"
    );
    // The harness's viewer is the account `Ali` (`common/zone_join.rs`).
    let row = g.h.accounts.find_by_login("Ali").await.unwrap().unwrap();
    assert_eq!(row.id, account);
    assert_eq!(row.nation, Some(i32::from(u8::from(Nation::Elmorad))));
    g.resynced(PlayerClass::ProteanKnight).await;

    // The Archmage/Elmorad/OrcMageMale combination of the first round is refused both ways.
    for command in [
        GmCommand::SetClass {
            character: g.h.character,
            class: PlayerClass::Archmage,
        },
        GmCommand::SetRace {
            character: g.h.character,
            race: Race::OrcMageMale,
        },
    ] {
        let refused = g.execute(command.clone()).await;
        assert_eq!(
            refused,
            Err(GmError::Refused(GmRefusal::NotCreatable)),
            "{command:?}"
        );
    }
    g.identity_is(
        Nation::Elmorad,
        Race::HumanWarriorFemale,
        PlayerClass::ProteanKnight,
    )
    .await;

    // A character without a counterpart (no Karus priest row) refuses the whole nation change.
    let priest =
        g.h.characters
            .create(&second_character(
                account,
                "Twin_Priest",
                Race::HumanPriestMale,
                PlayerClass::ProteanPaladin,
                Nation::Elmorad,
            ))
            .await
            .unwrap();
    let refused = g
        .execute(GmCommand::SetNation {
            character: g.h.character,
            nation: Nation::Karus,
        })
        .await;
    assert_eq!(
        refused,
        Err(GmError::Refused(GmRefusal::NoCounterpart(priest.id.0)))
    );
    g.identity_is(
        Nation::Elmorad,
        Race::HumanWarriorFemale,
        PlayerClass::ProteanKnight,
    )
    .await;
    let stored = g.h.characters.load(mage.id).await.unwrap().unwrap();
    assert_eq!(stored.nation, i32::from(u8::from(Nation::Elmorad)));
}

/// Phase 4 Task 20 M-7: a GM's class change follows the job change: the skill bar is emptied and every point
/// comes back, in memory and in the database; a nation change keeps the points.
#[tokio::test]
async fn a_gms_class_change_resets_what_belongs_to_the_class() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let viewer = g.h.viewer;
    let set = |g: &mut Gm| {
        let player = g.h.instance.player_mut(viewer).unwrap();
        player.level = 60;
        player.stats.strength = 200;
        player.stat_points = 1;
        player.skill_points = [2, 0, 0, 0, 0, 50, 50, 0, 0, 0, 0];
        player.skill_bar = vec![ro_game::player::SkillShortcut {
            column: 0,
            slot: 0,
            fill: [0, 0],
            skill: 1,
        }];
    };
    set(&mut g);
    let before = g.player().skill_points;
    let mark = g.mark();
    let command = GmCommand::SetNation {
        character: g.h.character,
        nation: Nation::Elmorad,
    };
    assert_eq!(g.execute(command).await, Ok(GmOutcome::Accepted));
    let player = g.player();
    assert_eq!(player.class, PlayerClass::ProteanKnight, "vacuum guard");
    assert_eq!(player.skill_bar, [], "no common skill tree in this content");
    assert_eq!((player.skill_points, player.stats.strength), (before, 200));
    assert_eq!(g.pawn_rpcs::<pawn::AllPointChangeClinetParams>(mark), []);

    set(&mut g);
    let command = GmCommand::SetClass {
        character: g.h.character,
        class: PlayerClass::ProteanArchmage,
    };
    assert_eq!(g.execute(command).await, Ok(GmOutcome::Accepted));
    let player = g.player();
    assert_eq!(player.class, PlayerClass::ProteanArchmage, "vacuum guard");
    assert_eq!(player.skill_bar, []);
    assert_eq!(player.skill_points, [102, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!((player.stats.strength, player.stats.intelligence), (50, 80));
    let free = player.stat_points;
    assert_eq!(
        g.pawn_rpcs::<pawn::AllPointChangeClinetParams>(mark).len(),
        1
    );
    let row = g.h.characters.load(g.h.character).await.unwrap().unwrap();
    assert_eq!((row.strength, row.stat_points), (50, free));
    assert_eq!(row.skill_points[0], 102, "written with the class");
}
