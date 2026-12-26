//! The daily sign-in lists (Phase 7 Task 27): which rows stop the boot, which list does not run, and
//! which one runs when.

use ro_content::sign_in::{SignInEventRow, SignInRewardRow, SignInRows};
use ro_content::{Content, ContentError, ItemBase, SignInProblem};
use ro_util::ItemId;

use crate::{TOKEN, builder, item};

/// A single item, one the client cannot reach, and a currency.
const PUPPET: ItemId = ItemId(810_413_000);
const UNREACHABLE: ItemId = ItemId(810_414_000);
const GOLD: ItemId = ItemId(900_000_000);

fn event(event: i32, starts_at_s: Option<i64>, completes_at_s: Option<i64>) -> SignInEventRow {
    SignInEventRow {
        event,
        name: "A list".to_owned(),
        event_hash: event,
        starts_at_s,
        completes_at_s,
        is_enabled: true,
    }
}

fn gift(event: i32, index: i16, item: ItemId) -> SignInRewardRow {
    SignInRewardRow {
        event,
        index,
        item,
        count: 1,
        duration: 1,
        unused_expiry_minutes: Some(43_200),
    }
}

fn load(
    events: Vec<SignInEventRow>,
    rewards: Vec<SignInRewardRow>,
) -> Result<Content, ContentError> {
    let mut builder = builder();
    for (id, countable) in [(PUPPET, 0), (UNREACHABLE, 0), (GOLD, 2)] {
        let mut row = item(id);
        row.countable = countable;
        builder = builder.item(row);
    }
    for id in [TOKEN, PUPPET, GOLD] {
        builder = builder.item_base(ItemBase {
            item_base_id: id,
            extension_number: 0,
        });
    }
    builder.sign_ins(SignInRows { events, rewards }).build()
}

fn refused(events: Vec<SignInEventRow>, rewards: Vec<SignInRewardRow>) -> (i32, SignInProblem) {
    match load(events, rewards) {
        Err(ContentError::SignIn { event, problem }) => (event, problem),
        other => panic!(
            "expected a refused sign-in event, got {:?}",
            other.map(|_| ())
        ),
    }
}

#[test]
fn a_list_must_count_from_zero_without_a_gap() {
    let one = || vec![event(1, None, None)];
    assert_eq!(refused(one(), vec![]), (1, SignInProblem::NoReward));
    assert_eq!(
        refused(one(), vec![gift(1, 1, PUPPET)]),
        (1, SignInProblem::MissingReward(0))
    );
    assert_eq!(
        refused(one(), vec![gift(1, 2, PUPPET), gift(1, 0, PUPPET)]),
        (1, SignInProblem::MissingReward(1))
    );
    assert_eq!(
        refused(one(), vec![gift(1, 0, PUPPET), gift(2, 0, PUPPET)]),
        (2, SignInProblem::UnknownEvent)
    );
}

#[test]
fn numbers_outside_their_range_stop_the_boot() {
    let base = gift(1, 0, PUPPET);
    for (row, column, value) in [
        (SignInRewardRow { count: 0, ..base }, "item_count", 0),
        (
            SignInRewardRow {
                duration: -1,
                ..base
            },
            "duration",
            -1,
        ),
        (
            SignInRewardRow {
                unused_expiry_minutes: Some(0),
                ..base
            },
            "unused_expiry_minutes",
            0,
        ),
        (
            SignInRewardRow {
                unused_expiry_minutes: Some(10_000_000),
                ..base
            },
            "unused_expiry_minutes",
            10_000_000,
        ),
    ] {
        let problem = SignInProblem::OutOfRange {
            index: 0,
            column,
            value,
        };
        assert_eq!(refused(vec![event(1, None, None)], vec![row]), (1, problem));
    }
}

#[test]
fn a_list_with_an_item_that_cannot_be_given_does_not_run_and_is_reported() {
    let several = SignInRewardRow {
        count: 2,
        ..gift(1, 1, PUPPET)
    };
    for wrong in [
        gift(1, 1, ItemId(5)),
        gift(1, 1, UNREACHABLE),
        gift(1, 1, GOLD),
        several,
    ] {
        let content = load(vec![event(1, None, None)], vec![gift(1, 0, PUPPET), wrong]).unwrap();
        assert_eq!(content.sign_ins.running(0), None, "{wrong:?}");
        let gaps = content.gaps();
        let gap = gaps
            .iter()
            .find(|gap| gap.table == "sign_in_event")
            .unwrap();
        assert_eq!(gap.rows, ["1"]);
    }
    // Several pieces of an item that stacks are one gift.
    let stack = SignInRewardRow {
        count: 9_999,
        ..gift(1, 0, TOKEN)
    };
    let content = load(vec![event(1, None, None)], vec![stack]).unwrap();
    assert_eq!(
        content.sign_ins.running(0).unwrap().rewards()[0].count,
        9_999
    );
    assert!(
        content
            .gaps()
            .iter()
            .all(|gap| gap.table != "sign_in_event")
    );
}

#[test]
fn an_event_runs_from_its_start_until_its_end() {
    let events = vec![
        event(1, None, Some(100)),
        event(2, Some(100), Some(200)),
        SignInEventRow {
            is_enabled: false,
            ..event(3, None, None)
        },
    ];
    let rewards = (1..=3).map(|id| gift(id, 0, PUPPET)).collect();
    let content = load(events, rewards).unwrap();
    let running = |now| content.sign_ins.running(now).map(|event| event.id);
    assert_eq!(
        [0, 99, 100, 199, 200].map(running),
        [Some(1), Some(1), Some(2), Some(2), None]
    );
    assert_eq!(content.sign_ins.events().len(), 2, "one is switched off");
}

#[test]
fn two_events_at_one_time_and_an_end_before_the_start_stop_the_boot() {
    let rewards = || vec![gift(1, 0, PUPPET), gift(2, 0, PUPPET)];
    for (first, second) in [
        ((None, None), (None, None)),
        ((None, Some(101)), (Some(100), None)),
        ((Some(100), None), (None, Some(101))),
        ((Some(0), Some(300)), (Some(100), Some(200))),
    ] {
        let events = vec![event(1, first.0, first.1), event(2, second.0, second.1)];
        assert_eq!(refused(events, rewards()), (2, SignInProblem::Overlap(1)));
    }
    let events = vec![event(1, Some(100), Some(100))];
    assert_eq!(
        refused(events, vec![gift(1, 0, PUPPET)]),
        (1, SignInProblem::EndsBeforeStart)
    );
}
