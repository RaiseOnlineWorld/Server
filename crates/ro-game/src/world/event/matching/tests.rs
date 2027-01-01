#![allow(clippy::unwrap_used)]

use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

const WAR: MatchRules = MatchRules {
    team_size: 8,
    minimum_team_size: 2,
    by_nation: false,
    whole_party_only: false,
    by_ranking: false,
    parties_apart: false,
    by_level: false,
};
const NATIONS: MatchRules = MatchRules {
    by_nation: true,
    ..WAR
};

fn player(id: i64, class: CharacterClass, nation: Nation, gear_score: u32) -> Member {
    Member {
        character: CharacterId(id),
        class,
        nation,
        gear_score,
        group: 0,
        season_points: 0,
        level: 85,
    }
}

fn warrior(id: i64) -> Member {
    player(id, CharacterClass::Warrior, Nation::Karus, 100)
}

fn party(members: impl IntoIterator<Item = Member>) -> Entry {
    Entry {
        members: members.into_iter().collect(),
        accept_unbalanced: false,
    }
}

/// A party of `size` warriors with the numbers from `first` on.
fn warriors(first: i64, size: i64) -> Entry {
    party((first..first + size).map(warrior))
}

fn queue(rules: MatchRules, entries: impl IntoIterator<Item = Entry>) -> Queue {
    let mut queue = Queue::new(rules);
    for entry in entries {
        queue.join(entry).unwrap();
    }
    queue
}

fn rng() -> StdRng {
    StdRng::seed_from_u64(3)
}

fn ids(range: impl IntoIterator<Item = i64>) -> Vec<CharacterId> {
    range.into_iter().map(CharacterId).collect()
}

/// Both teams in one sorted list.
fn everybody(teams: &Match) -> Vec<CharacterId> {
    let mut all: Vec<CharacterId> = teams.team_a.iter().chain(&teams.team_b).copied().collect();
    all.sort();
    all
}

#[test]
fn a_player_registers_once_alone_or_with_a_party() {
    let mut war = queue(WAR, [warriors(1, 1)]);
    let refused = Err(JoinRefusal::Registered(CharacterId(1)));
    assert_eq!(war.join(warriors(1, 1)), refused);
    assert_eq!(war.join(party([warrior(9), warrior(1)])), refused);
    // The party was not taken in part.
    assert!(!war.holds(CharacterId(9)));
    assert_eq!(
        war.join(party([warrior(5), warrior(5)])),
        Err(JoinRefusal::Registered(CharacterId(5)))
    );
    war.leave(CharacterId(1)).unwrap();
    war.join(party([warrior(9), warrior(1)])).unwrap();
    assert_eq!(war.join(warriors(1, 1)), refused);
    assert_eq!(war.players(), 2);
}

#[test]
fn an_empty_or_too_large_party_is_refused() {
    let mut war = Queue::new(WAR);
    assert_eq!(war.join(party([])), Err(JoinRefusal::Empty));
    assert_eq!(war.join(warriors(1, 9)), Err(JoinRefusal::TooLarge));
    war.join(warriors(1, 8)).unwrap();
}

#[test]
fn a_party_of_both_nations_is_refused_where_nations_fight() {
    let mixed = party([
        warrior(1),
        player(2, CharacterClass::Mage, Nation::Elmorad, 0),
    ]);
    assert_eq!(
        Queue::new(NATIONS).join(mixed.clone()),
        Err(JoinRefusal::MixedNations)
    );
    assert_eq!(Queue::new(WAR).join(mixed), Ok(()));
    let stateless = party([player(3, CharacterClass::Mage, Nation::None, 0)]);
    assert_eq!(
        Queue::new(NATIONS).join(stateless),
        Err(JoinRefusal::MixedNations)
    );
}

#[test]
fn a_member_who_leaves_takes_only_itself_out() {
    let mut war = queue(WAR, [warriors(1, 3)]);
    assert_eq!(
        war.leave(CharacterId(2)),
        Some(Left {
            staying: ids([1, 3]),
            removed: vec![]
        })
    );
    assert_eq!(war.leave(CharacterId(2)), None);
    war.leave(CharacterId(1)).unwrap();
    war.leave(CharacterId(3)).unwrap();
    assert_eq!(war.players(), 0);
    assert_eq!(war.try_match(&mut rng()), []);
}

#[test]
fn a_party_that_must_be_complete_goes_as_a_whole() {
    let rules = MatchRules {
        whole_party_only: true,
        ..WAR
    };
    let mut war = queue(rules, [warriors(1, 3), warriors(4, 1)]);
    assert_eq!(
        war.leave(CharacterId(2)),
        Some(Left {
            staying: vec![],
            removed: ids([1, 3])
        })
    );
    assert_eq!(war.everybody().collect::<Vec<_>>(), ids([4]));
}

#[test]
fn party_is_never_split() {
    let mut war = queue(
        WAR,
        [
            warriors(1, 3),
            warriors(4, 3),
            warriors(7, 2),
            warriors(9, 2),
            warriors(11, 2),
        ],
    );
    let matches = war.try_match(&mut rng());
    let [teams] = matches.as_slice() else {
        panic!("one match, not {matches:?}");
    };
    // 3 + 3 against 2 + 2 + 2: filling one after the other would end at 7 against 5.
    assert_eq!((teams.team_a.len(), teams.team_b.len()), (6, 6));
    for of_one_party in [1..=3, 4..=6, 7..=8, 9..=10, 11..=12] {
        let in_a = of_one_party
            .clone()
            .filter(|id| teams.team_a.contains(&CharacterId(*id)))
            .count();
        assert!(in_a == 0 || in_a == of_one_party.count());
    }
    assert_eq!(war.players(), 0);
}

#[test]
fn teams_differ_by_at_most_one() {
    let mut checked = 0;
    for players in 4..=16 {
        let mut war = queue(WAR, (1..=players).map(|id| warriors(id, 1)));
        let matches = war.try_match(&mut rng());
        let [teams] = matches.as_slice() else {
            panic!("{players} players: {matches:?}");
        };
        assert!(teams.team_a.len().abs_diff(teams.team_b.len()) <= 1);
        assert_eq!(everybody(teams), ids(1..=players));
        checked += 1;
    }
    assert_eq!(checked, 13);
}

#[test]
fn too_few_players_make_no_match() {
    let mut war = queue(WAR, [warriors(1, 1), warriors(2, 2)]);
    assert_eq!(war.try_match(&mut rng()), []);
    assert_eq!(war.players(), 3);
    // One party has nobody to fight.
    let mut war = queue(WAR, [warriors(1, 8)]);
    assert_eq!(war.try_match(&mut rng()), []);
}

#[test]
fn whoever_came_first_plays() {
    let mut war = queue(WAR, (1..=17).map(|id| warriors(id, 1)));
    let matches = war.try_match(&mut rng());
    assert_eq!(matches.len(), 1);
    assert_eq!(everybody(&matches[0]), ids(1..=16));
    assert_eq!(war.everybody().collect::<Vec<_>>(), ids([17]));
}

#[test]
fn a_long_queue_fills_several_rooms() {
    let mut war = queue(WAR, (1..=20).map(|id| warriors(id, 1)));
    let matches = war.try_match(&mut rng());
    assert_eq!(matches.len(), 2);
    assert_eq!(everybody(&matches[0]), ids(1..=16));
    assert_eq!(everybody(&matches[1]), ids(17..=20));
}

#[test]
fn uneven_teams_need_the_consent_of_all_their_players() {
    let entries = |accepts: [bool; 2]| {
        let mut large = warriors(1, 5);
        large.accept_unbalanced = accepts[0];
        let mut small = warriors(6, 2);
        small.accept_unbalanced = accepts[1];
        [large, small]
    };
    for accepts in [[false, false], [true, false], [false, true]] {
        assert_eq!(queue(WAR, entries(accepts)).try_match(&mut rng()), []);
    }
    let matches = queue(WAR, entries([true, true])).try_match(&mut rng());
    assert_eq!(matches.len(), 1);
    assert_eq!(everybody(&matches[0]), ids(1..=7));
}

#[test]
fn nations_fight_each_other() {
    let elmorad = |id| party([player(id, CharacterClass::Rogue, Nation::Elmorad, 0)]);
    let mut war = queue(
        NATIONS,
        [
            warriors(1, 1),
            warriors(2, 1),
            warriors(3, 1),
            warriors(4, 1),
            elmorad(11),
            elmorad(12),
        ],
    );
    // Two against three at most: the fourth of the larger nation waits.
    let matches = war.try_match(&mut rng());
    assert_eq!(
        matches,
        [Match {
            team_a: ids([1, 2, 3]),
            team_b: ids([11, 12])
        }]
    );
    assert_eq!(war.everybody().collect::<Vec<_>>(), ids([4]));
}

#[test]
fn classes_are_spread_over_both_teams() {
    let of = |id, class, gear| party([player(id, class, Nation::Karus, gear)]);
    let mut war = queue(
        WAR,
        [
            of(1, CharacterClass::Priest, 10),
            of(2, CharacterClass::Priest, 10),
            of(3, CharacterClass::Mage, 10),
            of(4, CharacterClass::Mage, 90),
            of(5, CharacterClass::Warrior, 90),
            of(6, CharacterClass::Warrior, 10),
        ],
    );
    let matches = war.try_match(&mut rng());
    let team = &matches[0].team_a;
    let count = |pair: [i64; 2]| {
        pair.iter()
            .filter(|id| team.contains(&CharacterId(**id)))
            .count()
    };
    assert_eq!([count([1, 2]), count([3, 4]), count([5, 6])], [1, 1, 1]);
    // The two strong ones do not stand together.
    assert_eq!(count([4, 5]), 1);
}

#[test]
fn match_is_deterministic_for_a_seed() {
    let teams = |seed| {
        queue(WAR, (1..=9).map(|id| warriors(id, 1))).try_match(&mut StdRng::seed_from_u64(seed))
    };
    assert_eq!(teams(8), teams(8));
    // The coin names the teams, it does not choose the players.
    for seed in 0..20 {
        assert_eq!(everybody(&teams(seed)[0]), ids(1..=9));
    }
}

#[test]
fn free_rooms_are_filled_evenly_or_not_at_all() {
    let players: Vec<CharacterId> = (1..=7).map(CharacterId).collect();
    let sizes = |least, most| -> Vec<usize> {
        free_rooms(&players, least, most)
            .iter()
            .map(Vec::len)
            .collect()
    };
    assert_eq!(sizes(2, 50), [7]);
    assert_eq!(sizes(2, 3), [3, 2, 2]);
    assert_eq!(sizes(8, 50), [] as [usize; 0]);
    let mut everybody: Vec<CharacterId> = free_rooms(&players, 2, 3).concat();
    everybody.sort_unstable();
    assert_eq!(everybody, players);
}

/// PN 6.1.2 (Mount Race) and PN 9.5.0 (Deathmatch): the riders and fighters go to the rooms at random, not in the
/// order they came. The rooms keep the sizes of the dealing in order, everybody gets exactly one place, and the
/// first to come is not always in the first room.
#[test]
fn rooms_dealt_at_random_keep_their_sizes_and_place_everybody_once() {
    let players: Vec<CharacterId> = (1..=40).map(CharacterId).collect();
    let in_order = free_rooms(&players, 2, 20);
    let mut differs = 0;
    let mut first_elsewhere = 0;
    for seed in 0..20 {
        let mut rng = StdRng::seed_from_u64(seed);
        let rooms = free_rooms_at_random(&players, 2, 20, &mut rng);
        let sizes: Vec<usize> = rooms.iter().map(Vec::len).collect();
        assert_eq!(sizes, [20, 20], "seed {seed}");
        let mut everybody = rooms.concat();
        everybody.sort_unstable();
        assert_eq!(everybody, players, "seed {seed}");
        differs += usize::from(rooms != in_order);
        first_elsewhere += usize::from(
            rooms
                .first()
                .is_some_and(|room| !room.contains(&CharacterId(1))),
        );
    }
    assert!(
        differs >= 19,
        "random rooms equal the arrival order: {differs} of 20 differ"
    );
    assert!(
        first_elsewhere > 0,
        "the first to come was always in the first room"
    );
    // Too few players: no room, whatever the draw.
    let mut rng = StdRng::seed_from_u64(1);
    assert!(free_rooms_at_random(&players[..1], 2, 20, &mut rng).is_empty());
}

/// A party with a member of each of `groups`, numbered from `first` on.
fn of_groups(first: i64, groups: &[u8]) -> Entry {
    party((first..).zip(groups).map(|(id, group)| Member {
        group: *group,
        ..warrior(id)
    }))
}

fn singles(range: std::ops::RangeInclusive<i64>, group: u8) -> impl Iterator<Item = Entry> {
    range.map(move |id| of_groups(id, &[group]))
}

#[test]
fn full_groups_play_among_themselves() {
    let entries = singles(1..=16, 1).chain(singles(21..=36, 3));
    let mut war = queue(WAR, entries.chain(singles(41..=56, 2)));
    let matches = war.try_match(&mut rng());
    let rooms: Vec<_> = matches.iter().map(everybody).collect();
    assert_eq!(rooms, [ids(21..=36), ids(41..=56), ids(1..=16)]);
}

#[test]
fn free_places_are_filled_from_the_next_lower_group() {
    // Six of the highest group: ten of the middle one fill their room, whoever came first.
    let entries = singles(1..=12, 2).chain(singles(21..=26, 3));
    let mut war = queue(WAR, entries.chain(singles(31..=34, 1)));
    let matches = war.try_match(&mut rng());
    let rooms: Vec<_> = matches.iter().map(everybody).collect();
    assert_eq!(
        rooms,
        [
            ids((1..=10).chain(21..=26)),
            // The two that are left get the four of the lowest group.
            ids([11, 12, 31, 32, 33, 34]),
        ]
    );
    // Only the next lower group fills.
    let mut war = queue(WAR, singles(1..=1, 3).chain(singles(11..=16, 1)));
    let matches = war.try_match(&mut rng());
    assert_eq!(matches.len(), 1);
    assert_eq!(everybody(&matches[0]), ids(11..=16));
    assert_eq!(war.everybody().collect::<Vec<_>>(), ids([1]));
}

#[test]
fn a_late_registration_goes_before_a_lower_group() {
    let entries = singles(1..=16, 2).chain(singles(21..=35, 3));
    // The last one to register is of the highest group.
    let mut war = queue(WAR, entries.chain(singles(99..=99, 3)));
    let matches = war.try_match(&mut rng());
    let rooms: Vec<_> = matches.iter().map(everybody).collect();
    assert_eq!(rooms, [ids((21..=35).chain([99])), ids(1..=16)]);
}

#[test]
fn a_group_is_not_pushed_out_by_a_better_fill() {
    // Four parties of four would fill the room, but without the party of the group itself.
    let mut entries = vec![of_groups(1, &[2; 5])];
    entries.extend([11, 21, 31, 41].map(|first| of_groups(first, &[1; 4])));
    let mut war = queue(WAR, entries);
    let matches = war.try_match(&mut rng());
    assert_eq!(everybody(&matches[0]), ids((1..=5).chain(11..=14)));
    assert_eq!(everybody(&matches[1]), ids((21..=24).chain(31..=34)));
}

#[test]
fn a_party_of_mixed_levels_plays_in_the_group_of_its_highest_member() {
    let mixed = || of_groups(1, &[1, 3, 1]);
    let others = || singles(11..=13, 1).chain(singles(21..=23, 3));
    let mut war = queue(WAR, std::iter::once(mixed()).chain(others()));
    let matches = war.try_match(&mut rng());
    // The party is not split, and the three of the lowest group are too few for a room of their own.
    assert_eq!(matches.len(), 1);
    assert_eq!(everybody(&matches[0]), ids((1..=3).chain(21..=23)));
    // Without its highest member the rest belongs to the lowest group.
    let mut war = queue(WAR, std::iter::once(mixed()).chain(others()));
    war.leave(CharacterId(2)).unwrap();
    let matches = war.try_match(&mut rng());
    assert_eq!(everybody(&matches[0]), ids([1, 3, 11, 12, 13]));
}

#[test]
fn a_level_gained_while_waiting_counts() {
    let mut war = queue(WAR, singles(1..=4, 1).chain(singles(11..=14, 2)));
    war.set_group(CharacterId(1), 2);
    let matches = war.try_match(&mut rng());
    assert_eq!(matches.len(), 1);
    assert_eq!(everybody(&matches[0]).len(), 8);
    // With the groups full it plays with the higher one.
    let rules = MatchRules {
        team_size: 2,
        ..WAR
    };
    let mut war = queue(rules, singles(1..=5, 1).chain(singles(11..=13, 2)));
    war.set_group(CharacterId(5), 2);
    let rooms: Vec<_> = war.try_match(&mut rng()).iter().map(everybody).collect();
    assert_eq!(rooms, [ids([5, 11, 12, 13]), ids(1..=4)]);
}

#[test]
fn nations_are_filled_from_the_lower_group_each_on_its_side() {
    let elmorad = |id, group| {
        party([Member {
            group,
            ..player(id, CharacterClass::Rogue, Nation::Elmorad, 0)
        }])
    };
    let entries = singles(1..=2, 2)
        .chain([elmorad(11, 2)])
        .chain(singles(5..=6, 1))
        .chain([elmorad(12, 1)]);
    let mut war = queue(NATIONS, entries);
    let matches = war.try_match(&mut rng());
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].team_a, ids([1, 2, 5]));
    assert_eq!(matches[0].team_b, ids([11, 12]));
}

/// A warrior with `points` season battle points.
fn ranked(id: i64, points: i64) -> Entry {
    party([Member {
        season_points: points,
        ..warrior(id)
    }])
}

/// PN 3.3.1, F 12820: where the event admits by the ranking, the higher season battle points play first, whoever
/// came first; among equals the order of arrival stays.
#[test]
fn the_ranking_admits_where_the_event_admits_by_it() {
    let rules = MatchRules {
        by_ranking: true,
        ..WAR
    };
    // Player 1 came first with the fewest points; 2 and 3 share a rank.
    let entries = || {
        [ranked(1, 10), ranked(2, 50), ranked(3, 50)]
            .into_iter()
            .chain((4..=17).map(|id| ranked(id, 100 + id)))
    };
    let mut war = queue(rules, entries());
    let matches = war.try_match(&mut rng());
    assert_eq!(matches.len(), 1);
    assert_eq!(everybody(&matches[0]), ids(2..=17));
    assert_eq!(war.everybody().collect::<Vec<_>>(), ids([1]));
    // Of equal rank whoever came first plays: 2 before 3.
    let mut war = queue(
        rules,
        entries().filter(|entry| entry.members[0].character != CharacterId(17)),
    );
    war.join(ranked(18, 10)).unwrap();
    let matches = war.try_match(&mut rng());
    assert_eq!(everybody(&matches[0]), ids(1..=16));
    assert_eq!(war.everybody().collect::<Vec<_>>(), ids([18]));
    // Without the rule the order of arrival decides (vacuum guard: the same queue gives another room).
    let mut war = queue(WAR, entries());
    assert_eq!(everybody(&war.try_match(&mut rng())[0]), ids(1..=16));
}

/// A party stands at the rank of its best member (`guessed`), and a rank gained while waiting counts.
#[test]
fn a_party_ranks_by_its_best_member_and_a_new_rank_counts() {
    let rules = MatchRules {
        team_size: 2,
        ..WAR
    };
    let rules = MatchRules {
        by_ranking: true,
        ..rules
    };
    let pair = party([
        Member {
            season_points: 900,
            ..warrior(1)
        },
        Member {
            season_points: 0,
            ..warrior(2)
        },
    ]);
    let mut war = queue(
        rules,
        [
            ranked(11, 500),
            ranked(12, 400),
            pair.clone(),
            ranked(13, 300),
        ],
    );
    let rooms: Vec<_> = war.try_match(&mut rng()).iter().map(everybody).collect();
    assert_eq!(rooms, [ids([1, 2, 11, 12])]);
    assert_eq!(war.everybody().collect::<Vec<_>>(), ids([13]));
    let singles = [500, 400, 300, 200, 100]
        .into_iter()
        .zip(11..)
        .map(|(points, id)| ranked(id, points));
    let mut war = queue(rules, singles);
    war.set_season_points(CharacterId(15), 1_000);
    let rooms: Vec<_> = war.try_match(&mut rng()).iter().map(everybody).collect();
    assert_eq!(rooms, [ids([11, 12, 13, 15])]);
    assert_eq!(war.everybody().collect::<Vec<_>>(), ids([14]));
}

/// Blood Valley (F 13020): parties are matched with parties, players alone with players alone, each in rooms of
/// their own.
#[test]
fn parties_and_players_alone_fight_apart_where_the_event_says_so() {
    let rules = MatchRules {
        parties_apart: true,
        ..WAR
    };
    let entries = || {
        [
            warriors(1, 4),
            warriors(11, 1),
            warriors(5, 4),
            warriors(12, 1),
        ]
        .into_iter()
        .chain([warriors(13, 1), warriors(14, 1)])
    };
    let rooms: Vec<_> = queue(rules, entries())
        .try_match(&mut rng())
        .iter()
        .map(everybody)
        .collect();
    assert_eq!(rooms, [ids(1..=8), ids(11..=14)]);
    // Without the rule they mix (vacuum guard).
    let rooms: Vec<_> = queue(WAR, entries())
        .try_match(&mut rng())
        .iter()
        .map(everybody)
        .collect();
    assert_eq!(rooms.len(), 1);
    assert_eq!(rooms[0].len(), 12);
}

/// Blood Valley sides of 160 (F 13020: 20 parties against 20): the table of the teams stays one table, so a full
/// queue of both nations makes its room, and the rest waits for the next.
#[test]
fn sides_of_one_hundred_sixty_fill_their_room() {
    let rules = MatchRules {
        team_size: 160,
        minimum_team_size: 10,
        by_nation: true,
        whole_party_only: false,
        by_ranking: true,
        parties_apart: true,
        by_level: false,
    };
    let elmorad = |id| player(id, CharacterClass::Rogue, Nation::Elmorad, 0);
    let mut entries = Vec::new();
    // 21 parties of eight on each side: one of each waits.
    for party_number in 0..21_i64 {
        let first = 1 + party_number * 8;
        entries.push(warriors(first, 8));
        entries.push(party(
            (10_001 + party_number * 8..10_009 + party_number * 8).map(elmorad),
        ));
    }
    let mut war = queue(rules, entries);
    assert_eq!(war.players(), 336);
    let matches = war.try_match(&mut rng());
    assert_eq!(
        matches.len(),
        1,
        "one room; the two parties left are below the fewest of a team"
    );
    assert_eq!(
        (matches[0].team_a.len(), matches[0].team_b.len()),
        (160, 160)
    );
    assert!(matches[0].team_a.iter().all(|id| (1..=168).contains(&id.0)));
    assert_eq!(war.players(), 16);
}

/// F 18698 (Inferno Temple): the parties are made by level, not by gear score. The highest levels play first, among
/// equal levels whoever came first.
#[test]
fn by_level_the_highest_levels_play_first() {
    let rules = MatchRules {
        by_level: true,
        ..WAR
    };
    let at = |id: i64, level: u8| {
        party([Member {
            level,
            ..warrior(id)
        }])
    };
    let entries = || (1..=17).map(|id| at(id, if id <= 2 { 84 } else { 85 }));
    let mut war = queue(rules, entries());
    let matches = war.try_match(&mut rng());
    assert_eq!(matches.len(), 1);
    assert_eq!(war.everybody().collect::<Vec<_>>(), ids([2]));
    // Without the rule whoever came first plays.
    let mut war = queue(WAR, entries());
    war.try_match(&mut rng());
    assert_eq!(war.everybody().collect::<Vec<_>>(), ids([17]));
}

/// By level two mixed teams are evened out by their levels; else by their gear scores.
#[test]
fn by_level_the_teams_are_evened_out_by_level() {
    // The gear scores are even only with both level 85 players together.
    let of = |id: i64, level: u8, gear: u32| {
        party([Member {
            level,
            ..player(id, CharacterClass::Warrior, Nation::Karus, gear)
        }])
    };
    let entries = || [of(1, 85, 10), of(2, 85, 20), of(3, 80, 5), of(4, 80, 25)];
    let together = |rules: MatchRules| {
        let matches = queue(rules, entries()).try_match(&mut rng());
        let team = &matches[0].team_a;
        team.contains(&CharacterId(1)) == team.contains(&CharacterId(2))
    };
    assert!(together(WAR), "by gear score");
    assert!(
        !together(MatchRules {
            by_level: true,
            ..WAR
        }),
        "by level"
    );
}
