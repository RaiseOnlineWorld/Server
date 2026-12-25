//! The `Killed` hook: asked after the credit, never in its way.

use std::sync::Mutex;

use ro_content::quest::TaskIndex;
use ro_game::quest::script::{
    QuestAction, QuestContext, QuestHook, QuestNeeds, QuestScriptError, QuestScripts, ScriptAnswer,
};
use ro_util::ItemId;

use super::*;

type Answer = Result<ScriptAnswer, QuestScriptError>;

/// Scripts with a `Killed` hook for [`WOLVES`] and [`ANY_LEVEL`]: what they were asked, and their next answers
/// (then: nothing).
#[derive(Clone, Default)]
struct Scripts {
    asked: Arc<Mutex<Vec<(QuestId, i32)>>>,
    answers: Arc<Mutex<Vec<Answer>>>,
}

impl QuestScripts for Scripts {
    fn begin_tick(&mut self) {}

    fn handles(&self, quest: QuestId, hook: QuestHook) -> bool {
        [WOLVES, ANY_LEVEL].contains(&quest) && hook == QuestHook::Killed
    }

    fn needs(&self, _quest: QuestId) -> Option<&QuestNeeds> {
        None
    }

    fn call(&mut self, hook: QuestHook, quest: QuestId, context: &QuestContext) -> Answer {
        assert_eq!(hook, QuestHook::Killed);
        self.asked
            .lock()
            .unwrap()
            .push((quest, context.progress[0].1));
        let mut answers = self.answers.lock().unwrap();
        if answers.is_empty() {
            Ok(ScriptAnswer::Standard(Vec::new()))
        } else {
            answers.remove(0)
        }
    }
}

async fn scripted(answers: Vec<Answer>) -> (Hunt, Scripts) {
    let mut s = hunt().await;
    let scripts = Scripts::default();
    *scripts.answers.lock().unwrap() = answers;
    s.h.instance.set_quest_scripts(Box::new(scripts.clone()));
    (s, scripts)
}

impl Scripts {
    fn asked(&self) -> Vec<(QuestId, i32)> {
        self.asked.lock().unwrap().clone()
    }
}

#[tokio::test]
async fn a_plain_quest_never_enters_lua_on_a_kill() {
    let (mut s, scripts) = scripted(Vec::new()).await;
    let viewer = s.viewer();
    s.accept(viewer, &[TWICE]);
    s.kill(&[(viewer, HP)]);
    assert_eq!(s.count(viewer, TWICE), [1, 1]);
    assert_eq!(scripts.asked(), []);
    s.accept(viewer, &[WOLVES]);
    s.kill(&[(viewer, HP)]);
    assert_eq!(scripts.asked(), [(WOLVES, 1)], "after the credit");
}

// covers: rpc:ModularPlayerCharacter_C.ClinetUpdateAcceptedQuest
#[tokio::test]
async fn progress_of_a_script_replaces_the_entry_and_stops_at_the_target() {
    let more = QuestAction::AddProgress {
        task: TaskIndex(0),
        amount: 9,
    };
    let (mut s, _) = scripted(vec![Ok(ScriptAnswer::Standard(vec![more]))]).await;
    let viewer = s.viewer();
    s.accept(viewer, &[PROTEANS, WOLVES]);
    let mark = s.mark();
    s.kill(&[(viewer, HP)]);
    assert_eq!(s.count(viewer, WOLVES), [2, 0]);
    assert_eq!(
        s.told(mark),
        ["SendClinetUpdateQuestTask", "ClinetUpdateAcceptedQuest"]
    );
    let changed =
        s.h.calls_since::<pawn::ClinetUpdateAcceptedQuestParams>(mark, s.h.pawn_channel());
    let state = changed[0].new_quest_durum.clone().unwrap().task_progress;
    assert_eq!((changed[0].index, state.task1), (Some(1), 2));
}

/// No script time: the kill counts at once, the script is asked in the next tick, in the order of the kills.
#[tokio::test]
async fn a_kill_over_the_script_budget_still_counts() {
    let wait = || Err(QuestScriptError::OverBudget);
    let (mut s, scripts) = scripted(vec![wait(), wait(), wait()]).await;
    let viewer = s.viewer();
    s.accept(viewer, &[WOLVES, ANY_LEVEL]);
    let blow = hit(UnitRef::Player(viewer), UnitRef::Npc(s.wolf), HP);
    s.h.instance.apply(&mut vec![blow]);
    assert_eq!(s.count(viewer, WOLVES), [1, 0]);
    assert_eq!(s.count(viewer, ANY_LEVEL), [1, 0]);
    assert_eq!(scripts.asked().len(), 2);
    // Still no time: the first one is asked, the second is not.
    s.h.ack();
    assert_eq!(scripts.asked().len(), 3);
    s.h.ack();
    let asked = scripts.asked();
    assert_eq!(asked[3..], [(WOLVES, 1), (ANY_LEVEL, 1)]);
    s.h.ack();
    assert_eq!(scripts.asked().len(), 5, "each once");
}

/// The quest was given up, or the player left, while the script waited.
#[tokio::test]
async fn a_waiting_script_call_ends_with_its_quest() {
    let wait = Err(QuestScriptError::OverBudget);
    let (mut s, scripts) = scripted(vec![wait]).await;
    let viewer = s.viewer();
    s.accept(viewer, &[WOLVES]);
    let blow = hit(UnitRef::Player(viewer), UnitRef::Npc(s.wolf), HP);
    s.h.instance.apply(&mut vec![blow]);
    assert_eq!(scripts.asked().len(), 1);
    let log = &mut s.h.instance.player_mut(viewer).unwrap().quests;
    log.abandon(WOLVES).unwrap();
    s.h.ack();
    assert_eq!(scripts.asked().len(), 1);
}

/// A script that fails, refuses or asks for an item changes nothing about the kill.
#[tokio::test]
async fn a_bad_answer_leaves_the_kill_as_it_is() {
    let item = QuestAction::GiveItem {
        item: ItemId(389_010_000),
        count: 1,
    };
    let more = QuestAction::AddProgress {
        task: TaskIndex(0),
        amount: 1,
    };
    let nowhere = QuestAction::AddProgress {
        task: TaskIndex(4),
        amount: 1,
    };
    for answer in [
        Err(QuestScriptError::Failed),
        Err(QuestScriptError::Missing),
        Ok(ScriptAnswer::Refuse("no".to_owned())),
        Ok(ScriptAnswer::Standard(vec![more.clone(), item])),
        Ok(ScriptAnswer::Standard(vec![more, nowhere])),
    ] {
        let (mut s, scripts) = scripted(vec![answer.clone()]).await;
        let viewer = s.viewer();
        s.accept(viewer, &[WOLVES]);
        s.kill(&[(viewer, HP)]);
        assert_eq!(scripts.asked().len(), 1);
        assert_eq!(s.count(viewer, WOLVES), [1, 0], "{answer:?}");
    }
}
