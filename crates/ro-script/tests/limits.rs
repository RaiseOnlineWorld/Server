//! A script that loops, hoards memory or fails ends, and only its own request fails.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use common::{A, B, C, REST, call, clock, compile, context, host, index, standard, with_hook};
use ro_game::quest::script::{QuestHook, QuestScriptError, QuestScripts, ScriptAnswer};
use ro_script::{LuaScripts, ScriptError, ScriptLimits, ScriptSet, ScriptSources};
use ro_util::Clock;

/// Every loop here must end by counting: the test clock stands still.
#[test]
fn an_endless_loop_ends_with_timeout() {
    for text in [
        "while true do end",
        "repeat until false",
        "for i = 1, math.huge do end",
        "local t = { 1 } while true do table.sort(t, function() return false end) end",
        "for k in next, { 1 }, nil do while true do end end",
    ] {
        match compile(text) {
            Err(ScriptError::Timeout { at, .. }) => assert_eq!(at.file, "special/a.luau"),
            other => panic!("{text}: {other:?}"),
        }
        let mut scripts = with_hook("accepted", text);
        assert_eq!(
            call(&mut scripts, QuestHook::Accepted),
            Err(QuestScriptError::Failed),
            "{text}"
        );
        assert_eq!(scripts.call(QuestHook::Accepted, B, &context()), standard());
    }
}

#[test]
fn deep_recursion_ends() {
    let mut scripts = with_hook("accepted", "local function f() return 1 + f() end f()");
    assert_eq!(
        call(&mut scripts, QuestHook::Accepted),
        Err(QuestScriptError::Failed)
    );
    assert_eq!(scripts.call(QuestHook::Accepted, B, &context()), standard());
}

#[test]
fn a_long_library_call_ends() {
    for body in [
        "string.rep(\"x\", 4097)",
        "(\"xy\"):rep(1e15)",
        "local t = {} for i = 1, 257 do t[i] = -i end table.sort(t)",
    ] {
        let mut scripts = with_hook("accepted", body);
        assert_eq!(
            call(&mut scripts, QuestHook::Accepted),
            Err(QuestScriptError::Failed),
            "{body}"
        );
        assert!(scripts.take_rebuild().is_none(), "no memory error: {body}");
    }
    let mut scripts = with_hook(
        "accepted",
        "assert(#string.rep(\"x\", 4096) == 4096)\n\
         local t = {} for i = 1, 256 do t[i] = -i end table.sort(t) assert(t[1] == -256)",
    );
    assert_eq!(call(&mut scripts, QuestHook::Accepted), standard());
}

#[test]
fn memory_growth_ends_with_memory_error() {
    let doubling = "local s = \"x\" while true do s = s .. s end";
    assert!(matches!(compile(doubling), Err(ScriptError::Memory { .. })));
}

#[test]
fn after_a_memory_error_plain_quests_go_on_and_the_host_is_replaced() {
    let mut scripts = with_hook("accepted", "local s = \"x\" while true do s = s .. s end");
    assert!(scripts.take_rebuild().is_none(), "healthy");
    assert_eq!(
        call(&mut scripts, QuestHook::Accepted),
        Err(QuestScriptError::Failed)
    );
    assert_eq!(scripts.call(QuestHook::Accepted, B, &context()), standard());
    assert_eq!(
        scripts.call(QuestHook::Accepted, A, &context()),
        Err(QuestScriptError::Failed)
    );

    let rebuild = scripts.take_rebuild().unwrap();
    assert!(scripts.take_rebuild().is_none(), "offered once");
    let mut fresh = std::thread::spawn(rebuild).join().unwrap().unwrap();
    fresh.begin_tick();
    assert_eq!(fresh.call(QuestHook::TurnedIn, A, &context()), standard());
}

#[test]
fn the_vm_answers_after_a_runtime_error() {
    let mut scripts =
        host("quest.define(\"Zone/A\", { accepted = function(ctx) local x = nil; x.y = 1 end })");
    for _ in 0..3 {
        assert_eq!(
            call(&mut scripts, QuestHook::Accepted),
            Err(QuestScriptError::Failed)
        );
        assert_eq!(call(&mut scripts, QuestHook::TurnedIn), standard());
    }
}

/// The two hooks of one request fit into a tick together (`ScriptLimits::validate`); each call of the busy
/// script takes more than half of `call_steps`, so the third call of a tick finds no room.
#[test]
fn requests_over_the_tick_budget_run_in_the_next_tick() {
    let limits = ScriptLimits {
        call_steps: 1_000,
        tick_steps: 2_000,
        ..ScriptLimits::default()
    };
    let busy = "quest.define(\"Zone/A\", { accepted = function() for i = 1, 600 do end end })";
    let sources = ScriptSources::from_texts([("rest.luau", REST), ("a.luau", busy)]);
    let mut scripts = LuaScripts::build(&sources, index(), limits, clock()).unwrap();
    scripts.begin_tick();
    assert!(
        scripts.has_room(2),
        "a fresh tick holds both hooks of a request"
    );
    assert_eq!(scripts.call(QuestHook::Accepted, A, &context()), standard());
    assert!(scripts.has_room(1));
    assert!(!scripts.has_room(2), "the reservation counts what was used");
    assert_eq!(scripts.call(QuestHook::Accepted, A, &context()), standard());
    assert!(!scripts.has_room(1));
    assert_eq!(
        scripts.call(QuestHook::Accepted, A, &context()),
        Err(QuestScriptError::OverBudget)
    );
    scripts.begin_tick();
    assert!(scripts.has_room(2));
    assert_eq!(scripts.call(QuestHook::Accepted, A, &context()), standard());
}

#[test]
fn limits_whose_tick_cannot_hold_both_hooks_of_a_request_are_refused() {
    let limits = ScriptLimits {
        call_steps: 1_000,
        tick_steps: 1_999,
        ..ScriptLimits::default()
    };
    assert!(matches!(limits.validate(), Err(ScriptError::Limits(_))));
    let sources = ScriptSources::from_texts([("rest.luau", REST)]);
    assert!(matches!(
        LuaScripts::build(&sources, index(), limits, clock()),
        Err(ScriptError::Limits(_))
    ));
}

#[test]
fn many_plain_quests_fit_into_one_tick() {
    let mut scripts = host("quest.simple(\"Zone/A\")");
    scripts.begin_tick();
    for _ in 0..200 {
        for quest in [A, B, C] {
            assert_eq!(
                scripts.call(QuestHook::Accepted, quest, &context()),
                Ok(ScriptAnswer::Standard(Vec::new()))
            );
        }
    }
}

/// A clock that moves on by a fixed amount at every reading: a machine that is slow or was parked.
struct SlowClock {
    start: Instant,
    readings: AtomicU64,
    millis: u64,
}

impl Clock for SlowClock {
    fn now(&self) -> Instant {
        let readings = self.readings.fetch_add(1, Ordering::SeqCst);
        self.start + Duration::from_millis(readings * self.millis)
    }

    fn unix_millis(&self) -> i64 {
        0
    }
}

fn slow_host(millis: u64) -> LuaScripts {
    let set: Arc<ScriptSet> = compile("quest.simple(\"Zone/A\")").unwrap();
    let clock = SlowClock {
        start: Instant::now(),
        readings: AtomicU64::new(0),
        millis,
    };
    LuaScripts::new(set, Arc::new(clock)).unwrap()
}

#[test]
fn a_slow_machine_refuses_nobody() {
    // 5 ms at every reading: far over a tick's script time, below the backstop.
    let mut scripts = slow_host(5);
    assert_eq!(call(&mut scripts, QuestHook::Accepted), standard());
    // The next one only waits.
    assert_eq!(
        scripts.call(QuestHook::Accepted, B, &context()),
        Err(QuestScriptError::OverBudget)
    );
    assert_eq!(call(&mut scripts, QuestHook::Accepted), standard());
}

#[test]
fn the_backstop_ends_a_call_that_stands_still() {
    let mut scripts = slow_host(60);
    assert_eq!(
        call(&mut scripts, QuestHook::Accepted),
        Err(QuestScriptError::Failed)
    );
}
