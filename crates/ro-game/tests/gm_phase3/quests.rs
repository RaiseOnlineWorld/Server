//! `Server_GmQuestOperation` (Phase 5 Task 17): from the GM's panel through World to the instance of the named
//! player. That a reset lasts over a relog and waits for a turn-in is in `save/quest_days.rs`.

use ro_content::quest::{KillTarget, KillTask, QuestTasks};
use ro_content::test_support::kill_quest;
use ro_content::{Quest, TaskIndex};
use ro_db::{OwedPoints, QuestChange, QuestCount};
use ro_game::gm::QuestOrder;
use ro_game::item::TxnId;
use ro_protocol::enums::EQuestOperationType;
use ro_util::QuestId;

use super::*;

pub(super) const WOLVES: QuestId = QuestId(1);
pub(super) const BEARS: QuestId = QuestId(2);

/// Two kill tasks: three and five.
pub(super) fn hunt(id: QuestId) -> Quest {
    let mut quest = kill_quest(id.0, &format!("Test/Quest{}", id.0), world::MONSTER, 3);
    if let QuestTasks::Kill(tasks) = &mut quest.tasks {
        tasks.push(KillTask {
            targets: vec![KillTarget::Monster(world::MONSTER)],
            kills: 5,
            hours: None,
            slot_names: Vec::new(),
        });
    }
    quest
}

fn operation(player: &str, op_type: Option<EQuestOperationType>) -> BitWriter {
    call(
        &social::ServerGmQuestOperationParams {
            str_player_name: name(player),
            op_type,
        },
        component(),
    )
}

/// The GM's own character has [`WOLVES`] accepted, with one kill, and [`BEARS`] finished.
async fn with_quests(authority: Authority) -> Gm {
    let mut g = gm(authority).await;
    let now = jiff::Timestamp::UNIX_EPOCH;
    let log = &mut g.h.instance.player_mut(g.h.viewer).unwrap().quests;
    log.accept(&hunt(BEARS), now, None).unwrap();
    log.begin_turn_in(BEARS, TxnId(8_000)).unwrap();
    log.turned_in(TxnId(8_000), now, None, OwedPoints::default())
        .unwrap();
    log.accept(&hunt(WOLVES), now, None).unwrap();
    log.raise(WOLVES, TaskIndex(0), 1, 3).unwrap();
    g
}

fn counters(g: &Gm) -> [i32; 5] {
    g.player().quests.get(WOLVES).unwrap().tasks
}

/// The quest jobs queued so far.
fn quest_jobs(g: &mut Gm) -> Vec<ro_game::persist::QuestJob> {
    std::iter::from_fn(|| g.jobs.try_recv().ok())
        .filter_map(|job| match job {
            PersistJob::Quest(job) => Some(job),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_player_is_refused() {
    let limited = Authority::AuthorityLimitedGameMaster;
    for authority in [Authority::AuthorityPlayer, limited] {
        let mut g = with_quests(authority).await;
        let me = g.name();
        let both = [
            EQuestOperationType::UpdateKillCounters,
            EQuestOperationType::ResetQuests,
        ]
        .map(|op| operation(&me, Some(op)));
        g.panel(&both);
        assert_eq!(g.violations("unauthorized_gm"), 2.0);
        assert!(g.forwards.try_recv().is_err());
        assert_eq!(counters(&g), [1, 0, 0, 0, 0]);
        assert!(quest_jobs(&mut g).is_empty());
    }
}

// covers: rpc:SocialSystemComponent_C.Server_GmQuestOperation
#[tokio::test]
async fn counters_are_filled_not_exceeded() {
    let mut g = with_quests(Authority::AuthorityGameMaster).await;
    let me = g.name();
    let mark = g.mark();
    for _ in 0..2 {
        let fill = operation(&me, Some(EQuestOperationType::UpdateKillCounters));
        g.panel(&[fill]);
        assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
        assert_eq!(counters(&g), [3, 5, 0, 0, 0]);
    }
    // The second time nothing changed, so nothing is told.
    let told = g.pawn_rpcs::<pawn::ClinetUpdateAcceptedQuestParams>(mark);
    assert_eq!(told.len(), 1);
    let state = told[0].new_quest_durum.clone().unwrap().task_progress;
    assert_eq!((state.task1, state.task2, state.completed), (3, 5, 0));
    assert!(quest_jobs(&mut g).is_empty(), "the next save carries it");
}

/// One job with every quest; the client gets empty lists once it is committed.
#[tokio::test]
async fn a_reset_is_one_write_and_then_empty_lists() {
    let mut g = with_quests(Authority::AuthorityGameMaster).await;
    let me = g.name();
    let reset = operation(&me, Some(EQuestOperationType::ResetQuests));
    g.panel(&[reset]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    let mut jobs = quest_jobs(&mut g);
    assert_eq!(jobs.len(), 1);
    let job = jobs.remove(0);
    let known = |quest, count| QuestCount { quest, count };
    let all = vec![known(WOLVES, 0), known(BEARS, 1)];
    assert_eq!(job.record.change, QuestChange::Reset(all));
    assert_eq!(
        g.player().quests.accepted().len(),
        1,
        "not before the commit"
    );
    let mark = g.mark();
    job.done.send(Ok(())).unwrap();
    g.h.ack();
    let log = &g.player().quests;
    assert_eq!((log.accepted().len(), log.completed().count()), (0, 0));
    let lists = g.pawn_rpcs::<pawn::UpdateAcceptedCompletedQuestsParams>(mark);
    assert_eq!(lists.len(), 1);
    let accepted = lists[0].accepted_quests.clone().unwrap_or_default();
    let completed = lists[0].completed_quests.clone().unwrap_or_default();
    assert_eq!((accepted.len(), completed.len()), (0, 0));
}

/// `None` and an absent operation are refused before World hears of them; a name nobody has, by World.
#[tokio::test]
async fn an_unknown_operation_is_refused() {
    let mut g = with_quests(Authority::AuthorityGameMaster).await;
    let me = g.name();
    g.panel(&[
        operation(&me, Some(EQuestOperationType::None)),
        operation(&me, None),
    ]);
    assert!(g.forwards.try_recv().is_err());
    let nobody = operation("Nobody", Some(EQuestOperationType::ResetQuests));
    g.panel(&[nobody]);
    let refused = g.forwarded().await;
    assert_eq!(refused, Err(GmError::UnknownName("Nobody".to_owned())));
    assert_eq!(counters(&g), [1, 0, 0, 0, 0]);
    assert!(quest_jobs(&mut g).is_empty());
}

#[tokio::test]
async fn a_reset_during_a_turn_in_is_refused() {
    let mut g = with_quests(Authority::AuthorityGameMaster).await;
    let log = &mut g.h.instance.player_mut(g.h.viewer).unwrap().quests;
    log.begin_turn_in(WOLVES, TxnId(8_001)).unwrap();
    let character = g.h.character;
    let order = QuestOrder::Reset;
    let refused = g.execute(GmCommand::Quests { character, order }).await;
    assert_eq!(refused, Err(GmError::Refused(GmRefusal::Busy)));
    assert!(quest_jobs(&mut g).is_empty());
}
