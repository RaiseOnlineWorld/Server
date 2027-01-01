//! K410 (10) (user, 2026-12-29; PN 12.0.1, forum thread 20959): the defending side wins after holding the monument
//! 30 minutes without a capture, counted from the fight's start or the last capture: the owner's side too.

#![allow(clippy::unwrap_used, reason = "tests")]

use std::num::{NonZeroU8, NonZeroU16};
use std::time::Duration;

use super::*;

const OWNER: ClanId = ClanId(1);
const WOLVES: ClanId = ClanId(3);

fn config() -> CastleWarConfig {
    CastleWarConfig {
        hold_minutes: NonZeroU16::new(30).unwrap(),
        maximum_clans: NonZeroU8::new(15).unwrap(),
        clan_seats: NonZeroU16::new(5).unwrap(),
        maximum_players: NonZeroU16::new(50).unwrap(),
        tax_share_percent: 3,
        tax_percent: None,
        maximum_tax_balance: None,
        level_path: None,
        refused_skills: Vec::new(),
        refused_on_war_objects: Vec::new(),
    }
}

fn at(minutes: i64) -> Timestamp {
    Timestamp::from_second(1_797_937_200 + minutes * 60).unwrap()
}

/// The castle of OWNER: 10 minutes of preparation, the fight until minute 70 (60 minutes, as officially).
fn fight() -> CastleWar {
    let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
    let mut war = CastleWar::begin(
        config(),
        minutes(10),
        minutes(70),
        Some((OWNER, None)),
        at(0),
    );
    for clan in [OWNER, WOLVES] {
        let entrant = WarClan {
            id: clan,
            alliance: None,
            place: Some(1),
        };
        war.enter(Some(entrant), false).unwrap();
    }
    assert!(war.advance(at(10)));
    war
}

/// Nobody captures the monument: the owner's side wins 30 minutes after the fight's start.
#[test]
fn the_owner_wins_after_holding_thirty_minutes_from_the_fights_start() {
    let mut war = fight();
    assert_eq!(war.status().holder, Some(OWNER));
    assert_eq!(war.status().next_change, Some(at(40)));
    assert!(!war.advance(at(39)));
    assert_eq!(war.end(), None, "vacuum guard: it still runs");
    assert!(war.advance(at(40)));
    assert_eq!(war.end(), Some(WarEnd::Decided(Some(OWNER))));
}

/// A capture by the owner's side starts its 30 minutes again.
#[test]
fn a_recapture_restarts_the_defenders_thirty_minutes() {
    let mut war = fight();
    assert!(war.captured(WOLVES, at(12)));
    assert_eq!(war.status().next_change, Some(at(42)));
    assert!(war.captured(OWNER, at(20)), "taken back");
    assert_eq!(war.status().next_change, Some(at(50)));
    assert!(!war.advance(at(49)));
    assert!(war.advance(at(50)));
    assert_eq!(war.end(), Some(WarEnd::Decided(Some(OWNER))));
}

/// Taken back too late to be held 30 minutes: the end of the hour decides, and the owner's side destroyed it last.
#[test]
fn a_late_recapture_wins_at_the_end_of_the_hour() {
    let mut war = fight();
    assert!(war.captured(WOLVES, at(30)));
    assert!(war.captured(OWNER, at(55)));
    assert_eq!(war.status().next_change, Some(at(70)));
    assert!(!war.advance(at(69)));
    assert!(war.advance(at(70)));
    assert_eq!(war.end(), Some(WarEnd::Decided(Some(OWNER))));
}

/// A castle without an owner has no defender before a capture: no clock runs for nobody.
#[test]
fn a_free_castle_has_no_defenders_clock() {
    let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
    let mut war = CastleWar::begin(config(), minutes(10), minutes(70), None, at(0));
    let entrant = WarClan {
        id: WOLVES,
        alliance: None,
        place: Some(1),
    };
    war.enter(Some(entrant), false).unwrap();
    war.advance(at(10));
    assert_eq!(war.status().next_change, Some(at(70)));
    assert!(!war.advance(at(40)));
    assert_eq!(war.end(), None);
}
