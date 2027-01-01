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
/// The clan that led the owner's alliance when the castle's row was stored.
const OLD_LEADER: ClanId = ClanId(6);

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

/// OWNER_ALLY without a place in the ranking, of the alliance the stored row names.
fn unranked_former_ally() -> WarClan {
    WarClan {
        place: None,
        ..clan(OWNER_ALLY, Some(OWNER))
    }
}

/// PN 10.0.0: only the first clans of the ranking and the owner's side enter. A clan that the stored alliance let in
/// as the owner's ally, before any of the owner's players came, takes no part once they bring another alliance and it
/// is not among the first: it cannot take the monument, it is no attacker that keeps the war from being cancelled, and
/// its next player is refused (review event-3).
#[test]
fn a_former_ally_let_in_before_the_owner_must_be_among_the_first_once_it_attacks() {
    // Without another attacker the war does not take place.
    let mut alone = war(Some(OWNER));
    alone.enter(Some(unranked_former_ally()), false).unwrap();
    alone.enter(Some(clan(OWNER, None)), false).unwrap();
    alone.advance(at(10));
    assert_eq!(alone.end(), Some(WarEnd::Cancelled));

    let mut war = war(Some(OWNER));
    war.enter(Some(unranked_former_ally()), false).unwrap();
    assert!(
        war.defends(&unranked_former_ally()),
        "vacuum guard: it came in on the owner's side"
    );
    war.enter(Some(clan(OWNER, None)), false).unwrap();
    war.enter(Some(clan(WOLVES, None)), false).unwrap();
    assert!(war.advance(at(10)));
    assert_eq!(war.end(), None, "vacuum guard: the fight runs");
    assert!(!war.captured(OWNER_ALLY, at(12)), "it takes no part");
    assert_eq!(
        war.enter(Some(unranked_former_ally()), false),
        Err(WarRefusal::Rank)
    );
    assert!(war.captured(WOLVES, at(13)), "a clan of the ranking does");
}

/// The clans it takes no part of any more are told once, for the director to put their players out; a former ally of
/// the ranking stays and attacks, and the same alliance brought again changes nothing.
#[test]
fn the_clans_the_war_puts_out_are_told_once() {
    let mut war = war(Some(OWNER));
    war.enter(Some(unranked_former_ally()), false).unwrap();
    war.enter(Some(clan(BEARS, Some(OWNER))), false).unwrap();
    assert_eq!(war.take_put_out(), [], "nothing yet");
    war.enter(Some(clan(OWNER, None)), false).unwrap();
    assert_eq!(war.take_put_out(), [OWNER_ALLY]);
    assert_eq!(war.take_put_out(), [], "told once");
    assert!(!war.defends(&clan(BEARS, Some(OWNER))), "BEARS attacks now");
    war.enter(Some(clan(OWNER, None)), false).unwrap();
    assert_eq!(war.take_put_out(), [], "the same alliance again");
    war.advance(at(10));
    assert!(
        war.captured(BEARS, at(12)),
        "a former ally of the ranking attacks"
    );
}

/// A clan's place is the best one its players brought, not the last one (guessed): a later player that brings no place
/// (a new member, or one the ranking service did not tell yet) does not put out a clan of the ranking, and a player that
/// brings none does not let a put-out clan back in.
#[test]
fn a_clans_place_is_the_best_one_its_players_brought() {
    let ranked_ally = WarClan {
        place: Some(3),
        ..clan(OWNER_ALLY, Some(OWNER))
    };
    let mut war = war(Some(OWNER));
    war.enter(Some(ranked_ally), false).unwrap();
    war.enter(Some(unranked_former_ally()), false).unwrap();
    war.enter(Some(clan(OWNER, None)), false).unwrap();
    assert!(
        !war.defends(&unranked_former_ally()),
        "vacuum guard: it attacks now"
    );
    assert_eq!(war.take_put_out(), [], "its first player brought place 3");
    war.enter(Some(clan(WOLVES, None)), false).unwrap();
    war.advance(at(10));
    assert!(war.captured(OWNER_ALLY, at(12)), "it takes part");

    // The other way: a clan put out stays out when its next player brings no place either.
    let mut out = self::war(Some(OWNER));
    out.enter(Some(unranked_former_ally()), false).unwrap();
    out.enter(Some(clan(OWNER, None)), false).unwrap();
    assert_eq!(out.take_put_out(), [OWNER_ALLY], "vacuum guard: put out");
    assert_eq!(
        out.enter(Some(unranked_former_ally()), false),
        Err(WarRefusal::Rank)
    );
}

/// While no player of the owner came, a clan whose alliance the owner leads shows that the stored row is stale: it
/// enters on the owner's side without a place, and the owner's alliance is its (guessed). Once the owner's players said
/// the alliance, theirs counts and such a claim alone lets nobody in.
#[test]
fn an_ally_of_the_owner_shows_the_owners_alliance_before_its_players_come() {
    let mut war = war(None);
    assert_eq!(war.enter(Some(unranked_former_ally()), false), Ok(()));
    assert!(war.defends(&unranked_former_ally()));
    assert_eq!(war.alliance_of(OWNER), Some(OWNER));
    war.enter(Some(clan(OWNER, Some(OWNER))), false).unwrap();
    assert_eq!(war.take_put_out(), [], "the owner's players say the same");

    // The stored row names another alliance: its unranked clan is put out when the owner's ally shows the live one.
    let mut stale = self::war(Some(OLD_LEADER));
    let old_ally = WarClan {
        id: BEARS,
        alliance: Some(OLD_LEADER),
        place: None,
    };
    stale.enter(Some(old_ally), false).unwrap();
    assert!(
        stale.defends(&old_ally),
        "vacuum guard: the stored row let it in"
    );
    stale.enter(Some(unranked_former_ally()), false).unwrap();
    assert_eq!(stale.take_put_out(), [BEARS]);

    // The owner's players came and said it has no ally: the claim lets nobody in.
    let mut said = self::war(None);
    said.enter(Some(clan(OWNER, None)), false).unwrap();
    assert_eq!(
        said.enter(Some(unranked_former_ally()), false),
        Err(WarRefusal::Rank)
    );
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

/// K424 (5): when the clan that holds the castle disbands during the war, its former allies outside the first places of
/// the ranking are put out, as with an alliance change; a former ally of the ranking stays and attacks.
#[test]
fn a_disbanded_owners_former_allies_outside_the_ranking_are_put_out() {
    let ranked_ally = WarClan {
        place: Some(3),
        ..clan(BEARS, Some(OWNER))
    };
    let mut war = war(Some(OWNER));
    war.enter(Some(clan(OWNER, Some(OWNER))), false).unwrap();
    war.enter(Some(unranked_former_ally()), false).unwrap();
    war.enter(Some(ranked_ally), false).unwrap();
    war.enter(Some(clan(WOLVES, None)), false).unwrap();
    assert!(war.advance(at(10)));
    assert!(
        war.defends(&unranked_former_ally()),
        "vacuum guard: the ally defends"
    );
    assert_eq!(war.take_put_out(), [], "vacuum guard: nobody is out yet");
    war.owner_disbanded();
    assert_eq!(war.take_put_out(), [OWNER_ALLY]);
    assert!(!war.captured(OWNER_ALLY, at(12)), "it takes no part");
    assert_eq!(
        war.enter(Some(unranked_former_ally()), false),
        Err(WarRefusal::Rank)
    );
    assert!(
        war.captured(BEARS, at(13)),
        "a former ally of the ranking attacks"
    );
}
