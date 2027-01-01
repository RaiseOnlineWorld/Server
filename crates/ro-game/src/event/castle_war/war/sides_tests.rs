//! The two sides of the war (PN 12.0.0, PN 12.0.1): the holder and its allied clan defend, every other clan is a
//! friend of every other and attacks only them; the holder's ally never takes the monument from it.

#![allow(clippy::unwrap_used, reason = "tests")]

use std::num::{NonZeroU8, NonZeroU16};
use std::time::Duration;

use super::*;

const OWNER: ClanId = ClanId(1);
const OWNER_ALLY: ClanId = ClanId(2);
const WOLVES: ClanId = ClanId(3);
const WOLVES_ALLY: ClanId = ClanId(4);
const BEARS: ClanId = ClanId(5);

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

/// A clan of rank 1 whose alliance is led by `alliance`.
fn clan(id: ClanId, alliance: Option<ClanId>) -> WarClan {
    WarClan {
        id,
        alliance,
        place: Some(1),
    }
}

/// The castle of OWNER, whose stored alliance is `stored`; the war's fight begins at minute 10.
fn war(stored: Option<ClanId>) -> CastleWar {
    let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
    CastleWar::begin(
        config(),
        minutes(10),
        minutes(60),
        Some((OWNER, stored)),
        at(0),
    )
}

/// Every clan in, the fight running.
fn fight() -> CastleWar {
    let mut war = war(Some(OWNER));
    for entrant in [
        clan(OWNER, Some(OWNER)),
        clan(OWNER_ALLY, Some(OWNER)),
        clan(WOLVES, Some(WOLVES)),
        clan(WOLVES_ALLY, Some(WOLVES)),
        clan(BEARS, None),
    ] {
        war.enter(Some(entrant), false).unwrap();
    }
    assert!(war.advance(at(10)));
    war
}

fn view_of(war: &CastleWar) -> CastleWarView {
    CastleWarView {
        status: war.status(),
        owner_clan_name: String::new(),
        zone: None,
        level_path: None,
        holder_alliance: war.holder_alliance(),
    }
}

fn side(id: ClanId, alliance: Option<ClanId>) -> Option<SideClan> {
    Some((id, alliance))
}

/// PN 12.0.1: the owner and its ally defend; all other clans are friends and attack only them.
#[test]
fn the_owner_and_its_ally_defend_and_the_others_are_friends() {
    let war = fight();
    let view = view_of(&war);
    assert_eq!(view.holder_alliance, Some(OWNER));
    let defenders = Some(EventSide::Team(DEFENDERS));
    let attackers = Some(EventSide::Team(ATTACKERS));
    assert_eq!(view.side_of(side(OWNER, Some(OWNER))), defenders);
    assert_eq!(view.side_of(side(OWNER_ALLY, Some(OWNER))), defenders);
    assert_eq!(view.side_of(side(WOLVES, Some(WOLVES))), attackers);
    assert_eq!(view.side_of(side(WOLVES_ALLY, Some(WOLVES))), attackers);
    assert_eq!(view.side_of(side(BEARS, None)), attackers);
    assert_eq!(
        view.side_of(None),
        Some(EventSide::Peace),
        "no clan: fights nobody"
    );
    // Through the one target rule: the attackers are friends, the defenders their enemies.
    use crate::event::side::may_fight;
    assert_eq!(may_fight(attackers, attackers), Some(false));
    assert_eq!(may_fight(attackers, defenders), Some(true));
    assert_eq!(may_fight(defenders, defenders), Some(false));
}

/// The sides follow the holder: a clan at the monument defends with its ally, the owner's side attacks now.
#[test]
fn the_sides_follow_the_holder_of_the_monument() {
    let mut war = fight();
    assert!(war.captured(WOLVES, at(12)));
    let view = view_of(&war);
    assert_eq!(view.status.holder, Some(WOLVES));
    assert_eq!(view.holder_alliance, Some(WOLVES));
    assert!(view.is_holder_side(side(WOLVES_ALLY, Some(WOLVES))));
    assert!(!view.is_holder_side(side(OWNER, Some(OWNER))));
    assert_eq!(
        view.side_of(side(OWNER, Some(OWNER))),
        Some(EventSide::Team(ATTACKERS))
    );
    assert_eq!(
        view.side_of(side(BEARS, None)),
        Some(EventSide::Team(ATTACKERS))
    );
}

/// PN 12.0.0: allies cannot attack each other, so the holder's ally never takes the monument from it.
#[test]
fn the_holders_ally_cannot_take_the_monument_from_it() {
    let mut war = fight();
    assert!(war.captured(WOLVES, at(12)));
    assert!(!war.captured(WOLVES_ALLY, at(20)), "its ally holds it");
    assert_eq!(war.status().next_change, Some(at(42)), "the clock runs on");
    assert!(war.captured(BEARS, at(25)));
    assert!(war.captured(WOLVES_ALLY, at(30)), "now from another clan");
    assert_eq!(war.status().holder, Some(WOLVES_ALLY));
}

/// The owner's players bring its alliance: an ally that entered before them defends all the same, and an alliance
/// the owner no longer has leaves its former ally among the attackers.
#[test]
fn the_owners_players_bring_its_alliance() {
    let mut war = war(None);
    war.enter(Some(clan(OWNER_ALLY, Some(OWNER))), false)
        .unwrap();
    war.enter(Some(clan(OWNER, Some(OWNER))), false).unwrap();
    assert!(war.defends(&clan(OWNER_ALLY, Some(OWNER))));
    // Only the owner's side came: nobody attacks.
    war.advance(at(10));
    assert_eq!(war.end(), Some(WarEnd::Cancelled));

    let mut war = war_with_old_ally();
    assert!(!war.defends(&clan(OWNER_ALLY, Some(OWNER))));
    assert!(war.captured(OWNER_ALLY, at(12)), "the former ally attacks");
}

/// The stored alliance names OWNER, but its players come without an ally now.
fn war_with_old_ally() -> CastleWar {
    let mut war = war(Some(OWNER));
    war.enter(Some(clan(OWNER, None)), false).unwrap();
    war.enter(Some(clan(OWNER_ALLY, Some(OWNER))), false)
        .unwrap();
    war.advance(at(10));
    war
}

/// The winner's alliance is known at the end, so the new owner keeps its ally (PN 12.0.0: the owner and its ally
/// defend the castle).
#[test]
fn the_winners_alliance_is_known_at_the_end() {
    let mut war = fight();
    assert!(war.captured(WOLVES, at(12)));
    war.advance(at(42));
    assert_eq!(war.end(), Some(WarEnd::Decided(Some(WOLVES))));
    assert_eq!(war.alliance_of(WOLVES), Some(WOLVES));
    assert_eq!(war.alliance_of(BEARS), None);
    assert_eq!(war.alliance_of(ClanId(99)), None, "took no part");
}

/// During the preparation nobody fights (guessed), and a war that is over decides no side.
#[test]
fn nobody_fights_in_the_preparation_and_after_the_end() {
    let mut war = war(Some(OWNER));
    war.enter(Some(clan(WOLVES, None)), false).unwrap();
    let view = view_of(&war);
    assert_eq!(
        view.side_of(side(WOLVES, None)),
        Some(EventSide::Peace),
        "preparation"
    );
    war.advance(at(70));
    assert_eq!(view_of(&war).side_of(side(WOLVES, None)), None);
}
