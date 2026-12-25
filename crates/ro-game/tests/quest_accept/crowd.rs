//! A crowd at one quest giver (Phase 5 acceptance): a hundred players each send an accept and a turn-in in
//! one tick. The scripts answer only as many calls a tick as their budget holds; every other request waits
//! and is answered in a later tick, and none waits so long that it is dropped
//! ([`QuestSettings::script_wait`]).

use std::sync::Mutex;

use ro_game::quest::QuestRpc;
use ro_game::quest::rules::expires_at;
use ro_game::quest::script::{QuestContext, QuestHook, QuestNeeds, QuestScriptError, QuestScripts};
use ro_game::unit::PlayerId;

use super::bag::{AFAR, POINTS, carrier};
use super::scripts::{Answer, NOTHING, PLAIN};
use super::*;

/// The players of the crowd.
const CROWD: usize = 100;
/// The calls the scripts answer in one tick: as many as `ro_script::ScriptLimits::default()` lets start, 40,000
/// steps a tick with 10,000 kept free for each call (`LuaScripts::call`). `ro-game` cannot name `ro-script`
/// (R-ARCH-5), so the number stands here.
const CALLS_PER_TICK: usize = 4;

/// What the scripts answered.
#[derive(Debug, Default)]
struct Meter {
    /// The calls answered since the start of the present tick.
    this_tick: usize,
    /// The calls answered in each tick that ended.
    ticks: Vec<usize>,
    /// Every call answered, in order.
    answered: Vec<(QuestHook, QuestId)>,
}

/// The scripts of plain quests with a budget per tick: over it they answer `OverBudget`, as `LuaScripts`
/// does.
#[derive(Clone, Default)]
struct Metered(Arc<Mutex<Meter>>);

impl QuestScripts for Metered {
    fn begin_tick(&mut self) {
        let mut meter = self.0.lock().unwrap();
        let used = std::mem::take(&mut meter.this_tick);
        meter.ticks.push(used);
    }

    fn handles(&self, _quest: QuestId, hook: QuestHook) -> bool {
        PLAIN.contains(&hook)
    }

    fn needs(&self, _quest: QuestId) -> Option<&QuestNeeds> {
        None
    }

    fn call(&mut self, hook: QuestHook, quest: QuestId, _context: &QuestContext) -> Answer {
        let mut meter = self.0.lock().unwrap();
        if meter.this_tick >= CALLS_PER_TICK {
            return Err(QuestScriptError::OverBudget);
        }
        meter.this_tick += 1;
        meter.answered.push((hook, quest));
        NOTHING
    }
}

/// Each player of the crowd stands at the giver with [`AFAR`] done; in one tick each asks for [`POINTS`] and
/// turns [`AFAR`] in. Every request is answered once, within the wait the rules allow, and no tick asks the
/// scripts for more than their budget.
#[tokio::test]
async fn a_hundred_players_accept_and_turn_in_in_one_tick() {
    let mut s = carrier().await;
    let settings = QuestSettings::default();
    s.h.instance.set_quest_settings(settings);
    let meter = Metered::default();
    s.h.instance.set_quest_scripts(Box::new(meter.clone()));
    let (afar, now) = (s.quest(AFAR), s.now());
    let crowd: Vec<PlayerId> = (0..CROWD).map(|_| s.h.subject(VIEWER).0).collect();
    for id in &crowd {
        let log = &mut s.h.instance.player_mut(*id).unwrap().quests;
        log.accept(&afar, now, expires_at(&afar, now)).unwrap();
        for (task, asked) in afar.tasks.kill_tasks() {
            log.raise(AFAR, task, asked.kills, asked.kills);
        }
    }

    let giver = s.giver();
    for id in &crowd {
        let accept = QuestRpc::Accept {
            quest: Some(by_path(&path(POINTS))),
            npc: Some(giver.clone()),
        };
        s.h.instance.quest_request(*id, accept);
        s.h.instance.turn_in_from_afar(*id, AFAR, 0);
    }

    // Both requests of a player are answered when it holds POINTS alone: the turn-in has committed.
    let done = |s: &Stay| {
        crowd.iter().all(|id| {
            let log = &s.h.instance.player(*id).unwrap().player.quests;
            log.accepted().iter().map(|quest| quest.quest).eq([POINTS])
        })
    };
    let tick = s.h.instance.tick_budget();
    let ticks_allowed = settings.script_wait.as_nanos() / tick.as_nanos();
    let mut ticks: u128 = 0;
    while !done(&s) {
        assert!(
            ticks < ticks_allowed,
            "a request still waits after {ticks} ticks"
        );
        for job in s.exchanges() {
            job.done.send(Ok(())).unwrap();
        }
        s.h.clock.advance(tick);
        s.h.ack();
        ticks += 1;
    }

    let meter = meter.0.lock().unwrap();
    let mut per_tick = meter.ticks.clone();
    per_tick.push(meter.this_tick);
    assert!(
        per_tick.iter().all(|calls| *calls <= CALLS_PER_TICK),
        "{per_tick:?}"
    );
    assert_eq!(
        per_tick.iter().max(),
        Some(&CALLS_PER_TICK),
        "vacuum guard: the budget held requests back"
    );
    let asked = |wanted: (QuestHook, QuestId)| {
        let calls = meter.answered.iter();
        calls.filter(|call| **call == wanted).count()
    };
    let accepts = asked((QuestHook::Accepted, POINTS));
    let turn_ins = asked((QuestHook::TurnedIn, AFAR));
    assert_eq!((accepts, turn_ins), (CROWD, CROWD), "each request once");
    assert_eq!(meter.answered.len(), 2 * CROWD);
}
