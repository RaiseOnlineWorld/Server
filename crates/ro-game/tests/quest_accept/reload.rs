//! Newer quest scripts reach a running instance (Phase 5 Task 12b): built off the tick, swapped in at the
//! start of one, met by the accepts that wait for script time, and never lost beside a rebuild. The Lua
//! side, with files, is `crates/ro-script/tests/desk.rs`.

use std::sync::Mutex;
use std::sync::mpsc as blocking;
use std::time::Duration;

use ro_game::quest::script::{
    FollowedScripts, QuestAction, QuestScriptError, QuestScripts, ScriptAnswer, ScriptFeed,
    ScriptRebuild,
};

use super::bag::{COIN, GOLD, HIDE, HIDES, PURSE, carrier, inv};
use super::scripts::{PLAIN, Scripts, with};
use super::*;

/// Hands out the builds the test puts in.
#[derive(Clone, Default)]
struct Feed(Arc<Mutex<Option<ScriptRebuild>>>);

impl ScriptFeed for Feed {
    fn newer(&mut self) -> Option<ScriptRebuild> {
        self.0.lock().unwrap().take()
    }
}

impl Feed {
    /// Newer scripts exist; their host is ready when the test says so. `None`: it cannot be built.
    fn publish(&self, scripts: Option<Scripts>) -> blocking::Sender<()> {
        let (ready, wait) = blocking::channel();
        *self.0.lock().unwrap() = Some(held(scripts, wait));
        ready
    }
}

/// A build that waits, on its own thread, until the test lets it go.
fn held(scripts: Option<Scripts>, wait: blocking::Receiver<()>) -> ScriptRebuild {
    Box::new(move || {
        // Dropped by a failed test: end as well.
        let _ = wait.recv();
        scripts.map(|scripts| Box::new(scripts) as Box<dyn QuestScripts>)
    })
}

async fn following(scripts: &Scripts) -> (Stay, Feed) {
    let mut s = with(scripts).await;
    let feed = Feed::default();
    s.h.instance.follow_quest_scripts(FollowedScripts {
        scripts: Box::new(scripts.clone()),
        feed: Box::new(feed.clone()),
    });
    (s, feed)
}

fn ticks(scripts: &Scripts) -> usize {
    scripts.book.lock().unwrap().ticks
}

/// Ticks until `scripts` are in use.
async fn until_in_use(s: &mut Stay, scripts: &Scripts) {
    for _ in 0..1_000 {
        s.h.tick();
        if ticks(scripts) > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the scripts were never used");
}

/// An accept waits for script time while the scripts are loaded again: the old ones answer for it until the
/// new ones are built, then the new ones do, and it is accepted once.
#[tokio::test]
async fn reload_swaps_at_the_tick_boundary_and_a_waiting_accept_meets_the_new_scripts() {
    let busy = (0..2_000).map(|_| Err(QuestScriptError::OverBudget));
    let old = Scripts::new(PLAIN, busy.collect());
    let new = Scripts::new(PLAIN, Vec::new());
    let (mut s, feed) = following(&old).await;
    s.accept(&[WOLVES]);
    assert_eq!(old.asked().len(), 1);

    let ready = feed.publish(Some(new.clone()));
    s.h.tick();
    s.h.tick();
    assert_eq!(s.accepted(), []);
    assert_eq!(ticks(&new), 0, "still being built");
    assert_eq!(old.asked().len(), 3, "the old ones are asked meanwhile");

    ready.send(()).unwrap();
    until_in_use(&mut s, &new).await;
    let (asked, ended) = (old.asked().len(), ticks(&old));
    assert_eq!(s.accepted(), [WOLVES]);
    assert_eq!(new.asked().len(), 1, "asked in the very tick of the swap");
    s.accept(&[BEARS]);
    assert_eq!(new.asked().len(), 2);
    assert_eq!((old.asked().len(), ticks(&old)), (asked, ended));
}

/// The new scripts may refuse what the old ones would have allowed.
#[tokio::test]
async fn a_waiting_accept_can_be_refused_by_the_new_scripts() {
    let busy = (0..2_000).map(|_| Err(QuestScriptError::OverBudget));
    let old = Scripts::new(PLAIN, busy.collect());
    let no = Ok(ScriptAnswer::Refuse("Closed today.".to_owned()));
    let new = Scripts::new(PLAIN, vec![no]);
    let (mut s, feed) = following(&old).await;
    s.accept(&[WOLVES]);
    feed.publish(Some(new.clone())).send(()).unwrap();
    until_in_use(&mut s, &new).await;
    s.h.tick();
    assert_eq!(new.asked().len(), 1, "it does not wait any longer");
    assert_eq!(s.accepted(), []);
    s.accept(&[WOLVES]);
    assert_eq!(s.accepted(), [WOLVES], "vacuum guard");
}

#[tokio::test]
async fn a_host_that_cannot_be_built_leaves_the_old_scripts() {
    let old = Scripts::new(PLAIN, Vec::new());
    let (mut s, feed) = following(&old).await;
    feed.publish(None).send(()).unwrap();
    for _ in 0..20 {
        s.h.tick();
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    s.accept(&[WOLVES]);
    assert_eq!(s.accepted(), [WOLVES]);
    // The next reload arrives all the same.
    let new = Scripts::new(PLAIN, Vec::new());
    feed.publish(Some(new.clone())).send(()).unwrap();
    until_in_use(&mut s, &new).await;
}

/// The scripts are loaded again while an accept, and then a turn-in, waits for its commit. What the old
/// script asked for is in the transaction and in its notice: it is carried out, and the new one, which would
/// refuse, is not asked.
#[tokio::test]
async fn a_reload_between_plan_and_commit_keeps_the_answer() {
    let asks = |text: &str| {
        let coins = QuestAction::GiveItem {
            item: COIN,
            count: 2,
        };
        let say = QuestAction::Say(text.to_owned());
        Scripts::new(PLAIN, vec![Ok(ScriptAnswer::Standard(vec![coins, say]))])
    };
    let refuses = || {
        let no = Ok(ScriptAnswer::Refuse("Closed today.".to_owned()));
        Scripts::new(PLAIN, vec![no])
    };
    let follow = |s: &mut Stay, scripts: &Scripts| {
        let feed = Feed::default();
        s.h.instance.follow_quest_scripts(FollowedScripts {
            scripts: Box::new(scripts.clone()),
            feed: Box::new(feed.clone()),
        });
        feed
    };
    let mut s = carrier().await;
    let coins = |s: &Stay| {
        let bag = s.bag();
        let coins = bag.iter().filter(|(item, ..)| *item == COIN);
        coins.map(|(_, amount, _)| *amount).sum::<u32>()
    };

    let (old, new) = (asks("Good luck."), refuses());
    let feed = follow(&mut s, &old);
    let mark = s.mark();
    s.accept(&[HIDES]);
    feed.publish(Some(new.clone())).send(()).unwrap();
    until_in_use(&mut s, &new).await;
    assert_eq!((s.accepted(), coins(&s)), (vec![], 0), "it still waits");
    s.answer(Ok(()));
    assert_eq!((s.accepted(), coins(&s)), (vec![HIDES], 2));
    assert_eq!(s.said(mark), ["Good luck."]);
    assert_eq!(new.asked(), []);

    let (old, new) = (asks("Well done."), refuses());
    let feed = follow(&mut s, &old);
    s.fill(&[(inv(0), super::bag::held(1, HIDE, 5))]);
    let giver = s.giver();
    let mark = s.mark();
    s.turn_in(HIDES, 0, Some(giver));
    feed.publish(Some(new.clone())).send(()).unwrap();
    until_in_use(&mut s, &new).await;
    assert_eq!(
        (s.accepted(), coins(&s)),
        (vec![HIDES], 0),
        "it still waits"
    );
    s.answer(Ok(()));
    // Three coins are the reward of the quest.
    assert_eq!((s.accepted(), coins(&s)), (vec![], 5));
    assert_eq!(s.wealth().0, PURSE + GOLD);
    assert_eq!(s.said(mark), ["Well done."]);
    assert_eq!(new.asked(), []);
}

/// The old host is being rebuilt after a failure when newer scripts come. Whichever is ready first, the
/// newer ones are in use at the end.
#[tokio::test]
async fn newer_scripts_win_over_a_rebuild_of_the_old_ones() {
    for rebuild_first in [true, false] {
        let old = Scripts::new(PLAIN, vec![Err(QuestScriptError::Failed)]);
        let rebuilt = Scripts::new(PLAIN, Vec::new());
        let new = Scripts::new(PLAIN, Vec::new());
        let (rebuild_ready, wait) = blocking::channel();
        let failing = Failing {
            scripts: old.clone(),
            rebuild: Some(held(Some(rebuilt.clone()), wait)),
        };
        let mut s = with(&old).await;
        let feed = Feed::default();
        s.h.instance.follow_quest_scripts(FollowedScripts {
            scripts: Box::new(failing),
            feed: Box::new(feed.clone()),
        });
        s.accept(&[WOLVES]);
        assert_eq!(s.accepted(), [], "the host failed");
        let new_ready = feed.publish(Some(new.clone()));
        s.h.tick();

        if rebuild_first {
            rebuild_ready.send(()).unwrap();
            until_in_use(&mut s, &rebuilt).await;
            assert_eq!(ticks(&new), 0);
            new_ready.send(()).unwrap();
            until_in_use(&mut s, &new).await;
        } else {
            new_ready.send(()).unwrap();
            until_in_use(&mut s, &new).await;
            // The rebuild belongs to scripts nobody uses any more. Its receiver may be gone already.
            let _ = rebuild_ready.send(());
            for _ in 0..20 {
                s.h.tick();
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            assert_eq!(ticks(&rebuilt), 0);
        }
        s.accept(&[WOLVES]);
        assert_eq!(s.accepted(), [WOLVES]);
        assert_eq!(new.asked().len(), 1);
    }
}

/// [`Scripts`] whose rebuild the test holds back.
struct Failing {
    scripts: Scripts,
    rebuild: Option<ScriptRebuild>,
}

impl QuestScripts for Failing {
    fn begin_tick(&mut self) {
        self.scripts.begin_tick();
    }

    fn handles(&self, quest: QuestId, hook: ro_game::quest::script::QuestHook) -> bool {
        self.scripts.handles(quest, hook)
    }

    fn needs(&self, quest: QuestId) -> Option<&ro_game::quest::script::QuestNeeds> {
        self.scripts.needs(quest)
    }

    fn call(
        &mut self,
        hook: ro_game::quest::script::QuestHook,
        quest: QuestId,
        context: &ro_game::quest::script::QuestContext,
    ) -> Result<ScriptAnswer, QuestScriptError> {
        self.scripts.call(hook, quest, context)
    }

    fn take_rebuild(&mut self) -> Option<ScriptRebuild> {
        self.rebuild.take()
    }
}
