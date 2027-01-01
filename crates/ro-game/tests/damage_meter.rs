//! The damage meter of a party (plan Phase 6 Task 9, `party::meter`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_content::MagicId;
#[cfg(feature = "party-meter-skills")]
use ro_game::party::meter::MAX_SKILLS;
use ro_game::party::meter::{Meter, Side, applied};
use ro_game::party::{PartyId, PartyMember, PartyView, PartyVitals};
use ro_util::CharacterId;

const LEADER: CharacterId = CharacterId(1);
const MEMBER: CharacterId = CharacterId(2);
const STRANGER: CharacterId = CharacterId(9);
const ARROW: Option<MagicId> = Some(MagicId(500));

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + second).unwrap()
}

fn view() -> PartyView {
    let member = |character: CharacterId| PartyMember {
        character,
        player_id: i32::try_from(character.0).unwrap(),
        name: format!("Member{}", character.0),
        class: 1,
        level: 50,
        awake_level: 0,
        channel: None,
        vitals: PartyVitals::default(),
    };
    PartyView {
        id: PartyId(3),
        leader: LEADER,
        members: vec![member(LEADER), member(MEMBER)],
        version: 1,
    }
}

/// A meter that counts both members from second 0.
fn meter() -> Meter {
    let mut meter = Meter::default();
    meter.keep(&BTreeSet::from([LEADER, MEMBER]), at(0));
    meter
}

/// (character, damage) of each member in the view.
fn damage(meter: &Meter) -> Vec<(CharacterId, i64)> {
    let snapshot = meter.snapshot(&view(), at(0));
    snapshot
        .members
        .iter()
        .map(|m| (m.character, m.damage))
        .collect()
}

#[test]
fn overkill_is_not_counted() {
    // A blow of 500 on 30 HP: the HP go to 0 (or below, as the body writes them), 30 are counted.
    assert_eq!(applied(30, 0), 30);
    assert_eq!(applied(30, -470), 30);
    assert_eq!(applied(1_000, 500), 500);
    assert_eq!(applied(500, 700), 0, "healing");
    assert_eq!(applied(0, 0), 0);
    let mut meter = meter();
    meter.record(MEMBER, None, applied(30, -470), at(1));
    meter.record(MEMBER, None, applied(500, 700), at(2));
    assert_eq!(damage(&meter), [(LEADER, 0), (MEMBER, 30)]);
    // The healing did not count as a blow either.
    let snapshot = meter.snapshot(&view(), at(3));
    assert_eq!(snapshot.members[1].last_damage_at, Some(at(1)));
}

#[test]
fn the_view_adds_the_members_up() {
    let mut meter = meter();
    meter.record(LEADER, ARROW, 100, at(1));
    meter.record(LEADER, None, 20, at(2));
    meter.record(LEADER, ARROW, 100, at(3));
    meter.record(MEMBER, None, 80, at(4));
    meter.record(STRANGER, None, 1_000, at(5));
    meter.killed(LEADER, Side::Monster);
    meter.killed(LEADER, Side::Monster);
    meter.killed(MEMBER, Side::Player);
    meter.died(MEMBER, Side::Monster);
    meter.died(LEADER, Side::Player);
    let snapshot = meter.snapshot(&view(), at(120));
    assert_eq!((snapshot.damage, snapshot.highest_damage), (300, 220));
    assert_eq!((snapshot.monster_kills, snapshot.player_kills), (2, 1));
    assert_eq!((snapshot.monster_deaths, snapshot.player_deaths), (1, 1));
    let leader = &snapshot.members[0];
    assert_eq!((leader.character, leader.damage), (LEADER, 220));
    // K357 (8), P9-409: the per-skill table is kept behind its build flag, off by default.
    #[cfg(feature = "party-meter-skills")]
    assert_eq!(
        leader
            .skills
            .iter()
            .map(|(k, v)| (*k, *v))
            .collect::<Vec<_>>(),
        [(None, 20), (ARROW, 200)]
    );
    assert_eq!((leader.monster_kills, leader.player_deaths), (2, 1));
    // 220 in two minutes; in the first seconds a minute counts as a whole one.
    assert_eq!(leader.per_minute, 110);
    assert_eq!(meter.snapshot(&view(), at(6)).members[0].per_minute, 220);
}

/// Official guide F 30901 (2026-07-16): only party leaders can reset the meter.
#[test]
fn only_the_leader_resets_the_meter() {
    let mut meter = meter();
    meter.record(LEADER, None, 70, at(1));
    meter.record(MEMBER, None, 50, at(1));
    meter.killed(MEMBER, Side::Monster);
    // A member, and one that was kicked meanwhile, reset nothing.
    meter.reset_by(MEMBER, &view(), at(10));
    assert_eq!(damage(&meter), [(LEADER, 70), (MEMBER, 50)]);
    meter.reset_by(STRANGER, &view(), at(11));
    assert_eq!(damage(&meter), [(LEADER, 70), (MEMBER, 50)]);
    // The leader resets everybody.
    meter.reset_by(LEADER, &view(), at(13));
    assert_eq!(damage(&meter), [(LEADER, 0), (MEMBER, 0)]);
    let member = meter.snapshot(&view(), at(13)).members.remove(1);
    assert_eq!((member.joined_at, member.counted_from), (at(0), at(13)));
    assert_eq!((member.monster_kills, member.last_damage_at), (0, None));
    #[cfg(feature = "party-meter-skills")]
    assert!(member.skills.is_empty());
}

/// The per-skill table (K357 (8): kept behind its build flag, off by default; P9-409).
#[cfg(feature = "party-meter-skills")]
#[test]
fn meter_is_bounded() {
    let mut meter = meter();
    let skills = i32::try_from(MAX_SKILLS).unwrap();
    for skill in 0..skills + 10 {
        meter.record(LEADER, Some(MagicId(skill)), 1, at(1));
    }
    // A known skill still counts for itself.
    meter.record(LEADER, Some(MagicId(0)), 5, at(2));
    let leader = meter.snapshot(&view(), at(3)).members.remove(0);
    assert_eq!(leader.skills.len(), 64);
    assert_eq!(leader.skills[&Some(MagicId(0))], 6);
    assert_eq!(leader.other_skills, 10);
    assert_eq!(leader.damage, i64::from(skills) + 15, "nothing is lost");
}

#[test]
fn the_sums_hold_at_the_end_of_their_range() {
    let mut meter = meter();
    for skill in 0..10 {
        meter.record(LEADER, Some(MagicId(skill)), 1, at(1));
    }
    let leader = meter.snapshot(&view(), at(3)).members.remove(0);
    assert_eq!(leader.damage, 10, "every skill's damage counts");
    // The sums hold at the end of their range.
    for _ in 0..3 {
        meter.record(LEADER, None, i32::MAX, at(4));
    }
    let snapshot = meter.snapshot(&view(), at(4));
    assert_eq!(snapshot.members[0].per_minute, i32::MAX);
}

#[test]
fn leaving_drops_the_counts() {
    let mut meter = meter();
    meter.record(LEADER, None, 70, at(1));
    meter.record(MEMBER, None, 50, at(1));
    meter.keep(&BTreeSet::from([LEADER]), at(2));
    assert_eq!(damage(&meter), [(LEADER, 70)]);
    // A hit that lands after the leave counts for nobody, and a new join starts at 0.
    meter.record(MEMBER, None, 50, at(3));
    meter.keep(&BTreeSet::from([LEADER, MEMBER]), at(4));
    assert_eq!(damage(&meter), [(LEADER, 70), (MEMBER, 0)]);
    let member = meter.snapshot(&view(), at(5)).members.remove(1);
    assert_eq!(member.joined_at, at(4));
}

#[test]
fn one_answer_a_second() {
    let mut meter = meter();
    let start = Instant::now();
    let after = |millis| start + Duration::from_millis(millis);
    assert!(meter.answers(LEADER, start));
    assert!(!meter.answers(LEADER, after(999)));
    assert!(meter.answers(MEMBER, after(999)), "each client for itself");
    // The refused request did not move the second.
    assert!(meter.answers(LEADER, after(1_000)));
    assert!(!meter.answers(LEADER, after(1_001)));
    assert!(!meter.answers(STRANGER, start), "in no party");
}

/// `Client_SyncDPSMeter` (RE batch 15): raw damage, each member's percent of the party and ratio to the
/// highest, the sums, the times in the server's local time (UTC here), and 0 shares when nobody hit.
#[test]
fn the_answer_holds_the_shares_and_the_sums() {
    use ro_game::party::meter::sync;
    use ro_game::server_zone::ServerZone;
    let zone = ServerZone::from_hours(0).unwrap();
    let mut meter = meter();
    let quiet = sync(&meter.snapshot(&view(), at(5)), at(5), zone);
    let shares: Vec<f32> = quiet
        .user_dps_metrics
        .unwrap()
        .iter()
        .map(|s| s.contribution_percentage + s.ratio_by_higger)
        .collect();
    assert_eq!(shares, [0.0, 0.0], "no damage, no share");
    meter.record(LEADER, None, 300, at(10));
    meter.record(MEMBER, ARROW, 100, at(20));
    meter.killed(LEADER, Side::Monster);
    meter.died(MEMBER, Side::Player);
    let answer = sync(&meter.snapshot(&view(), at(60)), at(60), zone);
    assert_eq!(answer.total_damage, Some(400));
    assert_eq!(answer.total_all_monster_kill_count, Some(1));
    assert_eq!(answer.total_all_player_death_count, Some(1));
    let ticks = |second: i64| {
        Timestamp::from_second(1_800_000_000 + second)
            .unwrap()
            .as_millisecond()
            * 10_000
            + 621_355_968_000_000_000
    };
    assert_eq!(answer.re_calculation_time.unwrap().ticks, ticks(60));
    assert_eq!(answer.party_creation_time.unwrap().ticks, ticks(0));
    let stats = answer.user_dps_metrics.unwrap();
    let leader = stats.iter().find(|s| s.id == 1).unwrap();
    assert_eq!(
        (leader.total_damage, leader.total_kill_monster_count),
        (300, 1)
    );
    assert_eq!(leader.contribution_percentage, 75.0);
    assert_eq!(leader.ratio_by_higger, 1.0);
    assert_eq!(leader.last_damage_time.ticks, ticks(10));
    assert!(leader.is_dirty);
    let member = stats.iter().find(|s| s.id == 2).unwrap();
    assert_eq!(member.contribution_percentage, 25.0);
    assert_eq!(member.ratio_by_higger, 100.0 / 300.0);
    assert_eq!(member.total_death_player_count, 1);
}
