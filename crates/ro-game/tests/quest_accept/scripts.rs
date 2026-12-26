//! The way of an accept through the quest's script: asked once, obeyed when it refuses, never replaced by
//! the data when it gives no answer, and waited for when the tick has no script time left.

use std::collections::VecDeque;
use std::sync::Mutex;

use ro_content::quest::TaskIndex;
use ro_game::instance::{InstanceInput, LeaveReason};
use ro_game::quest::script::{
    QuestAction, QuestContext, QuestHook, QuestNeeds, QuestScriptError, QuestScripts, ScriptAnswer,
    ScriptQuestState, ScriptRebuild,
};
use ro_protocol::enums::MmoESystemMessageType;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::ItemId;

use super::*;

pub type Answer = Result<ScriptAnswer, QuestScriptError>;

pub const NOTHING: Answer = Ok(ScriptAnswer::Standard(Vec::new()));

/// What the test's scripts were asked, and what they answer next; [`NOTHING`] when the list is empty.
#[derive(Default)]
pub struct Book {
    calls: Vec<(QuestHook, QuestId, QuestContext)>,
    answers: VecDeque<Answer>,
    pub ticks: usize,
}

/// Scripts that have a say at the hooks `handles`.
#[derive(Clone)]
pub struct Scripts {
    pub book: Arc<Mutex<Book>>,
    handles: &'static [QuestHook],
    needs: QuestNeeds,
    /// What replaces them after a failure.
    pub next: Arc<Mutex<Option<Scripts>>>,
    /// How many calls the present tick still has room for, as `QuestScripts::has_room` reports it;
    /// `None`: any number.
    room: Arc<Mutex<Option<u64>>>,
}

impl Scripts {
    pub fn new(handles: &'static [QuestHook], answers: Vec<Answer>) -> Self {
        let book = Book {
            answers: answers.into(),
            ..Book::default()
        };
        Self {
            book: Arc::new(Mutex::new(book)),
            handles,
            needs: QuestNeeds::default(),
            next: Arc::default(),
            room: Arc::default(),
        }
    }

    /// Lets `has_room` report room for `calls` calls from now on; `None`: any number.
    pub fn set_room(&self, calls: Option<u64>) {
        *self.room.lock().unwrap() = calls;
    }

    /// The hooks asked so far, with their quests.
    pub fn asked(&self) -> Vec<(QuestHook, QuestId)> {
        let book = self.book.lock().unwrap();
        book.calls.iter().map(|call| (call.0, call.1)).collect()
    }
}

impl QuestScripts for Scripts {
    fn begin_tick(&mut self) {
        self.book.lock().unwrap().ticks += 1;
    }

    fn handles(&self, _quest: QuestId, hook: QuestHook) -> bool {
        self.handles.contains(&hook)
    }

    fn needs(&self, _quest: QuestId) -> Option<&QuestNeeds> {
        Some(&self.needs)
    }

    fn has_room(&self, calls: u64) -> bool {
        self.room.lock().unwrap().is_none_or(|room| calls <= room)
    }

    fn call(&mut self, hook: QuestHook, quest: QuestId, context: &QuestContext) -> Answer {
        let mut book = self.book.lock().unwrap();
        book.calls.push((hook, quest, context.clone()));
        book.answers.pop_front().unwrap_or(NOTHING)
    }

    fn take_rebuild(&mut self) -> Option<ScriptRebuild> {
        let next = self.next.lock().unwrap().take()?;
        Some(Box::new(move || {
            Some(Box::new(next) as Box<dyn QuestScripts>)
        }))
    }
}

/// The hooks a plain quest has, and those of one that may refuse.
pub const PLAIN: &[QuestHook] = &[QuestHook::Accepted, QuestHook::TurnedIn];
const WITH_A_SAY: &[QuestHook] = &[QuestHook::CanAccept, QuestHook::Accepted];

pub async fn with(scripts: &Scripts) -> Stay {
    let mut s = stay().await;
    use_scripts(&mut s, scripts);
    s
}

/// The instance asks `scripts` from now on, and the client can read their lines.
pub fn use_scripts(s: &mut Stay, scripts: &Scripts) {
    // The lines of a script go over the controller's component, which exists from here on.
    let channel = s.h.pc_channel();
    let enter = call(
        &pc::AuthorizeEnterGameParams {},
        &udp::MMO_PLAYER_CONTROLLER_C,
    );
    let bunch = s.h.client.actor_calls(channel, true, &[enter]);
    s.h.send(&[bunch]);
    s.h.instance.set_quest_scripts(Box::new(scripts.clone()));
}

/// The system messages since `mark`: type and text.
pub fn lines(s: &Stay, mark: usize) -> Vec<(MmoESystemMessageType, String)> {
    let component = &udp::SOCIAL_SYSTEM_COMPONENT_C;
    s.h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == s.h.pc_channel() && !d.open)
        .flat_map(|d| {
            ue_client::component_calls::<social::ClientReceiveSystemMessageParams>(d, component)
        })
        .map(|(_, line)| {
            let text = line.message.unwrap().to_text().unwrap();
            (line.system_message_type.unwrap(), text)
        })
        .collect()
}

#[tokio::test]
async fn every_accept_asks_the_script_once() {
    let scripts = Scripts::new(PLAIN, Vec::new());
    let mut s = with(&scripts).await;
    s.accept(&[WOLVES, HURRY]);
    assert_eq!(s.accepted(), [WOLVES, HURRY]);
    let accepted = QuestHook::Accepted;
    assert_eq!(scripts.asked(), [(accepted, WOLVES), (accepted, HURRY)]);
    // What the rules refuse never reaches it.
    s.accept(&[WOLVES, OFF, NEXT]);
    assert_eq!(scripts.asked().len(), 2);
    // The hook that may refuse comes first, and both are asked.
    let scripts = Scripts::new(WITH_A_SAY, Vec::new());
    s.h.instance.set_quest_scripts(Box::new(scripts.clone()));
    s.accept(&[BEARS]);
    assert_eq!(
        scripts.asked(),
        [(QuestHook::CanAccept, BEARS), (accepted, BEARS)]
    );
}

#[tokio::test]
async fn a_script_that_refuses_is_obeyed_and_its_text_shown() {
    let no = Ok(ScriptAnswer::Refuse("Not today.".to_owned()));
    let scripts = Scripts::new(WITH_A_SAY, vec![no]);
    let mut s = with(&scripts).await;
    let mark = s.mark();
    s.accept(&[WOLVES]);
    assert_eq!(s.accepted(), []);
    assert_eq!(scripts.asked(), [(QuestHook::CanAccept, WOLVES)]);
    assert_eq!(s.told(mark), [] as [&str; 0]);
    let status = MmoESystemMessageType::Status;
    assert_eq!(lines(&s, mark), [(status, "Not today.".to_owned())]);
}

/// No answer, no accept, at either hook; the next accept is asked anew.
#[tokio::test]
async fn a_script_without_an_answer_accepts_nothing() {
    for error in [QuestScriptError::Missing, QuestScriptError::Failed] {
        for answers in [vec![Err(error)], vec![NOTHING, Err(error)]] {
            let scripts = Scripts::new(WITH_A_SAY, answers);
            let mut s = with(&scripts).await;
            let mark = s.mark();
            s.accept(&[WOLVES]);
            assert_eq!(s.accepted(), [], "{error:?}");
            assert_eq!(s.told(mark), [] as [&str; 0]);
            s.accept(&[WOLVES]);
            assert_eq!(s.accepted(), [WOLVES], "vacuum guard");
        }
    }
}

#[tokio::test]
async fn an_accept_over_the_budget_runs_in_the_next_tick() {
    let busy = Err(QuestScriptError::OverBudget);
    let scripts = Scripts::new(PLAIN, vec![busy.clone(), busy]);
    let mut s = with(&scripts).await;
    s.accept(&[WOLVES]);
    assert_eq!(s.accepted(), []);
    // One request waits per player: another one is dropped, also for the same quest.
    s.accept(&[BEARS, WOLVES]);
    assert_eq!(s.accepted(), []);
    assert_eq!(scripts.asked().len(), 2, "asked once per tick");
    let mark = s.mark();
    s.h.tick();
    assert_eq!(s.accepted(), [WOLVES]);
    s.h.tick();
    assert_eq!(s.told(mark), ["ClinetNewAcceptQuest"]);
    assert_eq!(scripts.asked().len(), 3);
    let ticks = scripts.book.lock().unwrap().ticks;
    assert!(ticks >= 4, "the script time comes back every tick: {ticks}");
}

/// An accept asks each of its hooks once (P9-363): while the tick has no room for both, neither is asked,
/// so `CanAccept` never runs again because `Accepted` found no script time.
#[tokio::test]
async fn an_accept_that_waits_for_script_time_asks_each_hook_once() {
    let scripts = Scripts::new(WITH_A_SAY, Vec::new());
    scripts.set_room(Some(1));
    let mut s = with(&scripts).await;
    s.accept(&[WOLVES]);
    assert_eq!(s.accepted(), []);
    assert_eq!(scripts.asked(), [], "no hook before both fit");
    scripts.set_room(None);
    s.h.tick();
    assert_eq!(
        s.accepted(),
        [WOLVES],
        "vacuum guard: it waited, it was not dropped"
    );
    assert_eq!(
        scripts.asked(),
        [
            (QuestHook::CanAccept, WOLVES),
            (QuestHook::Accepted, WOLVES)
        ]
    );
}

/// The rules are asked again before the script: what changed while the accept waited counts.
#[tokio::test]
async fn a_waiting_accept_is_checked_from_the_start() {
    let busy = Err(QuestScriptError::OverBudget);
    let scripts = Scripts::new(PLAIN, vec![busy]);
    let mut s = with(&scripts).await;
    s.accept(&[WOLVES]);
    s.player_mut().unit.position += Vec3::X * 5_000.0;
    s.h.tick();
    assert_eq!(s.accepted(), []);
    assert_eq!(scripts.asked().len(), 1, "the NPC is too far away now");
    s.player_mut().unit.position -= Vec3::X * 5_000.0;
    s.h.tick();
    assert_eq!(s.accepted(), [], "and it does not wait any longer");
}

/// A logout asked between two ticks while an accept waits for script time: the tick applies the leave
/// before the quest pass asks the waiting accepts again, so the script is not asked for a player that is
/// leaving and no accept starts beside the leave. The twin run without the leave proves that the accept
/// was asked again in that tick.
#[tokio::test]
async fn a_logout_asked_while_an_accept_waits_asks_no_script() {
    for leaves in [false, true] {
        let scripts = Scripts::new(PLAIN, vec![Err(QuestScriptError::OverBudget)]);
        let mut s = with(&scripts).await;
        s.accept(&[WOLVES]);
        assert_eq!(
            scripts.asked().len(),
            1,
            "vacuum guard: asked once, over the budget"
        );
        if leaves {
            let (character, admission) = (s.h.character, s.h.admission);
            let leave = InstanceInput::PlayerLeave {
                character,
                admission,
                reason: LeaveReason::Logout,
            };
            s.h.inbound.try_send(leave).unwrap();
        }
        s.h.tick();
        if leaves {
            assert_eq!(s.h.instance.player_count(), 0);
            assert_eq!(scripts.asked().len(), 1, "not asked beside the leave");
        } else {
            assert_eq!(
                scripts.asked().len(),
                2,
                "vacuum guard: asked again in this tick"
            );
            assert_eq!(s.accepted(), [WOLVES]);
        }
    }
}

#[tokio::test]
async fn a_waiting_accept_ends_with_the_player() {
    let busy = || Err(QuestScriptError::OverBudget);
    // The player leaves.
    let scripts = Scripts::new(PLAIN, vec![busy()]);
    let mut s = with(&scripts).await;
    s.accept(&[WOLVES]);
    let (character, admission) = (s.h.character, s.h.admission);
    s.h.input(InstanceInput::PlayerLeave {
        character,
        admission,
        reason: LeaveReason::Disconnected,
    });
    assert_eq!(s.h.instance.player_count(), 0);
    s.h.tick();
    // The tick of the leave applied the leave before the quest pass: not asked again.
    let asked = scripts.asked().len();
    s.h.tick();
    assert_eq!(scripts.asked().len(), asked);

    // The player goes to another zone.
    let scripts = Scripts::new(PLAIN, vec![busy(), busy()]);
    let mut s = with(&scripts).await;
    s.accept(&[WOLVES]);
    start_transfer(&mut s);
    s.h.tick();
    assert_eq!(s.accepted(), []);

    // The scripts never have time.
    let scripts = Scripts::new(PLAIN, (0..100).map(|_| busy()).collect());
    let mut s = with(&scripts).await;
    s.accept(&[WOLVES]);
    s.advance(SignedDuration::from_millis(1_999));
    let asked = scripts.asked().len();
    assert_eq!(asked, 2, "vacuum guard: it still waits");
    s.advance(SignedDuration::from_millis(1));
    s.h.tick();
    assert_eq!(scripts.asked().len(), asked, "dropped after two seconds");
    assert_eq!(s.accepted(), []);
}

/// Progress is in the record of the accept, the text comes after it.
#[tokio::test]
async fn what_the_script_asks_for_comes_with_the_accept() {
    let progress = |task, amount| QuestAction::AddProgress {
        task: TaskIndex(task),
        amount,
    };
    let say = QuestAction::Say("Good hunting.".to_owned());
    let answer = ScriptAnswer::Standard(vec![progress(0, 2), say, progress(1, 99)]);
    let scripts = Scripts::new(PLAIN, vec![Ok(answer)]);
    let mut s = with(&scripts).await;
    let mark = s.mark();
    s.accept(&[WOLVES]);
    assert_eq!(s.log().get(WOLVES).unwrap().tasks, [2, 5, 0, 0, 0]);
    let told = s.calls::<pawn::ClinetNewAcceptQuestParams>(mark);
    let state = told[0].new_quest_durum.clone().unwrap().task_progress;
    assert_eq!((state.task1, state.task2), (2, 5), "at most the target");
    assert_eq!(lines(&s, mark).len(), 1);
}

/// An accept cannot carry these out: nothing at all happens.
#[tokio::test]
async fn a_request_an_accept_cannot_do_refuses_it() {
    let task = TaskIndex(0);
    for action in [
        QuestAction::WaiveTask { task },
        QuestAction::AddProgress { task, amount: 0 },
        QuestAction::AddProgress {
            task: TaskIndex(2),
            amount: 1,
        },
    ] {
        let say = QuestAction::Say("Nothing of it.".to_owned());
        let answer = ScriptAnswer::Standard(vec![say, action.clone()]);
        let scripts = Scripts::new(PLAIN, vec![Ok(answer)]);
        let mut s = with(&scripts).await;
        let mark = s.mark();
        s.accept(&[WOLVES]);
        assert_eq!(s.accepted(), [], "{action:?}");
        assert_eq!(lines(&s, mark), []);
        s.accept(&[WOLVES]);
        assert_eq!(s.accepted(), [WOLVES], "vacuum guard");
    }
}

/// The copies a script reads: the player, the quest, the quest before it, and what the script declared.
#[tokio::test]
async fn the_context_holds_what_the_data_and_the_script_name() {
    let mut scripts = Scripts::new(PLAIN, Vec::new());
    let scroll = ItemId(910_352_000);
    scripts.needs = QuestNeeds {
        items: vec![scroll],
        quests: vec![BEARS, QuestId(99)],
    };
    let mut s = with(&scripts).await;
    s.accept(&[WOLVES, BEARS]);
    s.finish(WOLVES, None);
    s.accept(&[NEXT]);
    assert_eq!(s.accepted(), [BEARS, NEXT]);
    let (hook, quest, context) = scripts.book.lock().unwrap().calls.pop().unwrap();
    assert_eq!((hook, quest), (QuestHook::Accepted, NEXT));
    let player = s.player_mut();
    assert_eq!(
        (context.level, context.class, context.nation),
        (player.level, player.class, player.nation)
    );
    assert_eq!(context.items, [(scroll, 0)]);
    assert_eq!(
        context.quests,
        [
            (WOLVES, ScriptQuestState::Completed),
            (BEARS, ScriptQuestState::Accepted),
            (NEXT, ScriptQuestState::None),
            (QuestId(99), ScriptQuestState::None),
        ]
    );
    assert_eq!(context.tasks, 2);
    assert_eq!(context.progress, [(TaskIndex(0), 0), (TaskIndex(1), 0)]);
}

/// A host that a failure made unusable is replaced off the tick; until then the old one is asked.
#[tokio::test]
async fn a_failed_host_is_replaced_at_the_start_of_a_later_tick() {
    let scripts = Scripts::new(PLAIN, vec![Err(QuestScriptError::Failed)]);
    let fresh = Scripts::new(PLAIN, Vec::new());
    *scripts.next.lock().unwrap() = Some(fresh.clone());
    let mut s = with(&scripts).await;
    s.accept(&[WOLVES]);
    assert_eq!(s.accepted(), []);
    for _ in 0..200 {
        s.h.tick();
        if fresh.book.lock().unwrap().ticks > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    s.accept(&[WOLVES]);
    assert_eq!(s.accepted(), [WOLVES]);
    assert_eq!((scripts.asked().len(), fresh.asked().len()), (1, 1));
}
