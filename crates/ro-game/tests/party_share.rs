//! How a party shares gold, items and experience (plan Phase 6 Task 6, `party::share`): the ported split
//! of `NpcItemGet` (`docs/phase-6/re-party.md` Q9, P6-R4) and the guessed one of the experience.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use ro_content::DropLevelLimit;
#[cfg(feature = "party-gold-outcome")]
use ro_game::party::share::GoldRates;
use ro_game::party::share::{
    GoldMode, PARTY_ITEM_KIND, Receiver, ShareMember, Standing, can_own_box, experience, gold,
    members_here, receiver, split_gold,
};
use ro_game::party::{PartyId, PartyMember, PartyView, PartyVitals};
#[cfg(feature = "party-gold-outcome")]
use ro_protocol::enums::ELootErrorCodes;
use ro_util::CharacterId;

const A: CharacterId = CharacterId(1);
const B: CharacterId = CharacterId(2);
const C: CharacterId = CharacterId(3);
const D: CharacterId = CharacterId(4);
/// An item kind that is no party item (a dagger).
const DAGGER: i32 = 11;
const NO_LIMIT: DropLevelLimit = DropLevelLimit::Unlimited;

fn member(character: CharacterId, level: u8) -> ShareMember {
    ShareMember {
        character,
        standing: Standing {
            level,
            distance_to_victim_m: 10.0,
            alive: true,
        },
    }
}

fn at(mut member: ShareMember, distance: f32) -> ShareMember {
    member.standing.distance_to_victim_m = distance;
    member
}

fn dead(mut member: ShareMember) -> ShareMember {
    member.standing.alive = false;
    member
}

fn sum(shares: &[(CharacterId, i64)]) -> i64 {
    shares.iter().map(|(_, share)| share).sum()
}

#[test]
fn mode_one_is_even() {
    let party = [member(A, 80), member(B, 10), member(C, 45)];
    assert_eq!(
        gold(900, GoldMode::Even, &party),
        [(A, 300), (B, 300), (C, 300)]
    );
}

#[test]
fn mode_three_is_by_level() {
    let party = [member(A, 10), member(B, 20), member(C, 30)];
    assert_eq!(
        gold(1_200, GoldMode::ByLevel, &party),
        [(A, 200), (B, 400), (C, 600)]
    );
    // The setting names the split; a mode the body does not know gives none.
    assert_eq!(GoldMode::from_setting(1), Some(GoldMode::Even));
    assert_eq!(GoldMode::from_setting(2), Some(GoldMode::ByLevel));
    assert_eq!(GoldMode::from_setting(3), Some(GoldMode::ByLevel));
    assert_eq!(GoldMode::from_setting(0), None);
    assert_eq!(GoldMode::from_setting(4), None);
}

#[test]
fn remainder_is_dropped() {
    let party = [member(A, 10), member(B, 20), member(C, 30)];
    // 1000 / 3 = 333, one piece is left; by level 166.67, 333.33 and 500: one piece is left too.
    assert_eq!(
        gold(1_000, GoldMode::Even, &party),
        [(A, 333), (B, 333), (C, 333)]
    );
    assert_eq!(
        gold(1_000, GoldMode::ByLevel, &party),
        [(A, 166), (B, 333), (C, 500)]
    );
    // Fewer pieces than members: nobody gets one, and there is no share of 0 to pay.
    assert!(gold(2, GoldMode::Even, &party).is_empty());
    let split = split_gold(A, 2, GoldMode::Even, &party);
    assert!(split.shares.is_empty());
    // K357 (8), P9-410: the outcome code is kept behind its build flag, off by default.
    #[cfg(feature = "party-gold-outcome")]
    assert_eq!(split.outcome, ELootErrorCodes::LootPartyCoinDistribution);
    // A share of 0 beside a share: 1 of 81 levels of 80 pieces is 0.98.
    assert_eq!(
        gold(80, GoldMode::ByLevel, &[member(A, 80), member(B, 1)]),
        [(A, 79)]
    );
}

#[test]
fn party_factor_is_applied_once() {
    // The generator put the factor of the party's size into the entry; the split adds nothing.
    let four = [member(A, 50), member(B, 50), member(C, 50), member(D, 50)];
    for mode in [GoldMode::Even, GoldMode::ByLevel] {
        assert_eq!(sum(&gold(32_500, mode, &four)), 32_500);
        assert_eq!(gold(32_500, mode, &four[..1]), [(A, 32_500)]);
    }
}

#[test]
fn shares_of_gold_never_exceed_the_pool() {
    // In `f32` each third of i32::MAX is 715,827,904, together 65 pieces too many: the last share is
    // cut, no gold is made.
    let three = [member(A, 60), member(B, 60), member(C, 60)];
    assert_eq!(
        gold(i64::from(i32::MAX), GoldMode::ByLevel, &three),
        [(A, 715_827_904), (B, 715_827_904), (C, 715_827_839)]
    );
    let mut splits = 0;
    for (a, b, c) in (1..=85_u8).flat_map(|n| [(n, 86 - n, 85), (n, 1, 85), (n, n, 7)]) {
        let party = [member(A, a), member(B, b), member(C, c)];
        for pool in [1, 2, 3, 99, 100, 1_001, 32_499, 32_500, i64::from(i32::MAX)] {
            for mode in [GoldMode::Even, GoldMode::ByLevel] {
                let shares = gold(pool, mode, &party);
                assert!(sum(&shares) <= pool, "{a} {b} {c}: {pool} gave {shares:?}");
                assert!(shares.iter().all(|(_, share)| *share > 0), "{shares:?}");
                splits += 1;
            }
        }
    }
    assert_eq!(splits, 85 * 3 * 9 * 2, "vacuum guard");
    // No pool, no share.
    assert!(gold(0, GoldMode::Even, &three).is_empty());
    assert!(gold(-5, GoldMode::ByLevel, &three).is_empty());
}

#[test]
fn dead_member_gets_nothing() {
    let party = [member(A, 40), dead(member(B, 40)), member(C, 40)];
    assert_eq!(gold(1_000, GoldMode::ByLevel, &party), [(A, 500), (C, 500)]);
    assert_eq!(experience(1_000, NO_LIMIT, 0, &party), [(A, 500), (C, 500)]);
}

#[test]
fn member_at_50_m_shares_and_beyond_does_not() {
    let near = at(member(B, 40), 50.0);
    let far = at(member(C, 40), 50.01);
    let nowhere = at(member(D, 40), f32::NAN);
    let party = [member(A, 40), near, far, nowhere];
    assert_eq!(gold(1_000, GoldMode::Even, &party), [(A, 500), (B, 500)]);
    assert_eq!(experience(1_000, NO_LIMIT, 0, &party), [(A, 500), (B, 500)]);
}

fn party_member(character: CharacterId) -> PartyMember {
    PartyMember {
        character,
        player_id: i32::try_from(character.0).unwrap(),
        name: format!("Member{}", character.0),
        class: 1,
        level: 99,
        awake_level: 0,
        channel: None,
        vitals: PartyVitals::default(),
    }
}

/// A member that is not in the game keeps its place in the party for a while (K223 (3)), but neither it
/// nor one in another zone has a share; the others share as if it were not there.
#[test]
fn an_absent_member_gets_no_share() {
    let view = PartyView {
        id: PartyId(7),
        leader: B,
        members: vec![party_member(A), party_member(B), party_member(C)],
        version: 1,
    };
    let here = members_here(&view, |character| {
        // B, the leader, lost its connection.
        (character != B).then_some(Standing {
            level: 30,
            distance_to_victim_m: 1.0,
            alive: true,
        })
    });
    // The level is the one the instance knows, not the copy in the party.
    assert_eq!(
        here.iter()
            .map(|m| (m.character, m.standing.level))
            .collect::<Vec<_>>(),
        [(A, 30), (C, 30)]
    );
    assert_eq!(gold(100, GoldMode::Even, &here), [(A, 50), (C, 50)]);
    assert_eq!(experience(100, NO_LIMIT, 0, &here), [(A, 50), (C, 50)]);
    // It did most of the damage: the item goes to the next one.
    assert_eq!(
        receiver(A, DAGGER, &[(B, 900), (C, 100)], &here),
        Receiver::Given(C)
    );
}

#[test]
fn one_sharer_takes_the_gold_alone() {
    let solo = |character, pool| vec![(character, pool)];
    // Without a party.
    let alone = split_gold(A, 77, GoldMode::ByLevel, &[]);
    assert_eq!(alone.shares, solo(A, 77));
    #[cfg(feature = "party-gold-outcome")]
    assert_eq!(alone.outcome, ELootErrorCodes::LootSoloCoin);
    // The only one of the party near the victim.
    let party = [member(A, 40), dead(member(B, 80))];
    assert_eq!(
        split_gold(A, 77, GoldMode::ByLevel, &party).shares,
        solo(A, 77)
    );
    // Nobody of the party is near it: the gold is not lost.
    let far = [at(member(A, 40), 90.0), dead(member(B, 80))];
    assert_eq!(
        split_gold(A, 77, GoldMode::ByLevel, &far).shares,
        solo(A, 77)
    );
    // The taker is far, one other member is near: the gold is that member's.
    let other = [at(member(A, 40), 90.0), member(B, 80)];
    assert_eq!(
        split_gold(A, 77, GoldMode::ByLevel, &other).shares,
        solo(B, 77)
    );
    // An entry of no pieces pays nobody.
    assert!(split_gold(A, 0, GoldMode::ByLevel, &[]).shares.is_empty());
}

/// The list of gold bonuses (K357 (8): kept behind its build flag, off by default; P9-410).
#[cfg(feature = "party-gold-outcome")]
#[test]
fn premium_of_one_member_changes_only_that_share() {
    let party = [member(A, 40), member(B, 40)];
    let rates = |character| {
        if character == A {
            GoldRates {
                premium: 50,
                gear: 7,
                ..GoldRates::default()
            }
        } else {
            GoldRates::default()
        }
    };
    let paid: Vec<_> = gold(199, GoldMode::Even, &party)
        .into_iter()
        .map(|(character, share)| (character, rates(character).raise(share)))
        .collect();
    // 99 + 49 (49.5) + 6 (6.93): each percent is cut on its own.
    assert_eq!(paid, [(A, 154), (B, 99)]);
    // Every rate counts once.
    let all = GoldRates {
        premium: 1,
        server: 2,
        event: 4,
        gear: 8,
        clan: 16,
        external: 32,
    };
    assert_eq!(all.raise(100), 163);
}

#[test]
fn solo_party_equals_solo() {
    // A pool that `f32` cannot hold stays exact, and a size bonus needs a second sharer.
    let pool = 16_777_217;
    for party in [
        vec![member(A, 57)],
        vec![member(A, 57), dead(member(B, 80))],
        vec![member(A, 57), at(member(B, 80), 51.0)],
    ] {
        assert_eq!(experience(pool, NO_LIMIT, 30, &party), [(A, pool)]);
    }
}

#[test]
fn shares_never_exceed_the_pool() {
    let party = [member(A, 10), member(B, 20), member(C, 30)];
    assert_eq!(
        experience(1_000, NO_LIMIT, 0, &party),
        [(A, 166), (B, 333), (C, 500)]
    );
    let huge = experience(i64::MAX, NO_LIMIT, 0, &party);
    assert_eq!(huge.len(), 3);
    assert!(huge.iter().map(|(_, s)| i128::from(*s)).sum::<i128>() <= i128::from(i64::MAX));
    assert!(experience(0, NO_LIMIT, 0, &party).is_empty());
    // The setting (0: K231 (4)) raises the pool for each sharer beyond the first.
    assert_eq!(
        experience(1_000, NO_LIMIT, 30, &party),
        [(A, 266), (B, 533), (C, 800)]
    );
}

#[test]
fn member_above_the_level_limit_gets_nothing() {
    let party = [member(A, 60), member(B, 61), member(C, 20)];
    assert_eq!(
        experience(800, DropLevelLimit::from_stored(60), 0, &party),
        [(A, 600), (C, 200)]
    );
    assert!(experience(800, DropLevelLimit::from_stored(10), 0, &party).is_empty());
    // Below 1 the column limits nobody, and it never touches the gold.
    assert_eq!(
        experience(141, DropLevelLimit::from_stored(0), 0, &party),
        [(A, 60), (B, 61), (C, 20)]
    );
    assert_eq!(gold(300, GoldMode::Even, &party).len(), 3);
}

#[test]
fn item_given_away_reaches_the_owner() {
    let party = [member(A, 40), member(B, 40), member(C, 40)];
    let damage = [(B, 700), (A, 300)];
    assert_eq!(receiver(A, DAGGER, &damage, &party), Receiver::Given(B));
    assert_eq!(receiver(B, DAGGER, &damage, &party), Receiver::Own);
    // A member that did nothing gives it to the one with the most damage too.
    assert_eq!(receiver(C, DAGGER, &damage, &party), Receiver::Given(B));
    // Of two equal ones the later hitter, as the owner of the box.
    assert_eq!(
        receiver(C, DAGGER, &[(B, 500), (A, 500)], &party),
        Receiver::Given(A)
    );
    // Without a party the taker keeps it, whoever hit the monster.
    assert_eq!(receiver(A, DAGGER, &damage, &[]), Receiver::Own);
    for (receiver, code) in [
        (Receiver::Own, 5),
        (Receiver::Given(B), 4),
        (Receiver::All, 7),
        (Receiver::Nobody, 0),
    ] {
        assert_eq!(u8::from(receiver.code()), code);
    }
}

#[test]
fn far_or_dead_owner_is_chosen_again() {
    let damage = [(B, 700), (A, 300), (D, 100_000)];
    // D is no member (it left the party, or plays for itself): it never receives the party's item.
    let near = [member(A, 40), member(B, 40)];
    assert_eq!(receiver(A, DAGGER, &damage, &near), Receiver::Given(B));
    assert_eq!(
        receiver(A, DAGGER, &damage, &[member(A, 40), dead(member(B, 40))]),
        Receiver::Own
    );
    assert_eq!(
        receiver(
            A,
            DAGGER,
            &damage,
            &[member(A, 40), at(member(B, 40), 50.01)]
        ),
        Receiver::Own
    );
    // Nobody that hit it is left: the item stays in the box.
    assert_eq!(
        receiver(
            C,
            DAGGER,
            &damage,
            &[dead(member(A, 40)), dead(member(B, 40)), member(C, 40)]
        ),
        Receiver::Nobody
    );
    // No damage is no claim.
    assert_eq!(receiver(A, DAGGER, &[(A, 0)], &near), Receiver::Nobody);
}

#[test]
fn a_party_item_goes_to_everybody() {
    assert_eq!(PARTY_ITEM_KIND, 190);
    let party = [member(A, 40), member(B, 40)];
    assert_eq!(
        receiver(A, PARTY_ITEM_KIND, &[(B, 700)], &party),
        Receiver::All
    );
    assert_eq!(receiver(A, PARTY_ITEM_KIND, &[], &[]), Receiver::Own);
}

#[test]
fn below_five_percent_owns_nothing() {
    assert!(!can_own_box(49, 1_000, 5));
    assert!(can_own_box(50, 1_000, 5));
    // 5 % of 999 is 49.95: 49 is below it.
    assert!(!can_own_box(49, 999, 5));
    assert!(can_own_box(50, 999, 5));
    assert!(!can_own_box(0, 0, 5));
    assert!(!can_own_box(0, 1_000, 0));
    assert!(can_own_box(i64::MAX, i64::MAX, 5));
}

#[test]
fn a_party_reaches_five_percent_together() {
    let (a, b) = (30, 20);
    assert!(!can_own_box(a, 1_000, 5) && !can_own_box(b, 1_000, 5));
    assert!(can_own_box(a + b, 1_000, 5));
}
