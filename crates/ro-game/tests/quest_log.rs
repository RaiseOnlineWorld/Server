//! The quest log in memory (Phase 5 Task 8, `ro_game::quest::log`): what counts as finished, what a save
//! carries, what the writer's word takes off, and what a turn-in or a reset holds. The log against the
//! writer and the repository is in `save/quests.rs`, the rows in `ro-db`'s `quest_repo.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;
#[path = "quest_log/unlocks.rs"]
mod unlocks;

use jiff::Timestamp;
use ro_content::quest::TaskIndex;
use ro_content::test_support::bring_quest;
use ro_content::{Content, Item, ItemBase, Quest};
use ro_db::{
    OpenQuestRow, OwedCleared, OwedMark, OwedPoints, QuestCount, QuestRow, QuestSave, SaveReport,
};
use ro_game::item::TxnId;
use ro_game::quest::log::{LogRefusal, QuestLog, TurnInState};
use ro_util::{CharacterId, ItemId, QuestHash, QuestId};

const HERO: CharacterId = CharacterId(1);
const POTION: ItemId = ItemId(389_010_000);
const WOLVES: QuestId = QuestId(1);
const BEARS: QuestId = QuestId(2);
/// Another quest of the name of [`WOLVES`]: the same hash.
const WOLVES_OF_THE_OTHERS: QuestId = QuestId(3);
/// A quest that names [`WOLVES`] by its friend hash.
const FRIEND: QuestId = QuestId(4);
/// A quest this build does not have.
const REMOVED: QuestId = QuestId(99);
const TXN: TxnId = TxnId(5);

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(1_765_000_000 + second).unwrap()
}

fn potion() -> Item {
    Item {
        item_id: POTION,
        extension_number: 0,
        name: String::new(),
        kind: 97,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 1,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 1,
        countable: 1,
    }
}

fn quest(id: QuestId, hash: i32) -> Quest {
    Quest {
        hash: QuestHash(hash),
        ..bring_quest(id.0, &format!("Test/Quest{}", id.0), POTION, 1)
    }
}

fn content() -> Content {
    let friend = Quest {
        friend_hash: Some(QuestHash(10)),
        ..quest(FRIEND, 40)
    };
    common::content_builder(common::dorion())
        .item_base(ItemBase {
            item_base_id: POTION,
            extension_number: 0,
        })
        .item(potion())
        .quest(quest(WOLVES, 10))
        .quest(quest(BEARS, 20))
        .quest(quest(WOLVES_OF_THE_OTHERS, 10))
        .quest(friend)
        .build()
        .unwrap()
}

/// A stored row, accepted at second 10; a finished one was finished `count` times, the last at second 20.
fn row(quest: QuestId, hash: i32, completed: bool, count: i32) -> QuestRow {
    QuestRow {
        quest,
        hash: QuestHash(hash),
        completed,
        tasks: [0; 5],
        accepted_at: at(10),
        completed_at: (count > 0).then(|| at(20)),
        count,
        repeatable_at: None,
        expires_at: None,
        owed: OwedPoints::default(),
    }
}

fn log(content: &Content, rows: &[QuestRow]) -> QuestLog {
    QuestLog::from_stored(HERO, rows, &content.quests)
}

fn known(quest: QuestId, count: i32) -> QuestCount {
    QuestCount { quest, count }
}

/// The word of a save that wrote everything it carried.
fn wrote(save: &QuestSave) -> SaveReport {
    let cleared = |mark: &OwedMark| OwedCleared {
        mark: *mark,
        experience: true,
        battle_points: true,
    };
    SaveReport {
        quests: save.rows.iter().map(|r| r.quest).collect(),
        owed: save.owed.iter().map(cleared).collect(),
    }
}

/// Saves the log and confirms the save.
fn save(log: &mut QuestLog) -> QuestSave {
    let (saved, carry) = (log.save(), log.carry());
    log.confirm(HERO, &carry, &wrote(&saved));
    saved
}

#[test]
fn a_finished_quest_counts_by_number_by_hash_and_by_friend_hash() {
    let content = content();
    let of = |id| content.quests.quest(id).unwrap();
    let log = log(&content, &[row(WOLVES, 10, true, 1)]);
    for (id, finished) in [
        (WOLVES, true),
        (WOLVES_OF_THE_OTHERS, true),
        (FRIEND, true),
        (BEARS, false),
    ] {
        assert_eq!(log.has_finished(of(id)), finished, "{id:?}");
    }
    assert!(log.has_finished_hash(QuestHash(10)));
    assert!(!log.has_finished_hash(QuestHash(20)));
}

#[test]
fn a_changed_hash_keeps_the_quest_finished() {
    let content = content();
    let of = |id| content.quests.quest(id).unwrap();
    // The row was written when the quest had the hash 77; today it is 10.
    let log = log(&content, &[row(WOLVES, 77, true, 1)]);
    assert!(log.has_finished(of(WOLVES)), "by its number");
    assert!(
        log.has_finished(of(WOLVES_OF_THE_OTHERS)),
        "by today's hash"
    );
    let old_name = Quest {
        hash: QuestHash(77),
        ..of(BEARS).clone()
    };
    assert!(log.has_finished(&old_name), "by the stored hash");
    assert!(!log.has_finished(of(BEARS)));
}

#[test]
fn a_removed_finished_quest_still_counts_by_hash() {
    let content = content();
    let mut log = log(&content, &[row(REMOVED, 20, true, 1)]);
    assert!(log.has_finished(content.quests.quest(BEARS).unwrap()));
    assert!(!log.has_finished(content.quests.quest(WOLVES).unwrap()));
    assert_eq!(log.take_ended(), [], "a finished quest needs no job");
}

#[test]
fn a_removed_quest_loads_as_cancelled() {
    let content = content();
    let rows = [
        row(REMOVED, 98, false, 0),
        row(QuestId(100), 99, false, 2),
        row(BEARS, 20, false, 0),
    ];
    let mut log = log(&content, &rows);
    let accepted: Vec<_> = log.accepted().iter().map(|q| q.quest).collect();
    assert_eq!(accepted, [BEARS]);
    let finished: Vec<_> = log.completed().map(|q| (q.quest, q.count)).collect();
    assert_eq!(finished, [(QuestId(100), 2)], "finished before, so again");
    assert_eq!(
        log.take_ended(),
        [known(REMOVED, 0), known(QuestId(100), 2)]
    );
    assert_eq!(log.take_ended(), [], "once");
}

#[test]
fn the_list_keeps_its_order_across_an_entry() {
    let content = content();
    let first = QuestRow {
        accepted_at: at(5),
        ..row(BEARS, 20, false, 0)
    };
    let log = log(&content, &[row(WOLVES, 10, false, 0), first]);
    let accepted: Vec<_> = log.accepted().iter().map(|q| q.quest).collect();
    assert_eq!(accepted, [BEARS, WOLVES]);
    assert_eq!(log.index_of(WOLVES), Some(1));
}

#[test]
fn an_accepted_quest_blocks_every_quest_that_counts_as_it() {
    let content = content();
    let of = |id| content.quests.quest(id).unwrap();
    let mut log = QuestLog::default();
    assert_eq!(log.accept(of(WOLVES), at(30), None), Ok(0));
    for id in [WOLVES, WOLVES_OF_THE_OTHERS, FRIEND] {
        let again = log.accept(of(id), at(31), None);
        assert_eq!(again, Err(LogRefusal::Accepted), "{id:?}");
    }
    assert_eq!(log.accept(of(BEARS), at(31), None), Ok(1));

    // An accept that waits for its transaction blocks as well, and is neither listed nor saved.
    let mut log = QuestLog::default();
    log.hold_accept(of(WOLVES), TXN).unwrap();
    assert!(log.has_accepted(of(WOLVES_OF_THE_OTHERS)));
    assert_eq!(log.accepted(), []);
    assert!(log.save().is_empty());
    assert_eq!(log.release_accept(TXN), Some(WOLVES));
    assert!(!log.has_accepted(of(WOLVES)));
}

#[test]
fn an_accept_its_transaction_wrote_is_not_saved_again() {
    let content = content();
    let wolves = content.quests.quest(WOLVES).unwrap();
    let mut log = QuestLog::default();
    log.hold_accept(wolves, TXN).unwrap();
    assert_eq!(log.accept_committed(TXN, wolves, at(30), None), Ok(0));
    assert!(log.save().is_empty());
    assert_eq!(log.raise(WOLVES, TaskIndex(0), 1, 5), Some(1));
    assert_eq!(log.save().rows.len(), 1, "a change after it is");
    assert_eq!(
        log.accept_committed(TXN, wolves, at(31), None),
        Err(LogRefusal::NotAccepted),
        "a transaction accepts once"
    );
}

#[test]
fn an_unchanged_quest_is_not_written() {
    let content = content();
    let wolves = content.quests.quest(WOLVES).unwrap();
    let mut log = log(&content, &[row(BEARS, 20, false, 0)]);
    assert!(log.save().is_empty(), "as loaded");
    log.accept(wolves, at(30), Some(at(90))).unwrap();
    assert_eq!(log.raise(WOLVES, TaskIndex(1), 2, 5), Some(2));
    assert_eq!(
        save(&mut log).rows,
        [OpenQuestRow {
            quest: WOLVES,
            hash: QuestHash(10),
            tasks: [0, 2, 0, 0, 0],
            accepted_at: at(30),
            expires_at: Some(at(90)),
            count: 0,
        }]
    );
    assert!(log.save().is_empty(), "confirmed");
}

#[test]
fn a_change_after_the_save_was_built_is_saved_next() {
    let content = content();
    let mut log = log(&content, &[row(WOLVES, 10, false, 0)]);
    log.raise(WOLVES, TaskIndex(0), 1, 9);
    let (first, carry) = (log.save(), log.carry());
    log.raise(WOLVES, TaskIndex(0), 1, 9);
    log.confirm(HERO, &carry, &wrote(&first));
    let next = log.save();
    assert_eq!(next.rows.len(), 1);
    assert_eq!(next.rows[0].tasks[0], 2);
}

#[test]
fn a_row_the_database_did_not_take_is_carried_again() {
    let content = content();
    let mut log = log(&content, &[row(WOLVES, 10, false, 0)]);
    log.raise(WOLVES, TaskIndex(0), 1, 9);
    let carry = log.carry();
    log.confirm(HERO, &carry, &SaveReport::default());
    assert_eq!(log.save().rows.len(), 1);
}

#[test]
fn counters_stop_at_the_task_and_never_fall() {
    let content = content();
    let mut log = log(&content, &[row(WOLVES, 10, false, 0)]);
    assert_eq!(log.raise(WOLVES, TaskIndex(0), 3, 5), Some(3));
    assert_eq!(log.raise(WOLVES, TaskIndex(0), 3, 5), Some(5));
    assert_eq!(log.raise(WOLVES, TaskIndex(0), 1, 5), None, "full");
    assert_eq!(log.raise(WOLVES, TaskIndex(0), -2, 5), None);
    assert_eq!(log.raise(WOLVES, TaskIndex(5), 1, 5), None, "no such task");
    assert_eq!(log.raise(BEARS, TaskIndex(0), 1, 5), None, "not accepted");
    assert_eq!(log.get(WOLVES).unwrap().tasks, [5, 0, 0, 0, 0]);
}

#[test]
fn an_abandoned_repeat_is_finished_again_as_before() {
    let content = content();
    let wolves = content.quests.quest(WOLVES).unwrap();
    let mut log = log(&content, &[row(WOLVES, 77, true, 2)]);
    let before = *log.completed().next().unwrap();
    log.accept(wolves, at(30), None).unwrap();
    assert_eq!(log.completed().count(), 0);
    assert!(log.has_finished(wolves), "its completions still count");
    assert_eq!(log.save().rows[0].hash, QuestHash(77), "the row's hash");
    assert_eq!(log.may_abandon(WOLVES), Ok(known(WOLVES, 2)));
    assert_eq!(log.abandon(WOLVES), Ok(0));
    assert_eq!(log.completed().copied().collect::<Vec<_>>(), [before]);
    assert!(log.save().is_empty(), "the job writes it, not a save");
    assert_eq!(log.abandon(WOLVES), Err(LogRefusal::NotAccepted));
}

#[test]
fn a_repeat_is_accepted_after_its_completion_whatever_the_clock_says() {
    let content = content();
    let wolves = content.quests.quest(WOLVES).unwrap();
    let mut log = log(&content, &[row(WOLVES, 10, true, 1)]);
    log.accept(wolves, at(15), None).unwrap();
    let accepted_at = log.get(WOLVES).unwrap().accepted_at;
    assert_eq!(accepted_at.as_microsecond(), at(20).as_microsecond() + 1);
}

/// Review focus 1: the final save after a turn-in whose answer was lost.
#[test]
fn a_quest_that_is_being_turned_in_is_in_no_save() {
    let content = content();
    let mut log = log(&content, &[row(WOLVES, 10, false, 0)]);
    log.raise(WOLVES, TaskIndex(0), 1, 9);
    log.begin_turn_in(WOLVES, TXN).unwrap();
    assert!(log.save().is_empty(), "pending");
    assert_eq!(log.begin_turn_in(WOLVES, TxnId(6)), Err(LogRefusal::Held));
    assert_eq!(log.may_abandon(WOLVES), Err(LogRefusal::Held));
    assert_eq!(log.raise(WOLVES, TaskIndex(0), 1, 9), None);

    let mut refused = log.clone();
    assert_eq!(refused.turn_in_refused(TXN), Some(WOLVES));
    assert_eq!(refused.save().rows.len(), 1, "open, its change unsaved");

    assert_eq!(log.turn_in_unknown(TXN), Some(WOLVES));
    assert_eq!(log.get(WOLVES).unwrap().turn_in, TurnInState::Unknown);
    assert!(log.save().is_empty(), "unknown");
}

#[test]
fn a_turn_in_finishes_the_quest_and_owes_its_points_until_a_save_has_them() {
    let content = content();
    let wolves = content.quests.quest(WOLVES).unwrap();
    let points = OwedPoints {
        experience: 500,
        battle_points: 7,
    };
    let mut log = log(&content, &[row(WOLVES, 10, false, 1)]);
    log.begin_turn_in(WOLVES, TXN).unwrap();
    assert_eq!(log.turned_in(TXN, at(40), None, points), Some(0));
    assert_eq!(log.turned_in(TXN, at(41), None, points), None, "once");
    let finished: Vec<_> = log.completed().map(|q| (q.count, q.completed_at)).collect();
    assert_eq!(finished, [(2, at(40))]);
    let mark = |count| OwedMark {
        quest: WOLVES,
        count,
    };
    assert_eq!(log.save().owed, [mark(2)]);
    assert!(log.owes_experience());

    // Taken again at once: its second turn-in waits for the save that clears the first.
    log.accept(wolves, at(50), None).unwrap();
    assert_eq!(log.begin_turn_in(WOLVES, TxnId(6)), Err(LogRefusal::Owed));
    log.abandon(WOLVES).unwrap();
    assert_eq!(log.save().owed, [mark(2)], "an abandon forgets nothing");

    // A save that did not write the experience clears the rest only.
    let report = |experience, battle_points, count| SaveReport {
        quests: Vec::new(),
        owed: vec![OwedCleared {
            mark: mark(count),
            experience,
            battle_points,
        }],
    };
    let carry = log.carry();
    log.confirm(HERO, &carry, &report(true, true, 1));
    assert_eq!(log.owed_points(), points, "the word of an older completion");
    log.confirm(HERO, &carry, &report(false, true, 2));
    let left = OwedPoints {
        battle_points: 0,
        ..points
    };
    assert_eq!(log.owed_points(), left);
    log.confirm(HERO, &carry, &report(true, true, 2));
    assert!(log.save().is_empty());
    assert!(!log.is_owed(WOLVES) && !log.owes_experience());
}

#[test]
fn a_reset_leaves_out_what_is_not_settled_and_holds_the_rest() {
    let content = content();
    let wolves = content.quests.quest(WOLVES).unwrap();
    let owed = QuestRow {
        owed: OwedPoints {
            experience: 1,
            battle_points: 0,
        },
        ..row(FRIEND, 40, true, 1)
    };
    let rows = [
        row(WOLVES, 10, true, 1),
        row(BEARS, 20, false, 0),
        row(REMOVED, 98, true, 3),
        owed,
    ];
    let mut log = log(&content, &rows);
    log.raise(BEARS, TaskIndex(0), 1, 9);
    let plan = log.begin_reset(|_, _| true);
    assert_eq!(
        plan.quests,
        [known(BEARS, 0), known(WOLVES, 1), known(REMOVED, 3)]
    );
    assert_eq!(plan.waiting, 1, "the owed one");
    assert!(log.save().rows.is_empty(), "no save brings them back");
    assert_eq!(log.may_abandon(BEARS), Err(LogRefusal::Held));
    assert_eq!(log.accept(wolves, at(60), None), Err(LogRefusal::Held));
    assert_eq!(log.begin_reset(|_, _| true).quests, [], "one at a time");

    let mut released = log.clone();
    released.reset_released(&plan.quests);
    assert_eq!(released.save().rows.len(), 1);
    assert_eq!(released.completed().count(), 3);

    log.reset_done(&plan.quests);
    assert_eq!(log.accepted(), []);
    let left: Vec<_> = log.completed().map(|q| q.quest).collect();
    assert_eq!(left, [FRIEND]);
}

#[test]
fn only_a_reset_forgets_a_finished_quest() {
    let content = content();
    let wolves = content.quests.quest(WOLVES).unwrap();
    let mut log = log(&content, &[row(WOLVES, 10, true, 1)]);
    // Everything else a log can be asked to do.
    log.accept(wolves, at(30), None).unwrap();
    save(&mut log);
    assert!(log.has_finished(wolves));
    log.begin_turn_in(WOLVES, TXN).unwrap();
    log.turn_in_refused(TXN);
    log.abandon(WOLVES).unwrap();
    save(&mut log);
    assert!(log.has_finished(wolves));
    let missed = log.begin_reset(|_, hash| hash.is(QuestHash(20)));
    assert_eq!(missed.quests, [], "the reset of another hash");
    assert!(log.has_finished(wolves));

    let plan = log.begin_reset(|_, hash| hash.is(QuestHash(10)));
    log.reset_done(&plan.quests);
    assert!(!log.has_finished(wolves));
}
