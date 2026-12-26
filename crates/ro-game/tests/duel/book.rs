//! The state machine of the duels ([`ro_game::duel::DuelBook`]).

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_game::duel::{Asked, DuelBook, DuelDue, DuelRefusal, DuelRules, Ended, Place};
use ro_game::unit::PlayerId;
use ro_protocol::enums::DualWinnerMode;
use slotmap::SlotMap;

fn four() -> [PlayerId; 4] {
    let mut keys: SlotMap<PlayerId, ()> = SlotMap::with_key();
    [(); 4].map(|()| keys.insert(()))
}

fn rules() -> DuelRules {
    DuelRules::default()
}

/// Everybody stands at the centre.
fn together(_: PlayerId) -> Option<Place> {
    Some(Place {
        position: Vec3::ZERO,
        able: true,
    })
}

/// A book whose first two players started at `now`.
fn running([a, b, ..]: [PlayerId; 4], now: Instant) -> DuelBook {
    let mut book = DuelBook::default();
    assert_eq!(book.ask(a, b, now, &rules()), Ok(Asked::Question));
    assert!(book.accept(b, a));
    for who in [a, b] {
        book.place(who).unwrap();
    }
    for who in [a, b] {
        book.ready(who).unwrap();
    }
    assert_eq!(book.start(a, Vec3::ZERO, now), Some([a, b]));
    book
}

#[test]
fn duel_needs_both_agreements() {
    let now = Instant::now();
    let players @ [a, b, c, _] = four();
    let mut book = DuelBook::default();
    assert!(!book.accept(b, a), "nobody asked");
    assert_eq!(book.ask(a, b, now, &rules()), Ok(Asked::Question));
    assert!(
        !book.is_busy(a) && !book.is_busy(b),
        "a question binds nobody"
    );
    assert!(!book.accept(a, b), "the asker does not answer itself");
    assert!(!book.accept(c, a), "nor does a third player");
    assert_eq!(book.place(a), None, "no window yet");
    assert!(book.accept(b, a));
    assert!(book.is_busy(a) && book.is_busy(b));
    assert_eq!(book.ready(a), None, "ready before the stakes");
    assert!(!book.place(a).unwrap().both);
    assert_eq!(book.place(a), None, "once each");
    assert_eq!(book.ready(a), None, "ready before the partner's stake");
    assert!(book.place(b).unwrap().both);
    assert!(!book.ready(a).unwrap().both);
    assert_eq!(book.ready(a), None, "once each");
    assert_eq!(book.start(a, Vec3::ZERO, now), None, "one is not ready");
    assert!(book.ready(b).unwrap().both);
    assert_eq!(book.start(a, Vec3::ZERO, now), Some([a, b]));
    // The same steps as the helper of the other tests.
    assert!(running(players, now).is_busy(a));
}

/// Two challenges at once: a player asked by two hears the first only, mutual questions are one duel,
/// and who asks gives up what it was asked.
#[test]
fn two_challenges_at_once() {
    let now = Instant::now();
    let [a, b, c, _] = four();
    let mut book = DuelBook::default();
    assert_eq!(book.ask(a, b, now, &rules()), Ok(Asked::Question));
    assert_eq!(
        book.ask(c, b, now, &rules()),
        Err(DuelRefusal::PvpDualalready)
    );
    assert_eq!(book.ask(b, a, now, &rules()), Ok(Asked::Answer));
    // Mutual, seen from the other side: b asks c instead, and a's question is gone.
    assert_eq!(book.ask(b, c, now, &rules()), Ok(Asked::Question));
    assert!(!book.has_asked(a, b));
    assert!(!book.accept(b, a));
    assert!(book.accept(c, b));
    assert_eq!(
        book.ask(a, c, now + Duration::from_secs(3), &rules()),
        Err(DuelRefusal::PvpDualalready),
        "third_player_cannot_join"
    );
    assert_eq!(
        book.ask(b, a, now + Duration::from_secs(3), &rules()),
        Err(DuelRefusal::PvpDualalready),
        "nor is he fetched by one of the two"
    );
}

#[test]
fn a_question_ends_by_its_time_and_cannot_be_repeated_at_once() {
    let now = Instant::now();
    let [a, b, c, _] = four();
    let mut book = DuelBook::default();
    assert_eq!(book.ask(a, b, now, &rules()), Ok(Asked::Question));
    assert_eq!(
        book.ask(a, c, now + Duration::from_millis(2_999), &rules()),
        Err(DuelRefusal::PvpDualStateError)
    );
    assert!(book.has_asked(a, b), "a refused question changes nothing");
    assert_eq!(
        book.sweep(now + Duration::from_millis(29_999), &rules(), together),
        vec![]
    );
    assert!(book.has_asked(a, b));
    assert_eq!(
        book.sweep(now + Duration::from_secs(30), &rules(), together),
        vec![],
        "silently"
    );
    assert!(!book.has_asked(a, b));
    assert!(!book.accept(b, a));
    // The place of the question is free for others now, not for the same asker.
    let then = now + Duration::from_secs(30);
    assert_eq!(
        book.ask(a, b, then, &rules()),
        Err(DuelRefusal::PvpDualStateError)
    );
    assert_eq!(book.ask(c, b, then, &rules()), Ok(Asked::Question));
    book.forget(c);
    let later = now + Duration::from_secs(60);
    assert_eq!(book.ask(a, b, later, &rules()), Ok(Asked::Question));
}

#[test]
fn the_window_closes_when_a_side_cannot_go_on() {
    let now = Instant::now();
    let [a, b, ..] = four();
    for (position, able, closes) in [
        (Vec3::X * 999.0, true, false),
        (Vec3::X * 1_000.0, true, true),
        (Vec3::ZERO, false, true),
    ] {
        let mut book = DuelBook::default();
        assert_eq!(book.ask(a, b, now, &rules()), Ok(Asked::Question));
        assert!(book.accept(b, a));
        let due = book.sweep(now, &rules(), |who| {
            if who == b {
                Some(Place { position, able })
            } else {
                together(who)
            }
        });
        let expected = if closes {
            vec![DuelDue::WindowClosed([a, b])]
        } else {
            vec![]
        };
        assert_eq!(due, expected, "{position} {able}");
        assert_eq!(book.is_busy(a), !closes);
    }
}

#[test]
fn the_fight_begins_after_the_countdown_and_ends_after_the_longest_time() {
    let now = Instant::now();
    let players @ [a, b, ..] = four();
    let mut book = running(players, now);
    assert_eq!(
        book.sweep(now + Duration::from_millis(2_999), &rules(), together),
        vec![]
    );
    assert_eq!(
        book.sweep(now + Duration::from_secs(3), &rules(), together),
        vec![DuelDue::Fight([a, b])]
    );
    assert_eq!(
        book.sweep(now + Duration::from_millis(299_999), &rules(), together),
        vec![],
        "told once"
    );
    let over = Ended {
        result: None,
        mode: None,
        sides: [a, b],
    };
    assert_eq!(
        book.sweep(now + Duration::from_secs(300), &rules(), together),
        vec![DuelDue::Over(over)]
    );
    assert!(!book.is_busy(a) && !book.is_busy(b));
}

/// Who stays outside the ring for 5 s loses; a step back in starts the time again; both out since the
/// same tick is nobody's win, and of two who left one after the other the first loses.
#[test]
fn leaving_the_ring_loses() {
    let now = Instant::now();
    let players @ [a, b, ..] = four();
    let at = |s: u64| now + Duration::from_secs(s);
    let out = |who: PlayerId, gone: &[PlayerId]| {
        let x = if gone.contains(&who) {
            2_601.0
        } else {
            2_600.0
        };
        Some(Place {
            position: Vec3::X * x,
            able: true,
        })
    };
    let lost = |winner, loser| {
        DuelDue::Over(Ended {
            result: Some((winner, loser)),
            mode: Some(DualWinnerMode::DistanceDual),
            sides: [a, b],
        })
    };
    let mut book = running(players, now);
    assert_eq!(
        book.sweep(at(3), &rules(), |who| out(who, &[])),
        vec![DuelDue::Fight([a, b])],
        "the edge of the ring is inside"
    );
    assert_eq!(book.sweep(at(4), &rules(), |who| out(who, &[a])), vec![]);
    assert_eq!(book.sweep(at(8), &rules(), |who| out(who, &[])), vec![]);
    assert_eq!(book.sweep(at(9), &rules(), |who| out(who, &[a])), vec![]);
    assert_eq!(book.sweep(at(13), &rules(), |who| out(who, &[a])), vec![]);
    assert_eq!(
        book.sweep(at(14), &rules(), |who| out(who, &[a])),
        vec![lost(b, a)]
    );

    let mut book = running(players, now);
    let _ = book.sweep(at(4), &rules(), |who| out(who, &[a, b]));
    let due = book.sweep(at(9), &rules(), |who| out(who, &[a, b]));
    assert_eq!(
        due,
        vec![DuelDue::Over(Ended {
            result: None,
            mode: None,
            sides: [a, b],
        })]
    );

    let mut book = running(players, now);
    let _ = book.sweep(at(4), &rules(), |who| out(who, &[b]));
    let _ = book.sweep(at(5), &rules(), |who| out(who, &[a, b]));
    // A late tick finds both times over.
    assert_eq!(
        book.sweep(at(20), &rules(), |who| out(who, &[a, b])),
        vec![lost(a, b)]
    );
}

/// One end per duel: the second loss of the same duel, whoever's, finds none. Both have a truce of 10 s.
#[test]
fn a_duel_is_decided_once() {
    let now = Instant::now();
    let players @ [a, b, ..] = four();
    let mut book = running(players, now);
    let ended = book.lose(a, DualWinnerMode::Hp, now).unwrap();
    assert_eq!(ended.result, Some((b, a)));
    assert_eq!(ended.mode, Some(DualWinnerMode::Hp));
    assert_eq!(book.lose(b, DualWinnerMode::Hp, now), None);
    assert_eq!(book.lose(a, DualWinnerMode::Logout, now), None);
    assert_eq!(
        book.sweep(now + Duration::from_millis(9_999), &rules(), together),
        vec![]
    );
    let mut due = book.sweep(now + Duration::from_secs(10), &rules(), together);
    due.sort_by_key(|d| matches!(d, DuelDue::TruceOver(who) if *who == b));
    assert_eq!(due, vec![DuelDue::TruceOver(a), DuelDue::TruceOver(b)]);
    assert_eq!(
        book.sweep(now + Duration::from_secs(20), &rules(), together),
        vec![]
    );
}

#[test]
fn a_player_that_left_leaves_nothing_behind() {
    let now = Instant::now();
    let players @ [a, b, c, _] = four();
    let mut book = running(players, now);
    book.lose(a, DualWinnerMode::Logout, now).unwrap();
    assert_eq!(book.forget(a), None);
    assert_eq!(
        book.sweep(now + Duration::from_secs(10), &rules(), together),
        vec![DuelDue::TruceOver(b)],
        "no truce of the player that left"
    );
    // Out of a window: the other one is told; out of a question: it is gone.
    let later = now + Duration::from_secs(20);
    assert_eq!(book.ask(b, c, later, &rules()), Ok(Asked::Question));
    assert!(book.accept(c, b));
    assert_eq!(book.forget(c), Some([b, c]));
    assert!(!book.is_busy(b));
    let later = later + Duration::from_secs(20);
    assert_eq!(book.ask(b, c, later, &rules()), Ok(Asked::Question));
    assert_eq!(book.forget(b), None);
    assert!(!book.has_asked(b, c));
}
