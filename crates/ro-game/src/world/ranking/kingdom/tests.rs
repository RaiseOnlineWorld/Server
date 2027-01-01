#![allow(clippy::unwrap_used, reason = "test code")]

use super::*;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + second).unwrap()
}

/// F 18550: the king sets 0 to 3 %; 0 removes the tax. The tax is rounded down (guessed).
#[test]
fn the_tax_is_zero_to_three_percent_of_the_price() {
    let mut kingdom = Kingdom::after_election(Nation::Karus);
    assert_eq!(kingdom.tax().percent(), 0, "no tax at the start (guessed)");
    assert_eq!(kingdom.set_tax(4), Err(KingdomRefusal::Tax));
    assert_eq!(kingdom.tax().percent(), 0);
    kingdom.set_tax(3).unwrap();
    let rate = kingdom.tax();
    assert_eq!(rate.of(Gold(1_000)), Some(Gold(30)));
    assert_eq!(rate.of(Gold(99)), Some(Gold(2)), "2.97 rounded down");
    assert_eq!(rate.of(Gold(-1)), None);
    assert_eq!(rate.of(Gold(i64::MAX)), None);
    assert_eq!(TaxRate::new(0).unwrap().of(Gold(1_000)), Some(Gold(0)));
    assert_eq!(TaxRate::new(TAX_PERCENT_MAX + 1), None);
}

/// F 18550: the tax is paid in the buyer's kingdom and in Hagard; nowhere else (whose king is paid in Hagard is
/// guessed: the buyer's own).
#[test]
fn the_tax_is_paid_in_the_own_kingdom_and_in_hagard() {
    let cases = [
        (Nation::Karus, 2000, true),
        (Nation::Karus, 1000, false),
        (Nation::Karus, 4000, true),
        (Nation::Elmorad, 1000, true),
        (Nation::Elmorad, 2000, false),
        (Nation::Elmorad, 4000, true),
        (Nation::Karus, 7000, false),
        (Nation::Elmorad, 3000, false),
        (Nation::None, 4000, false),
    ];
    for (buyer, zone, taxed) in cases {
        assert_eq!(
            taxed_zone(buyer, ZoneId(zone)),
            taxed,
            "{buyer:?} in {zone}"
        );
    }
}

/// F 19669 note 2, K411 (11): every reign starts with 2,000,000,000 gold; the tax fills it, gold sent to a player
/// empties it, and it never falls below 0.
#[test]
fn the_treasury_starts_full_and_never_goes_negative() {
    let mut kingdom = Kingdom::after_election(Nation::Elmorad);
    assert_eq!(kingdom.treasury(), Gold(2_000_000_000));
    kingdom.collect(Gold(30));
    kingdom.collect(Gold(-5));
    assert_eq!(kingdom.treasury(), Gold(2_000_000_030));
    assert_eq!(kingdom.send(Gold(0)), Err(KingdomRefusal::Amount));
    // One sending stays within SEND_GOLD_LIMIT (A9, guessed; `gold_sent_at_once_stays_within_the_send_limit`), so
    // the treasury is emptied in two sendings, and a sum above the treasury but within the limit is the treasury's
    // refusal.
    kingdom.send(Gold(1_000_000_030)).unwrap();
    assert_eq!(kingdom.treasury(), Gold(1_000_000_000));
    let above = Gold(1_000_000_001);
    assert!(above <= SEND_GOLD_LIMIT, "vacuum guard: within the limit");
    assert_eq!(kingdom.send(above), Err(KingdomRefusal::Treasury));
    assert_eq!(kingdom.treasury(), Gold(1_000_000_000), "nothing taken");
    kingdom.send(Gold(1_000_000_000)).unwrap();
    assert_eq!(kingdom.treasury(), Gold(0));
    // A new reign starts full again.
    assert_eq!(
        Kingdom::after_election(Nation::Elmorad).treasury(),
        TREASURY_AFTER_ELECTION
    );
}

/// F 18550: an event lasts at most 3 hours and is paid from the treasury; one of a kind runs at a time (guessed).
#[test]
fn an_event_lasts_at_most_three_hours_and_is_paid_from_the_treasury() {
    let mut kingdom = Kingdom::after_election(Nation::Karus);
    let hours = SignedDuration::from_hours;
    let xp = KingEventKind::Experience;
    let start = |k: &mut Kingdom, lasts, price, now| k.start_event(xp, 10, lasts, price, now);
    assert_eq!(
        start(
            &mut kingdom,
            hours(3) + SignedDuration::from_secs(1),
            Gold(1),
            at(0)
        ),
        Err(KingdomRefusal::Length)
    );
    assert_eq!(
        start(&mut kingdom, SignedDuration::ZERO, Gold(1), at(0)),
        Err(KingdomRefusal::Length)
    );
    assert_eq!(
        start(&mut kingdom, hours(1), Gold(2_000_000_001), at(0)),
        Err(KingdomRefusal::Treasury)
    );
    assert_eq!(kingdom.running(at(0)).count(), 0, "nothing started");
    let event = start(&mut kingdom, hours(3), Gold(500_000_000), at(0)).unwrap();
    assert_eq!(event.ends_at, at(3 * 3600));
    assert_eq!(kingdom.treasury(), Gold(1_500_000_000));
    assert_eq!(
        start(&mut kingdom, hours(1), Gold(1), at(60)),
        Err(KingdomRefusal::Running)
    );
    let gold = kingdom
        .start_event(KingEventKind::Gold, 5, hours(2), Gold(0), at(60))
        .unwrap();
    assert_eq!(kingdom.running(at(60)).count(), 2);
    assert!(gold.runs_at(at(60)) && !gold.runs_at(at(60 + 2 * 3600)));
    // After its end the kind may run again.
    start(&mut kingdom, hours(1), Gold(1), at(3 * 3600)).unwrap();
    let kinds: Vec<KingEventKind> = kingdom.running(at(3 * 3600)).map(|e| e.kind).collect();
    assert_eq!(kinds, [KingEventKind::Experience]);
}

/// The instances read the board: the buyer's own king's tax in its kingdom and in Hagard, none elsewhere; the highest
/// running rate of a kind for its nation only.
#[test]
fn the_board_gives_each_nation_its_own_tax_and_events() {
    use std::time::{Duration, Instant};
    let now = Instant::now();
    let board = KingdomBoard {
        lunaskar: KingdomView {
            tax: TaxRate::new(3).unwrap(),
            events: vec![
                RunningKingEvent {
                    kind: BonusKind::Experience,
                    percent: 10,
                    ends: now + Duration::from_secs(60),
                },
                RunningKingEvent {
                    kind: BonusKind::Experience,
                    percent: 30,
                    ends: now + Duration::from_secs(10),
                },
            ],
        },
        protean: KingdomView::default(),
    };
    assert_eq!(board.tax_for(Nation::Karus, ZoneId(2000)).percent(), 3);
    assert_eq!(board.tax_for(Nation::Karus, ZoneId(4000)).percent(), 3);
    assert_eq!(board.tax_for(Nation::Karus, ZoneId(7000)).percent(), 0);
    assert_eq!(board.tax_for(Nation::Elmorad, ZoneId(4000)).percent(), 0);
    assert_eq!(board.rate(Nation::Karus, BonusKind::Experience, now), 30);
    let later = now + Duration::from_secs(10);
    assert_eq!(board.rate(Nation::Karus, BonusKind::Experience, later), 10);
    assert_eq!(board.rate(Nation::Karus, BonusKind::Gold, now), 0);
    assert_eq!(board.rate(Nation::Elmorad, BonusKind::Experience, now), 0);
}

/// The five offers (guessed numbers): one per kind, keyed by the kind's code, none longer than the official 3 hours,
/// each paid from the treasury.
#[test]
fn every_kind_has_one_offer_of_at_most_three_hours() {
    let ids: Vec<i16> = KING_EVENT_OFFERS.iter().map(|o| o.kind.code()).collect();
    assert_eq!(ids, [1, 2, 3, 4, 5]);
    for offer in KING_EVENT_OFFERS {
        assert!(offer.lasts <= KING_EVENT_LONGEST && offer.cost.0 > 0);
        assert!(0 < offer.minimum && offer.minimum <= offer.maximum);
        assert_eq!(
            KingEventKind::from_code(offer.kind.code()),
            Some(offer.kind)
        );
        assert_eq!(offer_of(offer.kind.code()), Some(&offer));
    }
    assert_eq!(offer_of(6), None);
    let stored = Kingdom::stored(Nation::Karus, 9, Gold(5), Vec::new());
    assert_eq!((stored.tax().percent(), stored.treasury()), (0, Gold(5)));
}

/// A9 (RE-2.4): the window bounds the king's send-gold by the server's `send_gold_limit`; the server refuses a larger
/// sum itself, whatever the client checked. The limit is the reign's starting treasury (guessed: the guide says the
/// king spends the treasury freely), so it never binds more than the treasury does at the start of a reign.
#[test]
fn gold_sent_at_once_stays_within_the_send_limit() {
    assert_eq!(SEND_GOLD_LIMIT, TREASURY_AFTER_ELECTION);
    let mut kingdom = Kingdom::after_election(Nation::Karus);
    kingdom.collect(Gold(500));
    let over = SEND_GOLD_LIMIT.checked_add(Gold(1)).unwrap();
    assert!(over <= kingdom.treasury(), "the treasury would hold it");
    assert_eq!(kingdom.send(over), Err(KingdomRefusal::SendLimit));
    assert_eq!(
        kingdom.treasury(),
        Gold(2_000_000_500),
        "nothing taken by a refused sum"
    );
    kingdom.send(SEND_GOLD_LIMIT).unwrap();
    assert_eq!(kingdom.treasury(), Gold(500));
}
