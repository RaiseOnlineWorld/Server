//! The bingo of the New Year (Phase 7 Task 29, K309 (1)): which rows stop the boot, which bingo does not run, and
//! which one runs when.

use ro_content::bingo::{BingoEventRow, BingoProblem, BingoRewardRow, BingoRows};
use ro_content::{Content, ContentError, ItemBase};
use ro_util::{EventId, ItemId};

use crate::{TOKEN, builder, item};

const SCROLL: ItemId = ItemId(800_021_000);
const UNREACHABLE: ItemId = ItemId(800_022_000);
const CHIP: ItemId = ItemId(800_655_000);
const NEW_YEAR: EventId = EventId(-24);

fn event(id: i32) -> BingoEventRow {
    BingoEventRow {
        id,
        event: Some(NEW_YEAR),
        starts_at_s: None,
        ends_at_s: None,
        number_max: 90,
        draw_ticket_price: 1_000_000,
        chip: CHIP,
        background: [1.0, 1.0, 1.0],
        is_enabled: true,
    }
}

fn reward(event: i32, row: i16, item: ItemId) -> BingoRewardRow {
    BingoRewardRow {
        event,
        row,
        line: 1,
        item,
        count: 1,
        duration: 10,
        flag: 10,
        drop_rate: 10_000,
    }
}

fn load(events: Vec<BingoEventRow>, rewards: Vec<BingoRewardRow>) -> Result<Content, ContentError> {
    let mut builder = builder();
    for id in [SCROLL, UNREACHABLE, CHIP] {
        builder = builder.item(item(id));
    }
    for id in [TOKEN, SCROLL, CHIP] {
        builder = builder.item_base(ItemBase {
            item_base_id: id,
            extension_number: 0,
        });
    }
    builder.bingo(BingoRows { events, rewards }).build()
}

#[test]
fn a_bingo_runs_while_its_event_runs_and_gives_each_row_its_reward() {
    let rewards = (1..=3).map(|row| reward(1, row, SCROLL)).collect();
    let content = load(vec![event(1)], rewards).unwrap();
    assert!(content.bingo.running(0, |_| false).is_none());
    let running = content.bingo.running(0, |event| event == NEW_YEAR).unwrap();
    assert_eq!((running.id, running.chip), (1, CHIP));
    for row in 1..=3 {
        assert_eq!(running.rewards_of(row).len(), 1, "row {row}");
    }
    assert!(running.rewards_of(4).is_empty());
}

/// A chip the client cannot reach keeps the bingo closed too.
#[test]
fn a_chip_that_cannot_be_held_keeps_the_bingo_closed() {
    let mut no_chip = event(1);
    no_chip.chip = UNREACHABLE;
    let content = load(vec![no_chip], vec![reward(1, 1, SCROLL)]).unwrap();
    assert!(content.bingo.running(0, |_| true).is_none());
    assert_eq!(content.bingo.events()[0].unusable_items(), [UNREACHABLE]);
}

#[test]
fn a_reward_that_cannot_be_given_keeps_the_bingo_closed() {
    let content = load(vec![event(1)], vec![reward(1, 1, UNREACHABLE)]).unwrap();
    assert!(content.bingo.running(0, |_| true).is_none());
    assert_eq!(content.bingo.events()[0].unusable_items(), [UNREACHABLE]);
}

#[test]
fn wrong_rows_stop_the_boot() {
    let refused = |events, rewards| match load(events, rewards) {
        Err(ContentError::Bingo { event, problem }) => (event, problem),
        other => panic!("expected a refused bingo, got {:?}", other.map(|_| ())),
    };
    assert_eq!(
        refused(vec![event(1)], vec![reward(2, 1, SCROLL)]),
        (2, BingoProblem::UnknownEvent)
    );
    assert_eq!(
        refused(vec![event(1)], vec![reward(1, 4, SCROLL)]),
        (
            1,
            BingoProblem::OutOfRange {
                column: "row_number",
                value: 4
            }
        )
    );
    let mut ends_early = event(1);
    (ends_early.starts_at_s, ends_early.ends_at_s) = (Some(10), Some(5));
    assert_eq!(
        refused(vec![ends_early], Vec::new()),
        (1, BingoProblem::EndsBeforeStart)
    );
}
