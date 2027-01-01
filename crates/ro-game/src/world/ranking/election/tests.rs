use super::*;

const NATION: Nation = Nation::Karus;
const OTHER_NATION: Nation = Nation::Elmorad;
const DAY: i64 = 86_400;

/// Seconds after the nomination begins.
fn at(second: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + second).unwrap()
}

fn clan_of(leader: i64) -> i32 {
    i32::try_from(leader * 10).unwrap()
}

fn times() -> ElectionTimes {
    ElectionTimes::starting(at(0), &CycleSettings::default()).unwrap()
}

/// Every condition is set, so that each can be shown alone.
fn rules() -> ElectionRules {
    let person = PersonRules {
        minimum_battle_points: 100,
        minimum_season_points: 200,
        ..PersonRules::default()
    };
    ElectionRules {
        candidate: person,
        voter: person,
        ranked_clans: Some(3),
        minimum_clan_grade: 2,
        after_nation_change: AFTER_NATION_CHANGE,
    }
}

fn person(character: i64) -> Person {
    Person {
        character: CharacterId(character),
        nation: NATION,
        clan: Some(clan_of(character)),
        level: 80,
        has_voting_premium: true,
        battle_points: 100,
        season_points: 200,
        nation_changed_at: None,
    }
}

/// The clan of `character`, who leads it.
fn clan(character: i64) -> NominatingClan {
    NominatingClan {
        clan: clan_of(character),
        leader: CharacterId(character),
        grade: 2,
        place: Some(3),
        nation_changed_at: None,
    }
}

fn candidate(character: i64, second: i64) -> Candidate {
    Candidate {
        character: CharacterId(character),
        clan: clan_of(character),
        nominated_by: CharacterId(character),
        nominated_at: at(second),
    }
}

/// Candidates 1, 2 and 3, named in this order; `votes` from accounts 1, 2, 3 …
fn election(votes: &[i64]) -> Election {
    Election::new(
        NATION,
        times(),
        rules(),
        vec![candidate(1, 10), candidate(2, 20), candidate(3, 30)],
        (1..)
            .map(AccountId)
            .zip(votes.iter().map(|c| CharacterId(*c))),
    )
}

fn unfit() -> [(Person, Unfit); 5] {
    [
        (
            Person {
                nation: OTHER_NATION,
                ..person(4)
            },
            Unfit::Nation,
        ),
        (
            Person {
                level: 79,
                ..person(4)
            },
            Unfit::Level,
        ),
        (
            Person {
                has_voting_premium: false,
                ..person(4)
            },
            Unfit::Premium,
        ),
        (
            Person {
                battle_points: 99,
                ..person(4)
            },
            Unfit::BattlePoints,
        ),
        (
            Person {
                season_points: 199,
                ..person(4)
            },
            Unfit::SeasonPoints,
        ),
    ]
}

/// A moment of the server's own time (UTC+3).
fn local(year: i16, month: i8, day: i8, hour: i8, minute: i8) -> Timestamp {
    jiff::tz::Offset::from_hours(3)
        .unwrap()
        .to_timestamp(jiff::civil::date(year, month, day).at(hour, minute, 0, 0))
        .unwrap()
}

/// K279 (official, F 19669 of 15 Sep 2024): a month from one king to the next. The candidates on the 13th, the
/// votes on the 14th, the new king on the 15th, at the hour of the first election in the server's time.
#[test]
fn the_cycle_is_monthly_from_the_thirteenth() {
    let first = times();
    assert_eq!(first.nomination_starts_at, local(2027, 1, 15, 11, 0));
    assert_eq!(first.voting_starts_at, at(DAY));
    assert_eq!(first.counting_starts_at, at(2 * DAY));
    assert_eq!(first.reign_starts_at, at(2 * DAY + 600));
    assert_eq!(first.reign_ends_at, local(2027, 2, 15, 11, 10));
    let second = first
        .next(first.reign_starts_at, &CycleSettings::default())
        .unwrap();
    assert_eq!(second.nomination_starts_at, local(2027, 2, 13, 11, 0));
    assert_eq!(second.voting_starts_at, local(2027, 2, 14, 11, 0));
    assert_eq!(second.reign_starts_at, first.reign_ends_at);
    let third = second
        .next(second.reign_starts_at, &CycleSettings::default())
        .unwrap();
    // February is short: the 13th of March all the same.
    assert_eq!(third.nomination_starts_at, local(2027, 3, 13, 11, 0));
    assert_eq!(third.reign_starts_at, second.reign_ends_at);
}

#[test]
fn old_king_reigns_until_the_count() {
    let times = times();
    for (second, phase) in [
        (-1, ElectionPhase::Reign),
        (0, ElectionPhase::Nomination),
        (DAY - 1, ElectionPhase::Nomination),
        (DAY, ElectionPhase::Voting),
        (2 * DAY - 1, ElectionPhase::Voting),
        (2 * DAY, ElectionPhase::Counting),
        (30 * DAY, ElectionPhase::Counting),
    ] {
        assert_eq!(times.phase(at(second)), phase, "second {second}");
    }
    assert!(!times.is_count_due(at(2 * DAY + 599)));
    assert!(times.is_count_due(at(2 * DAY + 600)));
}

#[test]
fn a_long_stop_skips_elections_that_could_take_no_candidate() {
    let settings = CycleSettings::default();
    let next = |now: Timestamp| times().next(now, &settings).unwrap().nomination_starts_at;
    let february = local(2027, 2, 13, 11, 0);
    assert_eq!(next(february), february, "its nomination has just begun");
    assert_eq!(
        next(local(2027, 2, 14, 11, 0)),
        local(2027, 3, 13, 11, 0),
        "its nomination is over"
    );
    assert_eq!(next(local(2027, 7, 20, 0, 0)), local(2027, 8, 13, 11, 0));
    let never = CycleSettings {
        nomination_day: None,
        ..settings
    };
    assert_eq!(times().next(at(0), &never), None);
}

#[test]
fn restart_during_the_vote_keeps_the_phase_and_the_votes() {
    let before = election(&[1, 2, 2]);
    let after = Election::new(
        NATION,
        *before.times(),
        rules(),
        before.candidates().to_vec(),
        [
            (AccountId(1), CharacterId(1)),
            (AccountId(3), CharacterId(2)),
        ],
    );
    assert_eq!(after.times().phase(at(DAY + 5)), ElectionPhase::Voting);
    assert_eq!(after.votes_of(CharacterId(2)), 1);
    assert_eq!(
        after.check_vote(AccountId(3), &person(4), CharacterId(1), at(DAY + 5)),
        Err(VoteRefusal::AlreadyVoted)
    );
}

/// WP-2.3: the production rules are the official ones: the nominating clan has grade 5 (F 18550), and 72 hours
/// after a nation change nobody stands or votes, nor names a candidate for the clan (F 19669 note 3).
#[test]
fn production_rules_are_the_official_ones() {
    let rules = ElectionRules::default();
    assert_eq!(rules.minimum_clan_grade, 5);
    assert_eq!(rules.after_nation_change, SignedDuration::from_hours(72));
    assert_eq!(rules.voter, PersonRules::default(), "K279 (2), K411 (10)");
    let election = Election::new(NATION, times(), rules, Vec::new(), []);
    let at_grade = |grade| NominatingClan {
        grade,
        place: None,
        ..clan(4)
    };
    assert_eq!(
        election.check_nomination(CharacterId(4), &at_grade(4), &person(4), at(5)),
        Err(NominationRefusal::ClanGrade)
    );
    assert_eq!(
        election.check_nomination(CharacterId(4), &at_grade(5), &person(4), at(5)),
        Ok(candidate(4, 5))
    );
}

/// WP-2.3 (official, F 19669 note 3, from 2025-10-14): 72 hours after a nation change a player neither stands nor
/// votes, and a clan that moved names nobody; from the 72nd hour on they may.
#[test]
fn seventy_two_hours_after_a_nation_change_nobody_stands_or_votes() {
    let hours = |n: i64| SignedDuration::from_hours(n);
    let back = |when: Timestamp, by: SignedDuration| when.checked_sub(by).unwrap();
    let election = election(&[]);
    let now = at(5);
    let changed = |ago| Person {
        nation_changed_at: Some(back(now, ago)),
        ..person(4)
    };
    let just = back(now, hours(72))
        .checked_add(SignedDuration::from_secs(1))
        .unwrap();
    let lately = Person {
        nation_changed_at: Some(just),
        ..person(4)
    };
    assert_eq!(
        election.check_nomination(CharacterId(4), &clan(4), &lately, now),
        Err(NominationRefusal::Candidate(Unfit::NationChanged))
    );
    assert!(
        election
            .check_nomination(CharacterId(4), &clan(4), &changed(hours(72)), now)
            .is_ok()
    );
    let moved_clan = NominatingClan {
        nation_changed_at: Some(back(now, hours(1))),
        ..clan(4)
    };
    assert_eq!(
        election.check_nomination(CharacterId(4), &moved_clan, &person(4), now),
        Err(NominationRefusal::ClanNationChanged)
    );
    let voting = at(DAY + 5);
    let voter = |ago| Person {
        nation_changed_at: Some(back(voting, ago)),
        ..person(4)
    };
    assert_eq!(
        election.check_vote(AccountId(9), &voter(hours(71)), CharacterId(1), voting),
        Err(VoteRefusal::Voter(Unfit::NationChanged))
    );
    assert_eq!(
        election.check_vote(AccountId(9), &voter(hours(72)), CharacterId(1), voting),
        Ok(())
    );
}

#[test]
fn a_leader_names_a_member_or_themselves() {
    let election = election(&[]);
    let own = election
        .check_nomination(CharacterId(4), &clan(4), &person(4), at(5))
        .unwrap();
    assert_eq!(own, candidate(4, 5));
    let member = Person {
        clan: Some(40),
        ..person(5)
    };
    let named = election
        .check_nomination(CharacterId(4), &clan(4), &member, at(5))
        .unwrap();
    assert_eq!(
        (named.character, named.nominated_by),
        (CharacterId(5), CharacterId(4))
    );
}

#[test]
fn a_nomination_is_refused_for_each_missing_condition() {
    let election = election(&[]);
    let check = |by: i64, clan: NominatingClan, person: Person, second: i64| {
        election
            .check_nomination(CharacterId(by), &clan, &person, at(second))
            .unwrap_err()
    };
    assert_eq!(check(4, clan(4), person(4), DAY), NominationRefusal::Phase);
    assert_eq!(
        check(5, clan(4), person(4), 5),
        NominationRefusal::NotLeader
    );
    for place in [None, Some(4)] {
        let low = NominatingClan { place, ..clan(4) };
        assert_eq!(check(4, low, person(4), 5), NominationRefusal::ClanPlace);
    }
    let young = NominatingClan {
        grade: 1,
        ..clan(4)
    };
    assert_eq!(check(4, young, person(4), 5), NominationRefusal::ClanGrade);
    assert_eq!(
        check(4, clan(4), person(5), 5),
        NominationRefusal::OtherClan
    );
    for (person, reason) in unfit() {
        assert_eq!(
            check(4, clan(4), person, 5),
            NominationRefusal::Candidate(reason)
        );
    }
}

#[test]
fn a_clan_has_one_candidate() {
    let mut election = election(&[]);
    election.add_candidate(candidate(4, 5));
    let member = Person {
        clan: Some(40),
        ..person(5)
    };
    assert_eq!(
        election.check_nomination(CharacterId(4), &clan(4), &member, at(6)),
        Err(NominationRefusal::ClanHasCandidate)
    );
    let changed_clan = Person {
        clan: Some(60),
        ..person(4)
    };
    assert_eq!(
        election.check_nomination(CharacterId(6), &clan(6), &changed_clan, at(6)),
        Err(NominationRefusal::ClanHasCandidate),
        "nobody stands for two clans"
    );
    election.add_candidate(candidate(4, 7));
    assert_eq!(election.candidates().len(), 4);
}

#[test]
fn a_vote_is_refused_for_each_missing_condition() {
    let election = election(&[]);
    let check = |person: &Person, candidate: i64, second: i64| {
        election.check_vote(AccountId(9), person, CharacterId(candidate), at(second))
    };
    assert_eq!(check(&person(4), 1, DAY), Ok(()));
    assert_eq!(check(&person(4), 1, DAY - 1), Err(VoteRefusal::Phase));
    assert_eq!(check(&person(4), 1, 2 * DAY), Err(VoteRefusal::Phase));
    assert_eq!(check(&person(4), 99, DAY), Err(VoteRefusal::NoCandidate));
    for (person, reason) in unfit() {
        assert_eq!(check(&person, 1, DAY), Err(VoteRefusal::Voter(reason)));
    }
}

#[test]
fn two_characters_of_an_account_vote_once() {
    let mut election = election(&[]);
    election.add_vote(AccountId(9), CharacterId(1));
    for character in [4, 5] {
        assert_eq!(
            election.check_vote(AccountId(9), &person(character), CharacterId(2), at(DAY)),
            Err(VoteRefusal::AlreadyVoted)
        );
    }
    election.add_vote(AccountId(9), CharacterId(2));
    assert_eq!(
        (
            election.votes_of(CharacterId(1)),
            election.votes_of(CharacterId(2))
        ),
        (1, 0),
        "a second vote changes nothing"
    );
}

#[test]
fn most_votes_win_whatever_the_battle_points() {
    let king = election(&[2, 2, 1]).count(|c| Some(if c == CharacterId(1) { 9_000 } else { 5 }));
    assert_eq!(king, Some(CharacterId(2)));
}

#[test]
fn equal_votes_are_decided() {
    let tie = election(&[1, 2, 3]);
    let by_points = tie.count(|c| Some(c.0));
    assert_eq!(by_points, Some(CharacterId(3)));
    let by_nomination = tie.count(|_| Some(7));
    assert_eq!(by_nomination, Some(CharacterId(1)));
}

#[test]
fn a_candidate_who_is_gone_cannot_win() {
    let election = election(&[2, 2, 1]);
    let king = election.count(|c| (c != CharacterId(2)).then_some(5));
    assert_eq!(king, Some(CharacterId(1)));
}

#[test]
fn no_candidate_or_no_vote_leaves_the_throne_empty() {
    assert_eq!(election(&[]).count(|_| Some(5)), None);
    let nobody = Election::new(NATION, times(), rules(), Vec::new(), []);
    assert_eq!(nobody.count(|_| Some(5)), None);
}

#[test]
fn a_note_is_trimmed_and_limited_by_its_characters() {
    assert_eq!(
        CandidateNote::new("  For the nation  ").map(|n| n.map(|n| n.as_str().to_owned())),
        Ok(Some("For the nation".to_owned()))
    );
    assert_eq!(
        CandidateNote::new(" \t "),
        Ok(None),
        "an empty note is none"
    );
    // Characters count, not bytes: 255 two-byte letters fit.
    let longest = "ş".repeat(LONGEST_NOTE_CHARS);
    assert!(matches!(CandidateNote::new(&longest), Ok(Some(_))));
    let longer = "ş".repeat(LONGEST_NOTE_CHARS + 1);
    assert_eq!(CandidateNote::new(&longer), Err(NoteRefusal::TooLong));
    assert_eq!(
        CandidateNote::new("line\u{0}break"),
        Err(NoteRefusal::Text),
        "no control character reaches the window"
    );
}

#[test]
fn only_a_candidate_writes_its_note_until_the_count() {
    let mut election = election(&[]);
    let note = |text: &str| CandidateNote::new(text).unwrap();
    election.set_note(CharacterId(2), note("Vote for me"));
    assert_eq!(
        election.note_of(CharacterId(2)).map(CandidateNote::as_str),
        Some("Vote for me")
    );
    assert_eq!(election.note_of(CharacterId(1)), None);
    assert_eq!(election.check_note(CharacterId(2), at(10)), Ok(()));
    assert_eq!(election.check_note(CharacterId(2), at(DAY + 10)), Ok(()));
    assert_eq!(
        election.check_note(CharacterId(4), at(10)),
        Err(NoteRefusal::NotCandidate)
    );
    assert_eq!(
        election.check_note(CharacterId(2), at(2 * DAY + 10)),
        Err(NoteRefusal::Phase),
        "the count has begun"
    );
    assert_eq!(
        election.check_note(CharacterId(2), at(-10)),
        Err(NoteRefusal::Phase)
    );
    election.set_note(CharacterId(2), None);
    assert_eq!(
        election.note_of(CharacterId(2)),
        None,
        "a note can be taken back"
    );
    // A note of somebody who is no candidate is not kept.
    election.set_note(CharacterId(4), note("x"));
    assert_eq!(election.note_of(CharacterId(4)), None);
    let stored = |text: &str| CandidateNote::new(text).unwrap().unwrap();
    let no_votes: [(AccountId, CharacterId); 0] = [];
    let restarted = Election::new(NATION, times(), rules(), vec![candidate(1, 10)], no_votes)
        .with_notes([
            (CharacterId(1), stored("kept")),
            (CharacterId(9), stored("gone")),
        ]);
    assert_eq!(
        restarted.note_of(CharacterId(1)).map(CandidateNote::as_str),
        Some("kept")
    );
    assert_eq!(restarted.note_of(CharacterId(9)), None);
}
