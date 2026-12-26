use std::num::NonZeroU32;

use super::*;
use crate::fair_draw::SEED_BYTES;

const TODAY: GameDay = GameDay(20_809);
const ARMOUR: ItemId = ItemId(205_001_001);
const PIECE_WEIGHT: u32 = 30;

fn spins(count: u16) -> NonZeroU16 {
    NonZeroU16::new(count).unwrap()
}

fn field(number: i16, item: ItemId, count: u32, weight: u32) -> SpinItem {
    SpinItem {
        number,
        item,
        count: NonZeroU32::new(count).unwrap(),
        duration: None,
        weight: NonZeroU32::new(weight).unwrap(),
    }
}

/// The official conditions: 5,000,000 gold, level 80, 50 spins a day.
fn wheel(items: Vec<SpinItem>) -> SpinGroup {
    SpinGroup {
        group_type: 2,
        name: "Second Group".to_owned(),
        currency: SpinCurrency::Gold,
        price: 5_000_000,
        required_empty_weight: 0,
        requires_premium: false,
        required_level: 80,
        daily_spin_limit: Some(50),
        is_enabled: true,
        items,
    }
}

fn armour_wheel() -> SpinGroup {
    wheel(vec![field(1, ARMOUR, 1, 1), field(2, ARMOUR, 2, 3)])
}

fn spinner() -> Spinner {
    Spinner {
        level: 80,
        has_premium: false,
        balance: 50_000_000,
        free_slots: 10,
        free_weight: 600,
        gold_room: 1_000_000_000,
        spun: DaySpins::default(),
    }
}

/// Everything but the numbers from 900,000,000 on goes into the bag.
fn weight_of(item: ItemId) -> Option<u32> {
    (item.0 < 900_000_000).then_some(PIECE_WEIGHT)
}

fn judge(group: &SpinGroup, spinner: &Spinner, count: u16) -> Result<SpinOrder, SpinRefusal> {
    check(group, spinner, spins(count), TODAY, weight_of)
}

/// The seed of the bytes 0 to 31; expected results come from the Python calculation (`fair_draw`).
fn seed() -> DrawSeed {
    let mut bytes = [0; SEED_BYTES];
    for (byte, value) in bytes.iter_mut().zip(0_u8..) {
        *byte = value;
    }
    DrawSeed::from_bytes(bytes)
}

#[test]
fn ten_spins_cost_ten_prices_and_count_ten() {
    let order = judge(&armour_wheel(), &spinner(), 10).unwrap();
    assert_eq!(order.price, 50_000_000);
    assert_eq!(order.count_before, DaySpins::default());
    assert_eq!(
        order.count_after,
        DaySpins {
            day: TODAY,
            count: 10
        }
    );
}

#[test]
fn spin_fifty_one_is_refused() {
    let at = |count| Spinner {
        spun: DaySpins { day: TODAY, count },
        ..spinner()
    };
    assert_eq!(
        judge(&armour_wheel(), &at(49), 1)
            .unwrap()
            .count_after
            .count,
        50
    );
    assert_eq!(
        judge(&armour_wheel(), &at(50), 1),
        Err(SpinRefusal::DailyLimit)
    );
    assert_eq!(
        judge(&armour_wheel(), &at(41), 10),
        Err(SpinRefusal::DailyLimit)
    );
}

#[test]
fn limit_starts_again_next_day_and_not_when_the_clock_steps_back() {
    let full = DaySpins {
        day: TODAY,
        count: 50,
    };
    assert_eq!(
        full.plus(GameDay(TODAY.0 + 1), spins(1), Some(50)),
        Some(DaySpins {
            day: GameDay(TODAY.0 + 1),
            count: 1
        })
    );
    assert_eq!(full.plus(GameDay(TODAY.0 - 1), spins(1), Some(50)), None);
    let half = DaySpins { count: 20, ..full };
    assert_eq!(
        half.plus(GameDay(TODAY.0 - 1), spins(1), Some(50)),
        Some(DaySpins {
            day: TODAY,
            count: 21
        })
    );
}

#[test]
fn a_wheel_without_a_limit_still_counts_and_never_overflows() {
    let most = DaySpins {
        day: TODAY,
        count: u16::MAX,
    };
    assert_eq!(most.plus(TODAY, spins(1), None), None);
    assert_eq!(
        DaySpins::default()
            .plus(TODAY, spins(10), None)
            .unwrap()
            .count,
        10
    );
}

#[test]
fn below_level_80_is_refused() {
    let low = Spinner {
        level: 79,
        ..spinner()
    };
    assert_eq!(judge(&armour_wheel(), &low, 1), Err(SpinRefusal::Level));
}

#[test]
fn a_wheel_that_is_off_or_asks_for_a_premium_is_refused() {
    let off = SpinGroup {
        is_enabled: false,
        ..armour_wheel()
    };
    assert_eq!(judge(&off, &spinner(), 1), Err(SpinRefusal::NotOffered));
    let premium = SpinGroup {
        requires_premium: true,
        ..armour_wheel()
    };
    assert_eq!(judge(&premium, &spinner(), 1), Err(SpinRefusal::Premium));
    let with = Spinner {
        has_premium: true,
        ..spinner()
    };
    assert!(judge(&premium, &with, 1).is_ok());
}

#[test]
fn the_whole_price_must_be_there() {
    let short = Spinner {
        balance: 49_999_999,
        ..spinner()
    };
    assert_eq!(judge(&armour_wheel(), &short, 10), Err(SpinRefusal::Price));
    assert!(judge(&armour_wheel(), &short, 9).is_ok());
    let dear = SpinGroup {
        price: i64::MAX,
        ..armour_wheel()
    };
    let rich = Spinner {
        balance: i64::MAX,
        ..spinner()
    };
    assert_eq!(judge(&dear, &rich, 2), Err(SpinRefusal::Price));
}

#[test]
fn spin_of_ten_needs_ten_slots() {
    let nine = Spinner {
        free_slots: 9,
        ..spinner()
    };
    assert_eq!(judge(&armour_wheel(), &nine, 10), Err(SpinRefusal::Room));
    assert!(judge(&armour_wheel(), &nine, 9).is_ok());
}

/// The heaviest field is two pieces of 30: ten spins may weigh 600.
#[test]
fn spin_needs_free_weight() {
    let short = Spinner {
        free_weight: 599,
        ..spinner()
    };
    assert_eq!(judge(&armour_wheel(), &short, 10), Err(SpinRefusal::Room));
    assert!(judge(&armour_wheel(), &spinner(), 10).is_ok());
    let asks_more = SpinGroup {
        required_empty_weight: 601,
        ..armour_wheel()
    };
    assert_eq!(judge(&asks_more, &spinner(), 1), Err(SpinRefusal::Room));
}

/// Without this check a player with full gold would have every gold result refused and drawn again.
#[test]
fn a_gold_result_that_could_not_be_held_refuses_before_the_draw() {
    let gold = wheel(vec![
        field(1, GOLD_ITEM, 100_000, 1),
        field(2, GOLD_ITEM, 5, 9),
    ]);
    let room = |gold_room| Spinner {
        gold_room,
        free_slots: 0,
        free_weight: 0,
        ..spinner()
    };
    assert_eq!(judge(&gold, &room(199_999), 2), Err(SpinRefusal::Room));
    assert!(judge(&gold, &room(200_000), 2).is_ok());
}

#[test]
fn more_than_ten_at_once_are_refused() {
    assert_eq!(
        judge(&armour_wheel(), &spinner(), 11),
        Err(SpinRefusal::TooManyAtOnce)
    );
}

#[test]
fn a_seed_gives_the_same_fields_again() {
    let wheel = wheel(vec![
        field(1, ARMOUR, 1, 1),
        field(2, ARMOUR, 1, 3),
        field(3, ARMOUR, 1, 6),
    ]);
    let numbers: Vec<i16> = results(&wheel, spins(10), seed())
        .iter()
        .map(|field| field.number)
        .collect();
    assert_eq!(numbers, [2, 1, 2, 1, 2, 2, 3, 2, 1, 3]);
}

/// Eleven equal fields, as on the client's three wheels: exact counts of 11,000 spins of one seed.
#[test]
fn weights_follow_the_table() {
    let wheel = wheel((1..=11).map(|n| field(n, ARMOUR, 1, 1_000)).collect());
    let mut counts = [0_u32; 11];
    for field in results(&wheel, spins(11_000), seed()) {
        counts[usize::try_from(field.number).unwrap() - 1] += 1;
    }
    assert_eq!(
        counts,
        [
            945, 1_029, 983, 1_016, 989, 1_016, 988, 986, 1_015, 988, 1_045
        ]
    );
}
