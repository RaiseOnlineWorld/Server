//! What an event pays, as pure functions over content built in memory (Phase 7 Task 7).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use std::collections::{BTreeMap, BTreeSet};

use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::event::EventRows;
use ro_content::event::definition::EventDefinitionRow;
use ro_content::event::reward::{
    CalendarRewardRow, MatchResult, PoolLine, ResultKey, RewardLine, RewardRow,
};
use ro_content::event::schedule::EventScheduleRow;
use ro_content::test_support::ContentBuilder;
use ro_content::{Content, Item, ItemBase, LevelSelection, ValueStatus, ZoneLevel};
use ro_db::{RewardContent, RewardItem, RewardLineRow};
use ro_protocol::enums::ItemFlag;
use ro_util::{CharacterId, ClientBuild, EventId, ItemId, ZoneId};

use super::choice::{Participant, PayingTable, Payments, paying_table, payments};
use super::lines::{BATTLE_POINT_ITEM, EXPERIENCE_ITEM, Promise, PromiseError, contents, numbered};
use super::pool::{draw, rounds};
use crate::awake::ACTION_POINT_ITEM;
use crate::loot::GOLD_ITEM;

/// Paid by result, with a pool of which the room draws three times.
const WAR: EventId = EventId(-6);
/// Paid by the calendar.
const GATE: EventId = EventId(-10);
/// In both tables.
const BOTH: EventId = EventId(-12);
/// Has calendar rows and is paid by neither.
const LUCKY_DRAW: EventId = EventId(-7);
const CAVE: ZoneId = ZoneId(9000);
/// Stacks.
const CHEST: ItemId = ItemId(385_054_000);
/// Does not stack; its own duration is 500.
const SWORD: ItemId = ItemId(508_150_104);
/// A pseudo item without a value here.
const SKINNING: ItemId = ItemId(900_005_000);
/// An item whose base the client does not have.
const HIDDEN: ItemId = ItemId(120_110_001);
const UNKNOWN: ItemId = ItemId(1);

const FIRST: CharacterId = CharacterId(1);
const SECOND: CharacterId = CharacterId(2);
const THIRD: CharacterId = CharacterId(3);

fn item(item_id: ItemId, countable: i32) -> Item {
    Item {
        item_id,
        extension_number: 0,
        name: String::new(),
        kind: 0,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 0,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 500,
        countable,
    }
}

fn definition(event: EventId, module: &str, configuration: &str) -> EventDefinitionRow {
    EventDefinitionRow {
        event,
        code: format!("event_{}", event.0.unsigned_abs()),
        name: "An event".to_owned(),
        module: module.to_owned(),
        room_type: Some(3),
        zone: Some(CAVE),
        run_mode: "instance".to_owned(),
        minimum_level: Some(70),
        maximum_level: Some(85),
        minimum_battle_point: None,
        duration_minutes: Some(20),
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: Some(1500),
        priority: 0,
        exclusive_group: None,
        rule_override: "{}".to_owned(),
        configuration: configuration.to_owned(),
        configuration_version: 1,
        is_enabled: true,
        row_status: ValueStatus::Guessed,
    }
}

fn schedule(event: EventId, key: &str) -> EventScheduleRow {
    EventScheduleRow {
        event,
        schedule_number: 1,
        kind: "daily".to_owned(),
        weekday_mask: None,
        start_minute_of_day: Some(1320),
        end_minute_of_day: None,
        start_at_seconds: None,
        interval_minutes: None,
        interval_maximum_minutes: None,
        random_delay_maximum_minutes: None,
        duration_minutes: None,
        valid_from_seconds: None,
        valid_until_seconds: None,
        registration_lead_minutes: None,
        announcement_minutes_before_start: None,
        zone: None,
        channel_scope: "all".to_owned(),
        channel_number: None,
        missed_start: "skip".to_owned(),
        missed_grace_minutes: None,
        is_enabled: true,
        calendar_event_key: Some(key.to_owned()),
        row_status: ValueStatus::Guessed,
    }
}

fn reward(event: EventId, reward_number: i16, result: &str, amount: i32) -> RewardRow {
    RewardRow {
        event,
        reward_number,
        result: result.to_owned(),
        gift_group: None,
        difficulty: None,
        minimum_gear_score: None,
        maximum_gear_score: None,
        minimum_rank: None,
        maximum_rank: None,
        item: CHEST,
        amount,
        duration: 1,
        remaining_rental_time: 0,
        expiration_time: 0,
        flag: 0,
        drop_rate: None,
        row_status: ValueStatus::Verified,
    }
}

fn gift(key: &str, position: i32, count: i32) -> CalendarRewardRow {
    CalendarRewardRow {
        event_key: key.to_owned(),
        reward_list: "RewardWinner.GiftInfo".to_owned(),
        position,
        item: CHEST,
        count,
        duration: 1,
        expiration_time: 0,
        flag: 0,
        minimum_rank: None,
        maximum_rank: None,
        chance_basis_points: None,
    }
}

fn content() -> Content {
    let ranked = |number, best, worst, amount| RewardRow {
        minimum_rank: Some(best),
        maximum_rank: Some(worst),
        ..reward(WAR, number, "any", amount)
    };
    let pool = |number, rate, item| RewardRow {
        drop_rate: Some(rate),
        item,
        ..reward(WAR, number, "any", 1)
    };
    let rows = EventRows {
        definitions: vec![
            definition(WAR, "team_war", r#"{"completion_reward_count": 3}"#),
            definition(GATE, "team_war", "{}"),
            definition(BOTH, "team_war", "{}"),
            definition(LUCKY_DRAW, "lucky_draw", "{}"),
        ],
        schedules: vec![
            schedule(GATE, "Gate"),
            schedule(BOTH, "Both"),
            schedule(LUCKY_DRAW, "Draw"),
        ],
        rewards: vec![
            reward(WAR, 1, "win", 2),
            RewardRow {
                item: ACTION_POINT_ITEM,
                ..reward(WAR, 2, "win", 100)
            },
            reward(WAR, 3, "lose", 1),
            ranked(4, 1, 1, 10),
            ranked(5, 2, 3, 5),
            pool(6, 1, SWORD),
            pool(7, 3, CHEST),
            reward(BOTH, 1, "win", 7),
        ],
        calendar_rewards: vec![
            gift("Gate", 0, 4),
            CalendarRewardRow {
                minimum_rank: Some(1),
                maximum_rank: Some(5),
                ..gift("Gate", 1, 9)
            },
            CalendarRewardRow {
                chance_basis_points: Some(2_500),
                ..gift("Gate", 2, 13)
            },
            gift("Both", 0, 99),
            gift("Draw", 0, 99),
        ],
        ..EventRows::default()
    };
    let mut builder =
        ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap()).zone_level(ZoneLevel {
            zone_id: CAVE,
            level_path: "/Game/Maps/KalebDungeon/L_KalebDungeon".to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Verified,
        });
    for (id, countable) in [
        (CHEST, 1),
        (SWORD, 0),
        (GOLD_ITEM, 2),
        (EXPERIENCE_ITEM, 2),
        (BATTLE_POINT_ITEM, 2),
        (ACTION_POINT_ITEM, 2),
        (SKINNING, 2),
        (HIDDEN, 0),
    ] {
        builder = builder.item(item(id, countable));
        if id != HIDDEN {
            builder = builder.item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1000 * 1000),
                extension_number: 0,
            });
        }
    }
    builder.events(rows).build().unwrap()
}

fn rng(seed: u64) -> StdRng {
    StdRng::seed_from_u64(seed)
}

fn result(result: MatchResult) -> ResultKey {
    ResultKey::Match {
        result,
        gift_group: None,
        difficulty: None,
        gear_score: 0,
    }
}

fn participant(character: CharacterId, reached: ResultKey) -> Participant {
    Participant {
        character,
        reached,
        place: None,
        team: None,
        is_inside: true,
        draws_from_pool: true,
    }
}

fn paid(event: EventId, who: &[Participant], seed: u64) -> Payments {
    let content = content();
    payments(&content.events, &content.items, event, who, &mut rng(seed))
}

/// The pieces of each chest line of the first payment.
fn chests(payments: &Payments) -> Vec<i32> {
    payments
        .now
        .first()
        .map(|payment| {
            payment
                .lines
                .iter()
                .filter_map(|line| match line.content {
                    RewardContent::Item(item) if item.item == CHEST => Some(item.count),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn promise(item: ItemId, amount: u32) -> Promise {
    Promise {
        item,
        amount,
        duration: 0,
        remaining_rental_time: 0,
        expiration_time: 0,
        flag: ItemFlag::ItemFlagNone,
    }
}

#[test]
fn one_table_pays_an_event() {
    let content = content();
    for (event, table) in [
        (WAR, PayingTable::Completion),
        (GATE, PayingTable::Calendar),
        (BOTH, PayingTable::Completion),
        (LUCKY_DRAW, PayingTable::None),
        (EventId(-99), PayingTable::None),
    ] {
        assert_eq!(paying_table(&content.events, event), table, "{event:?}");
    }
    let win = [participant(FIRST, result(MatchResult::Win))];
    assert_eq!(chests(&paid(BOTH, &win, 1)), [7], "not the calendar's 99");
    assert_eq!(paid(LUCKY_DRAW, &win, 1), Payments::default());
}

#[test]
fn placement_selects_its_range() {
    for (place, pieces) in [(1, vec![10]), (2, vec![5]), (3, vec![5]), (4, vec![])] {
        let who = [Participant {
            is_inside: false,
            ..participant(FIRST, ResultKey::Placement(place))
        }];
        // Late, so that the pool does not mix in.
        let late = paid(WAR, &who, 1).late;
        let counts: Vec<i32> = late
            .iter()
            .flat_map(|payment| &payment.lines)
            .filter_map(|line| match line.content {
                RewardContent::Item(item) => Some(item.count),
                _ => None,
            })
            .collect();
        assert_eq!(counts, pieces, "place {place}");
        for payment in &late {
            assert_eq!(payment.basis.placement, Some(i32::from(place)));
        }
    }
}

#[test]
fn a_calendar_gift_for_places_asks_for_the_place() {
    // The gift of 25 % is left out of the comparison.
    let certain = |place| {
        let who = [Participant {
            place,
            ..participant(FIRST, result(MatchResult::Win))
        }];
        let mut counts = chests(&paid(GATE, &who, 1));
        counts.retain(|count| *count != 13);
        counts
    };
    assert_eq!(certain(Some(5)), [4, 9]);
    assert_eq!(certain(Some(6)), [4]);
    assert_eq!(certain(None), [4]);
    let lose = [participant(FIRST, result(MatchResult::Lose))];
    assert_eq!(paid(GATE, &lose, 1), Payments::default());
}

#[test]
fn chance_in_basis_points_is_drawn_once_a_person() {
    let who: Vec<Participant> = (1..=4_000)
        .map(|id| participant(CharacterId(id), result(MatchResult::Win)))
        .collect();
    let paid = paid(GATE, &who, 7);
    assert_eq!(paid.now.len(), 4_000);
    let mut lucky = 0;
    for payment in &paid.now {
        let hits = payment
            .lines
            .iter()
            .filter(|line| matches!(line.content, RewardContent::Item(item) if item.count == 13))
            .count();
        assert!(hits <= 1);
        lucky += hits;
    }
    // 25 % of 4,000 is 1,000, with a standard deviation of 27.4: six of them on each side.
    assert!((836..=1_164).contains(&lucky), "{lucky}");
}

/// The result and a pool line are one payment. The room may give no pool line at all (PN 11.0.0, F 21668: 0 to 3
/// players), so the seeds show both.
#[test]
fn the_result_and_the_pool_are_one_payment() {
    let who = [participant(FIRST, result(MatchResult::Win))];
    let mut lengths = BTreeSet::new();
    for seed in 0..50 {
        let paid = paid(WAR, &who, seed);
        assert_eq!(paid.now.len(), 1);
        let numbers: Vec<i16> = paid.now[0].lines.iter().map(|line| line.number).collect();
        // Two rows of the result, and the only participant is paid the pool once however often it is hit.
        assert!(
            numbers == [1, 2] || numbers == [1, 2, 3],
            "seed {seed}: {numbers:?}"
        );
        assert_eq!(
            paid.now[0].lines[1].content,
            RewardContent::ActionPoints(100)
        );
        lengths.insert(numbers.len());
    }
    assert_eq!(
        lengths,
        BTreeSet::from([2, 3]),
        "with and without the pool line"
    );
}

/// P9-556: the winners of the pool are named with the line each one won, and only the people paid now; a late
/// participant draws nothing and is no winner.
#[test]
fn the_winners_of_the_pool_are_named_with_their_line() {
    let who = [
        participant(FIRST, result(MatchResult::Win)),
        Participant {
            is_inside: false,
            ..participant(SECOND, result(MatchResult::Lose))
        },
    ];
    let mut named = 0;
    for seed in 0..50 {
        let paid = paid(WAR, &who, seed);
        assert!(paid.drawn.len() <= 1, "{:?}", paid.drawn);
        assert!(paid.drawn.iter().all(|(character, _)| *character != SECOND));
        let Some((winner, line)) = paid.drawn.first().copied() else {
            continue;
        };
        assert_eq!(winner, FIRST);
        let numbers: Vec<i16> = paid.now[0].lines.iter().map(|l| l.number).collect();
        assert_eq!(numbers.last().copied(), Some(3), "the pool line is paid");
        assert!(line.drop_rate > 0);
        named += 1;
    }
    // Vacuum guard: the only one inside is hit in some rooms.
    assert!(named > 0);
}

#[test]
fn who_is_late_is_paid_the_result_and_no_pool() {
    let who = [
        participant(FIRST, result(MatchResult::Draw)),
        Participant {
            is_inside: false,
            team: Some(2),
            ..participant(SECOND, result(MatchResult::Lose))
        },
    ];
    let mut pool_lines = 0;
    for seed in 0..20 {
        let paid = paid(WAR, &who, seed);
        // A draw pays nothing by result here, so the first one has the pool line alone, when the room gives one.
        assert!(paid.now.len() <= 1);
        if let Some(first) = paid.now.first() {
            assert_eq!(first.character, FIRST);
            assert_eq!(first.lines.len(), 1);
            pool_lines += 1;
        }
        assert_eq!(paid.late.len(), 1);
        assert_eq!(paid.late[0].character, SECOND);
        assert_eq!(paid.late[0].lines.len(), 1);
        assert_eq!(paid.late[0].basis.team, Some(2));
    }
    assert!(
        pool_lines > 0,
        "vacuum guard: some rooms give the pool line"
    );
}

/// A player inside whom the module keeps out of the pool (a Deathmatch player below its kills, PN 12.0.0) draws
/// nothing; its result is paid all the same.
#[test]
fn who_does_not_draw_from_the_pool_gets_no_pool_line() {
    let who = [Participant {
        draws_from_pool: false,
        ..participant(FIRST, result(MatchResult::Draw))
    }];
    for seed in 0..20 {
        assert_eq!(paid(WAR, &who, seed), Payments::default(), "seed {seed}");
    }
}

fn pool_line(number: i16, drop_rate: u32) -> PoolLine {
    PoolLine {
        line: RewardLine {
            number,
            item: CHEST,
            amount: 1,
            duration: 1,
            remaining_rental_time: 0,
            expiration_time: 0,
            flag: ItemFlag::ItemFlagNone,
            row_status: ValueStatus::Verified,
        },
        drop_rate,
    }
}

#[test]
fn at_most_three_players_get_a_pool_reward_and_nobody_two() {
    let pool = [pool_line(1, 1), pool_line(2, 1)];
    let inside: Vec<CharacterId> = (1..=5).map(CharacterId).collect();
    let mut sizes = BTreeSet::new();
    for seed in 0..500 {
        let drawn = draw(&pool, &inside, 3, &mut rng(seed));
        let winners: BTreeSet<CharacterId> = drawn.iter().map(|(who, _)| *who).collect();
        assert_eq!(winners.len(), drawn.len(), "nobody twice");
        sizes.insert(drawn.len());
    }
    // Three different people, one hit twice, one hit three times.
    assert_eq!(sizes, BTreeSet::from([1, 2, 3]));
}

#[test]
fn a_player_hit_twice_is_paid_once() {
    let pool = [pool_line(1, 1)];
    let drawn = draw(&pool, &[FIRST], 3, &mut rng(1));
    assert_eq!(drawn, [(FIRST, pool[0])]);
}

#[test]
fn an_empty_room_or_pool_draws_nothing() {
    let pool = [pool_line(1, 1)];
    assert!(draw(&pool, &[], 3, &mut rng(1)).is_empty());
    assert!(draw(&[], &[FIRST], 3, &mut rng(1)).is_empty());
    assert!(draw(&pool, &[FIRST], 0, &mut rng(1)).is_empty());
}

#[test]
fn pool_draw_uses_the_injected_rng() {
    let pool = [pool_line(1, 1), pool_line(2, 3)];
    let inside = [FIRST, SECOND, THIRD];
    let one = draw(&pool, &inside, 3, &mut rng(9));
    assert_eq!(one, draw(&pool, &inside, 3, &mut rng(9)));
    let differs = (0..50).any(|seed| draw(&pool, &inside, 3, &mut rng(seed)) != one);
    assert!(differs, "another seed gives another draw");
}

#[test]
fn a_pool_line_comes_as_often_as_its_rate_says() {
    let pool = [pool_line(1, 1), pool_line(2, 3)];
    let mut rng = rng(11);
    let mut hits: BTreeMap<i16, u32> = BTreeMap::new();
    for _ in 0..4_000 {
        for (_, line) in draw(&pool, &[FIRST], 1, &mut rng) {
            *hits.entry(line.line.number).or_default() += 1;
        }
    }
    assert_eq!(hits.values().sum::<u32>(), 4_000);
    // A quarter of 4,000, six standard deviations of 27.4 on each side.
    assert!((836..=1_164).contains(&hits[&1]), "{hits:?}");
}

#[test]
fn a_pseudo_item_is_its_amount() {
    let items = content().items;
    for (item, amount, given) in [
        (GOLD_ITEM, 100_000, RewardContent::Gold(100_000)),
        (
            EXPERIENCE_ITEM,
            50_000_000,
            RewardContent::Experience(50_000_000),
        ),
        (BATTLE_POINT_ITEM, 250, RewardContent::Loyalty(250)),
        (ACTION_POINT_ITEM, 100, RewardContent::ActionPoints(100)),
    ] {
        assert_eq!(contents(&promise(item, amount), &items), Ok(vec![given]));
    }
}

#[test]
fn every_line_fits_one_slot() {
    let items = content().items;
    let counts = |item, amount| -> Vec<(i32, i32)> {
        contents(&promise(item, amount), &items)
            .unwrap()
            .iter()
            .map(|content| match content {
                RewardContent::Item(item) => (item.count, item.duration),
                other => panic!("an item: {other:?}"),
            })
            .collect()
    };
    // A stack holds 9999; without a duration of its own the reward has the item's.
    assert_eq!(counts(CHEST, 9_999), [(9_999, 500)]);
    assert_eq!(
        counts(CHEST, 20_000),
        [(9_999, 500), (9_999, 500), (2, 500)]
    );
    assert_eq!(counts(SWORD, 2), [(1, 500), (1, 500)]);
}

#[test]
fn a_promise_nobody_can_keep_leaves_the_others() {
    let items = content().items;
    for (item, amount, error) in [
        (UNKNOWN, 1, PromiseError::UnknownItem),
        (HIDDEN, 1, PromiseError::UnreachableItem),
        (SKINNING, 1, PromiseError::UnknownValue),
        (CHEST, 0, PromiseError::OutOfRange),
        (SWORD, 65, PromiseError::OutOfRange),
        (ACTION_POINT_ITEM, u32::MAX, PromiseError::OutOfRange),
    ] {
        assert_eq!(
            contents(&promise(item, amount), &items),
            Err(error),
            "{item:?}"
        );
    }
    let bound = Promise {
        duration: 30,
        expiration_time: 1_440,
        flag: ItemFlag::ItemFlagSoulbound,
        ..promise(CHEST, 2)
    };
    let rows = numbered(&[promise(UNKNOWN, 1), bound, promise(GOLD_ITEM, 5)], &items);
    assert_eq!(
        rows,
        [
            RewardLineRow {
                number: 1,
                content: RewardContent::Item(RewardItem {
                    item: CHEST,
                    count: 2,
                    duration: 30,
                    remaining_rental_time: 0,
                    expiration_time: 1_440,
                    flag: i16::from(u8::from(ItemFlag::ItemFlagSoulbound)),
                }),
            },
            RewardLineRow {
                number: 2,
                content: RewardContent::Gold(5),
            },
        ]
    );
}

/// PN 11.0.0, F 21668: a room gives the pool to 0 to 3 players, with no guarantee: every number of rounds up to the
/// count comes, and never more.
#[test]
fn a_room_draws_zero_to_its_count_of_rounds() {
    let mut seen = BTreeSet::new();
    for seed in 0..200 {
        let drawn = rounds(3, &mut rng(seed));
        assert!(drawn <= 3, "{drawn}");
        seen.insert(drawn);
    }
    assert_eq!(seen, BTreeSet::from([0, 1, 2, 3]));
    assert_eq!(rounds(0, &mut rng(1)), 0);
}
