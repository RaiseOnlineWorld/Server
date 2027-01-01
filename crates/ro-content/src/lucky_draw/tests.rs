use super::*;

const KILL_COIN: ItemId = ItemId(508_210_007);
const CHEST: ItemId = ItemId(385_166_000);

/// The draw of the clan socket record of December 2026 (`docs/phase-7/re-daily.md`): 500,000 gold and 50
/// pieces a ticket, 1 to 10,000 players, 10 tickets a player, 70 prizes.
fn recorded(draw: i32, schedule_number: Option<i16>) -> LuckyDrawRow {
    LuckyDrawRow {
        draw: LuckyDrawId(draw),
        title: "Lucky Draw".to_owned(),
        schedule_number,
        ticket_cooldown_seconds: 10,
        minimum_participants: 1,
        maximum_participants: 10_000,
        maximum_tickets_per_player: 10,
        duration_minutes: 60,
        is_enabled: true,
    }
}

fn cost(draw: i32, line_number: i16, item: ItemId, item_count: i64) -> LuckyDrawCostRow {
    LuckyDrawCostRow {
        draw: LuckyDrawId(draw),
        line_number,
        item,
        item_count,
    }
}

fn reward(draw: i32, group_number: i16, line_number: i16) -> LuckyDrawRewardRow {
    LuckyDrawRewardRow {
        draw: LuckyDrawId(draw),
        group_number,
        line_number,
        item: CHEST,
        item_count: 1,
    }
}

fn load(
    draws: Vec<LuckyDrawRow>,
    costs: &[LuckyDrawCostRow],
    rewards: &[LuckyDrawRewardRow],
) -> Result<LuckyDrawTable, LuckyDrawProblem> {
    LuckyDrawTable::new(draws, costs, rewards, |_| true)
}

#[test]
fn the_recorded_draw_is_held_whole() {
    let rewards: Vec<_> = (1..=70).map(|group| reward(1, group, 1)).collect();
    let table = load(
        vec![recorded(1, Some(3))],
        &[cost(1, 1, COIN_ITEM, 500_000), cost(1, 2, KILL_COIN, 50)],
        &rewards,
    )
    .unwrap();
    let draw = table.of_schedule(3).unwrap();
    assert_eq!(draw.price.gold, 500_000);
    assert_eq!(draw.price.items, BTreeMap::from([(KILL_COIN, 50)]));
    assert_eq!(draw.prizes.len(), 70);
    assert_eq!(table.of_schedule(1), None);
}

#[test]
fn the_price_of_several_tickets_is_checked() {
    let price = TicketPrice {
        gold: 500_000,
        items: BTreeMap::from([(KILL_COIN, 50)]),
    };
    let three = price.times(NonZeroU32::new(3).unwrap()).unwrap();
    assert_eq!(three.gold, 1_500_000);
    assert_eq!(three.items, BTreeMap::from([(KILL_COIN, 150)]));
    let huge = TicketPrice {
        gold: i64::MAX,
        ..TicketPrice::default()
    };
    assert_eq!(huge.times(NonZeroU32::new(2).unwrap()), None);
}

/// K410 (5) and RE E8: a ticket is paid by exactly the entry option the join names, the gold or one listed item, with
/// the pieces of one ticket as listed; anything else is no option of the draw.
#[test]
fn the_named_entry_option_pays_the_ticket() {
    let asked = TicketPrice {
        gold: 100_000,
        items: BTreeMap::from([(CHEST, 2), (KILL_COIN, 50)]),
    };
    let choice = |item, quantity| EntryChoice { item, quantity };
    assert!(asked.lists(choice(COIN_ITEM, 100_000)));
    assert!(asked.lists(choice(KILL_COIN, 50)));
    assert!(asked.lists(choice(CHEST, 2)));
    assert!(!asked.lists(choice(COIN_ITEM, 1)), "another gold");
    assert!(!asked.lists(choice(KILL_COIN, 1)), "fewer pieces");
    assert!(!asked.lists(choice(ItemId(1), 50)), "an item not listed");
    assert_eq!(
        asked.option(COIN_ITEM),
        Some(TicketPrice {
            gold: 100_000,
            items: BTreeMap::new(),
        }),
        "the gold alone pays"
    );
    assert_eq!(
        asked.option(KILL_COIN),
        Some(TicketPrice {
            gold: 0,
            items: BTreeMap::from([(KILL_COIN, 50)]),
        }),
        "one item alone pays, no gold"
    );
    assert_eq!(asked.option(ItemId(1)), None);
    let items_only = TicketPrice {
        gold: 0,
        items: BTreeMap::from([(KILL_COIN, 50)]),
    };
    assert!(!items_only.lists(choice(COIN_ITEM, 0)), "no gold option");
    assert_eq!(items_only.option(COIN_ITEM), None);
    // A request that names no option pays only where there is one to take.
    assert_eq!(items_only.only_option(), Some(KILL_COIN));
    assert_eq!(
        asked.only_option(),
        None,
        "three options: the player chooses"
    );
    let gold_only = TicketPrice {
        gold: 10_000,
        ..TicketPrice::default()
    };
    assert_eq!(gold_only.only_option(), Some(COIN_ITEM));
}

#[test]
fn a_draw_that_is_off_is_opened_by_no_schedule() {
    let off = LuckyDrawRow {
        is_enabled: false,
        ..recorded(1, Some(3))
    };
    let table = load(vec![off], &[cost(1, 1, COIN_ITEM, 5)], &[reward(1, 1, 1)]).unwrap();
    assert_eq!(table.of_schedule(3), None);
    assert!(table.get(LuckyDrawId(1)).is_some());
}

#[test]
fn a_draw_without_a_price_or_a_prize_is_refused() {
    let draws = || vec![recorded(1, None)];
    assert_eq!(
        load(draws(), &[], &[reward(1, 1, 1)]),
        Err(LuckyDrawProblem::NoPrice(1))
    );
    assert_eq!(
        load(draws(), &[cost(1, 1, COIN_ITEM, 5)], &[]),
        Err(LuckyDrawProblem::NoPrize(1))
    );
    assert_eq!(
        load(draws(), &[cost(1, 1, COIN_ITEM, 0)], &[reward(1, 1, 1)]),
        Err(LuckyDrawProblem::OutOfRange {
            draw: 1,
            column: "item_count",
            value: 0
        })
    );
}

#[test]
fn a_gap_between_the_prizes_is_refused() {
    let gap = |groups: &[i16]| {
        let rewards: Vec<_> = groups.iter().map(|g| reward(1, *g, 1)).collect();
        load(
            vec![recorded(1, None)],
            &[cost(1, 1, COIN_ITEM, 5)],
            &rewards,
        )
        .unwrap_err()
    };
    let missing = |missing| LuckyDrawProblem::PrizeGap { draw: 1, missing };
    assert_eq!(gap(&[2, 3]), missing(1));
    assert_eq!(gap(&[1, 3]), missing(2));
    assert_eq!(gap(&[0, 1]), missing(1));
}

#[test]
fn lines_and_schedules_that_repeat_are_refused() {
    let price = [cost(1, 1, COIN_ITEM, 5)];
    let twice = [reward(1, 1, 1), reward(1, 1, 1)];
    assert_eq!(
        load(vec![recorded(1, None)], &price, &twice),
        Err(LuckyDrawProblem::Duplicate {
            draw: 1,
            column: "line_number",
            number: 1
        })
    );
    let gold_twice = [cost(1, 1, COIN_ITEM, 5), cost(1, 2, COIN_ITEM, 5)];
    assert_eq!(
        load(vec![recorded(1, None)], &gold_twice, &[reward(1, 1, 1)]),
        Err(LuckyDrawProblem::Duplicate {
            draw: 1,
            column: "item_id",
            number: 900_000_000
        })
    );
    assert_eq!(
        load(vec![recorded(1, Some(2)), recorded(2, Some(2))], &[], &[]),
        Err(LuckyDrawProblem::Duplicate {
            draw: 2,
            column: "schedule_number",
            number: 2
        })
    );
}

#[test]
fn limits_that_allow_nobody_are_refused() {
    let refused = |row: LuckyDrawRow| {
        load(vec![row], &[cost(1, 1, COIN_ITEM, 5)], &[reward(1, 1, 1)]).unwrap_err()
    };
    let out_of_range = |column, value| LuckyDrawProblem::OutOfRange {
        draw: 1,
        column,
        value,
    };
    assert_eq!(
        refused(LuckyDrawRow {
            maximum_tickets_per_player: 0,
            ..recorded(1, None)
        }),
        out_of_range("maximum_tickets_per_player", 0)
    );
    assert_eq!(
        refused(LuckyDrawRow {
            duration_minutes: 0,
            ..recorded(1, None)
        }),
        out_of_range("duration_minutes", 0)
    );
    assert_eq!(
        refused(LuckyDrawRow {
            minimum_participants: 11,
            maximum_participants: 10,
            ..recorded(1, None)
        }),
        out_of_range("maximum_participants", 10)
    );
}

#[test]
fn rows_of_an_unknown_draw_or_item_are_refused() {
    let price = [cost(1, 1, COIN_ITEM, 5)];
    assert_eq!(
        load(vec![recorded(1, None)], &price, &[reward(9, 1, 1)]),
        Err(LuckyDrawProblem::UnknownDraw {
            table: "lucky_draw_reward",
            draw: 9
        })
    );
    assert_eq!(
        LuckyDrawTable::new(
            vec![recorded(1, None)],
            &price,
            &[reward(1, 1, 1)],
            |item| item != CHEST
        ),
        Err(LuckyDrawProblem::UnknownItem {
            draw: 1,
            item: CHEST.0
        })
    );
}
