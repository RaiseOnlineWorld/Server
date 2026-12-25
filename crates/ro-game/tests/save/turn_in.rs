//! Turn-ins across entries (Phase 5 Task 11): the instance, the writer, World and the repository together.
//! Whatever is lost between the commit, its answer, the next save and the next entry, a quest pays its gold,
//! its experience and its battle points exactly once and stays finished.

use super::quests::{Stay, at, content_of, row, stay_in};
use super::*;
use ro_content::Quest;
use ro_content::quest::{KillTarget, QuestTasks, TaskIndex};
use ro_content::test_support::kill_quest;
use ro_db::{OwedPoints, QuestRow, TxnFault};
use ro_util::{Exp, Gold, NpcId, QuestId};

const ONCE: QuestId = QuestId(11);
/// May be taken again at once.
const AGAIN: QuestId = QuestId(12);
const GOLD: i64 = 1_000;
const EXPERIENCE: i64 = 500;
const POINTS: i64 = 7;
/// (gold, experience, battle points) of one turn-in.
const PAID: (i64, i64, i64) = (GOLD, EXPERIENCE, POINTS);

/// Kill one player, away from any NPC.
fn quest(id: QuestId) -> Quest {
    let mut quest = kill_quest(id.0, &format!("Test/Quest{}", id.0), NpcId(1), 1);
    if let QuestTasks::Kill(tasks) = &mut quest.tasks {
        for task in tasks {
            task.targets = vec![KillTarget::ProteanPlayer];
        }
    }
    quest.is_auto_complete = true;
    quest.is_repeatable = id == AGAIN;
    quest.rewards.gold = Gold(GOLD);
    quest.rewards.experience = Exp(EXPERIENCE);
    quest.rewards.battle_points = POINTS;
    quest
}

async fn stay(rows: &[QuestRow]) -> Stay {
    stay_in(content_of([quest(ONCE), quest(AGAIN)]), rows).await
}

fn ready(s: &mut Stay, quest: QuestId, second: i64) {
    s.accept(quest, second);
    s.log().raise(quest, TaskIndex(0), 1, 1);
}

fn turn_in(s: &mut Stay, quest: QuestId) {
    let id = s.id();
    s.instance.turn_in_from_afar(id, quest, 0);
}

fn wealth(s: &mut Stay) -> (i64, i64, i64) {
    let player = s.player();
    assert_eq!(player.loyalty, player.loyalty_monthly);
    (player.gold.0, player.exp.0, player.loyalty)
}

/// What the database holds of the character.
async fn stored_wealth(s: &Stay) -> (i64, i64, i64) {
    let row = s.f.characters.load(s.character).await.unwrap().unwrap();
    (row.gold, row.experience, row.loyalty)
}

/// Waits until the commit's answer was settled.
async fn settled(s: &mut Stay) {
    let id = s.id();
    let is_settled = move |s: &Stay| {
        let placed = s.instance.player(id);
        placed.is_some_and(|placed| !placed.player.has_pending_txn())
    };
    s.until(is_settled).await;
}

#[tokio::test(start_paused = true)]
async fn a_relog_right_after_the_turn_in_keeps_it_finished() {
    let mut s = stay(&[]).await;
    ready(&mut s, ONCE, 1);
    turn_in(&mut s, ONCE);
    settled(&mut s).await;
    assert_eq!(wealth(&mut s), PAID);
    s.relog().await;
    assert_eq!(wealth(&mut s), PAID);
    assert_eq!(s.stored(), [(ONCE, true, 1)]);
    assert!(s.rows()[0].owed.is_empty(), "the final save cleared it");
    assert!(s.log().has_finished(&quest(ONCE)));
    turn_in(&mut s, ONCE);
    s.relog().await;
    assert_eq!(wealth(&mut s), PAID, "not a second time");
}

/// The battle points of a quest come out of the quest's row; those of a kill are a difference of the save.
/// Both meet in one save here, and each is paid once: as many in the database as in memory, in total and in
/// the month, after that save, after one more and after two entries.
#[tokio::test(start_paused = true)]
async fn quest_battle_points_are_paid_once_over_a_save_and_a_relog() {
    const KILL: i64 = 50;
    const BOTH: (i64, i64) = (KILL + POINTS, KILL + POINTS);
    async fn stored(s: &Stay) -> (i64, i64) {
        let row = s.f.characters.load(s.character).await.unwrap().unwrap();
        (row.loyalty, row.loyalty_monthly)
    }
    fn held(s: &mut Stay) -> (i64, i64) {
        let player = s.player();
        (player.loyalty, player.loyalty_monthly)
    }
    let mut s = stay(&[]).await;
    ready(&mut s, ONCE, 1);
    let id = s.id();
    let player = s.instance.player_mut(id).unwrap();
    assert!(player.change_loyalty(KILL, true));
    s.f.characters.set_open(false);
    turn_in(&mut s, ONCE);
    settled(&mut s).await;
    assert_eq!((held(&mut s), stored(&s).await), (BOTH, (0, 0)));
    assert_eq!(s.rows()[0].owed.battle_points, POINTS, "still owed");
    s.f.characters.set_open(true);
    s.until(|s| s.rows()[0].owed.is_empty()).await;
    assert_eq!(stored(&s).await, BOTH, "the save paid both once");
    assert_eq!(s.player().unsaved_points(), (0, 0));
    s.save();
    for _ in 0..2 {
        s.relog().await;
        assert_eq!((held(&mut s), stored(&s).await), (BOTH, BOTH));
    }
}

/// The accept was never saved, or was saved by a save that comes after the commit.
#[tokio::test(start_paused = true)]
async fn a_turn_in_before_the_first_save_of_the_accept_works_once() {
    let mut s = stay(&[]).await;
    ready(&mut s, ONCE, 1);
    assert_eq!(s.stored(), []);
    turn_in(&mut s, ONCE);
    settled(&mut s).await;
    assert_eq!(s.stored(), [(ONCE, true, 1)]);

    let mut s = stay(&[]).await;
    ready(&mut s, ONCE, 1);
    s.save();
    turn_in(&mut s, ONCE);
    settled(&mut s).await;
    s.relog().await;
    assert_eq!(s.stored(), [(ONCE, true, 1)]);
    assert_eq!(wealth(&mut s), PAID);
}

/// A crash between the commit and the save: the next entry finds the points owed.
#[tokio::test(start_paused = true)]
async fn a_crash_before_the_save_gives_the_experience_once() {
    let mut s = stay(&[]).await;
    ready(&mut s, ONCE, 1);
    // No save goes through any more; the commit does.
    s.f.characters.set_open(false);
    turn_in(&mut s, ONCE);
    settled(&mut s).await;
    assert_eq!(wealth(&mut s), PAID);
    assert_eq!(stored_wealth(&s).await, (GOLD, 0, 0));
    let crashed = s.rows();
    assert_eq!(
        crashed[0].owed,
        OwedPoints {
            experience: EXPERIENCE,
            battle_points: POINTS
        }
    );
    // The server starts again with what the database had.
    let mut s = stay(&crashed).await;
    assert_eq!(wealth(&mut s), (0, EXPERIENCE, POINTS));
    s.relog().await;
    s.relog().await;
    assert_eq!(wealth(&mut s), (0, EXPERIENCE, POINTS));
    assert!(s.rows()[0].owed.is_empty());
}

/// The commit went through and its answer was lost: the player leaves, the final save keeps silent, and the
/// next entry gives what is owed. When nothing was written, the quest is still open.
#[tokio::test(start_paused = true)]
async fn an_unknown_outcome_pays_exactly_once() {
    let mut s = stay(&[]).await;
    ready(&mut s, ONCE, 1);
    s.f.characters.inner.inject_txn_fault(TxnFault::LoseAnswer);
    turn_in(&mut s, ONCE);
    s.until(|s| s.instance.player_count() == 0).await;
    s.enter().await;
    assert_eq!(s.stored(), [(ONCE, true, 1)]);
    assert_eq!(wealth(&mut s), PAID);
    s.relog().await;
    assert_eq!(wealth(&mut s), PAID);
}

#[tokio::test(start_paused = true)]
async fn a_refused_turn_in_can_be_done_again() {
    let mut s = stay(&[]).await;
    ready(&mut s, ONCE, 1);
    s.f.characters.inner.inject_txn_fault(TxnFault::Refuse);
    turn_in(&mut s, ONCE);
    settled(&mut s).await;
    assert_eq!(wealth(&mut s), (0, 0, 0));
    turn_in(&mut s, ONCE);
    settled(&mut s).await;
    assert_eq!(wealth(&mut s), PAID);
}

/// Finished, taken again and given up: the first completion stays, and nothing is paid for the second.
#[tokio::test(start_paused = true)]
async fn turn_in_then_abandon_pays_once() {
    let mut s = stay(&[]).await;
    ready(&mut s, AGAIN, 1);
    turn_in(&mut s, AGAIN);
    settled(&mut s).await;
    ready(&mut s, AGAIN, 3_600);
    let id = s.id();
    s.instance.abandon_quest(id, AGAIN).unwrap();
    turn_in(&mut s, AGAIN);
    s.relog().await;
    assert_eq!(wealth(&mut s), PAID);
    assert_eq!(s.stored(), [(AGAIN, true, 1)]);
}

/// The second turn-in is asked for while no save has gone through: it waits, then both are paid, and a save
/// of the first never clears the points of the second.
#[tokio::test(start_paused = true)]
async fn a_repeated_quest_pays_each_time_once() {
    let mut s = stay(&[]).await;
    ready(&mut s, AGAIN, 1);
    s.f.characters.set_open(false);
    turn_in(&mut s, AGAIN);
    settled(&mut s).await;
    ready(&mut s, AGAIN, 3_600);
    turn_in(&mut s, AGAIN);
    for _ in 0..50 {
        s.tick();
        tokio::task::yield_now().await;
    }
    assert_eq!(s.stored(), [(AGAIN, true, 1)], "it waits for the save");
    s.f.characters.set_open(true);
    s.until(|s| s.stored() == [(AGAIN, true, 2)]).await;
    settled(&mut s).await;
    let twice = (2 * GOLD, 2 * EXPERIENCE, 2 * POINTS);
    assert_eq!(wealth(&mut s), twice);
    s.relog().await;
    assert_eq!(wealth(&mut s), twice);
    assert_eq!(stored_wealth(&s).await, twice);
}

/// Memory and database disagree about the completions: nothing is paid.
#[tokio::test(start_paused = true)]
async fn a_row_of_another_completion_refuses_the_turn_in() {
    let mut s = stay(&[]).await;
    ready(&mut s, ONCE, 1);
    let finished = QuestRow {
        accepted_at: at(1),
        completed_at: Some(at(5)),
        ..row(ONCE, true, 1)
    };
    s.f.characters
        .inner
        .set_quest(s.character, finished.clone());
    turn_in(&mut s, ONCE);
    settled(&mut s).await;
    assert_eq!(wealth(&mut s), (0, 0, 0));
    assert_eq!(s.rows(), [finished]);
}
