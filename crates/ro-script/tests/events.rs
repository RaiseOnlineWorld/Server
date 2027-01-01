//! The event scripts (Phase 7 Task 6) through `EventScripts`, as an instance uses them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use ro_content::event::definition::PlainSetting;
use ro_content::{Nation, PlayerClass};
use ro_game::event::script::{
    EventHook, EventRequest, EventScriptError, EventScripts, EventView, ScriptPlayer, ScriptUnit,
    Subject, Winner,
};
use ro_script::event::docs::{event_function_page, event_type_file};
use ro_script::event::functions::event_functions;
use ro_script::event::host::{EventSet, LuaEvents, event_limits};
use ro_script::{ScriptError, ScriptSources};
use ro_util::{CharacterId, ManualClock, NpcId};

fn compile(files: &[(&str, &str)], codes: &[&str]) -> Result<Arc<EventSet>, ScriptError> {
    let codes: BTreeSet<String> = codes.iter().map(|code| (*code).to_owned()).collect();
    EventSet::compile(
        &ScriptSources::from_texts(files.iter().copied()),
        &codes,
        event_limits(),
        Arc::new(ManualClock::new(0)),
    )
}

fn host(text: &str) -> LuaEvents {
    let set = compile(&[("arena.luau", text)], &["arena"]).unwrap();
    LuaEvents::new(set, Arc::new(ManualClock::new(0))).unwrap()
}

const TEXTS: &str = "texts = { wave = { en = \"Wave {1} of {2}\", tr = \"{2} dalgadan {1}.\" } }";

/// A host whose event `arena` runs `body` in `hook`.
fn with_hook(hook: &str, body: &str) -> LuaEvents {
    host(&format!(
        "event.define(\"arena\", {{ {TEXTS},\n{hook} = function(ev, what, who)\n{body}\nend }})"
    ))
}

fn player() -> ScriptPlayer {
    ScriptPlayer {
        character: CharacterId(77),
        team: Some(2),
        class: PlayerClass::Warlord,
        level: 80,
        nation: Nation::Elmorad,
    }
}

fn view(subject: Subject) -> EventView {
    EventView {
        stage: Some(3),
        seconds_left: Some(90),
        scores: [4, 9],
        players: [5, 2, 3],
        alive: BTreeMap::from([("guards".to_owned(), 6)]),
        settings: Arc::new(BTreeMap::from([
            ("waves".to_owned(), PlainSetting::Number(5)),
            ("is_open".to_owned(), PlainSetting::Switch(true)),
        ])),
        values: BTreeMap::from([("wave".to_owned(), 2)]),
        subject,
    }
}

fn call(
    scripts: &mut LuaEvents,
    hook: EventHook,
    subject: Subject,
) -> Result<Vec<EventRequest>, EventScriptError> {
    scripts.begin_tick();
    scripts.call("arena", hook, &view(subject))
}

fn started(body: &str) -> Result<Vec<EventRequest>, EventScriptError> {
    call(
        &mut with_hook("started", body),
        EventHook::Started,
        Subject::Run,
    )
}

#[test]
fn every_event_is_registered_once() {
    let one = "event.simple(\"arena\")";
    assert_eq!(compile(&[("a.luau", one)], &["arena"]).unwrap().events(), 1);
    let problems = |files: &[(&str, &str)], codes: &[&str]| match compile(files, codes) {
        Err(ScriptError::Registrations(problems)) => problems,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        problems(&[("a.luau", one)], &["arena", "race"]).missing,
        ["race"]
    );
    assert_eq!(problems(&[("a.luau", one)], &[]).unknown.len(), 1);
    assert_eq!(
        problems(&[("a.luau", one), ("b.luau", one)], &["arena"])
            .duplicate
            .len(),
        1
    );
}

#[test]
fn the_event_scripts_of_the_server_load() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/lua/events");
    let codes: BTreeSet<String> = fs::read_dir(&folder)
        .unwrap()
        .filter_map(|entry| entry.unwrap().file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".luau").map(str::to_owned))
        .collect();
    // 23 events of the seed, the 5 bonus events, the 7 of New Year, the weekly hunting race (content 0544), the first
    // Collection Race Plus (0910), Titan's Arena (0912) and Death Valley's Deathmatch mode (0971)
    assert_eq!(codes.len(), 39);
    let sources = ScriptSources::read(&folder).unwrap();
    let set = EventSet::compile(
        &sources,
        &codes,
        event_limits(),
        Arc::new(ManualClock::new(0)),
    )
    .unwrap();
    assert_eq!((set.files(), set.events()), (39, 39));
}

#[test]
fn simple_event_never_enters_the_vm() {
    let mut scripts = host("event.simple(\"arena\")");
    for hook in EventHook::ALL {
        assert!(!scripts.handles("arena", hook));
        assert_eq!(call(&mut scripts, hook, Subject::Run), Ok(Vec::new()));
    }
}

#[test]
fn a_hook_reads_the_run() {
    let read = "\
assert(ev:code() == \"arena\")
assert(ev:stage() == 3)
assert(ev:time_left() == 90)
assert(ev:score(1) == 4 and ev:score(2) == 9)
assert(ev:players() == 5 and ev:players(1) == 2 and ev:players(2) == 3)
assert(ev:alive(\"guards\") == 6)
assert(ev:config(\"waves\") == 5 and ev:config(\"is_open\") == true)
assert(ev:config(\"other\") == nil)
assert(ev:get(\"wave\") == 2 and ev:get(\"other\") == 0)
ev:set(\"wave\", 3)
assert(ev:get(\"wave\") == 3)";
    assert_eq!(
        started(read),
        Ok(vec![EventRequest::SetValue {
            name: "wave".to_owned(),
            value: 3
        }])
    );
}

#[test]
fn requests_come_in_their_order() {
    let asked = started(
        "ev:add_score(2, -5) ev:set_stage(4) ev:timer(\"next\", 60)
ev:spawn(\"guards\") ev:despawn(\"guards\") ev:draw()",
    );
    assert_eq!(
        asked,
        Ok(vec![
            EventRequest::AddScore {
                team: 2,
                points: -5
            },
            EventRequest::SetStage(4),
            EventRequest::Timer {
                name: "next".to_owned(),
                seconds: 60
            },
            EventRequest::Spawn("guards".to_owned()),
            EventRequest::Despawn("guards".to_owned()),
            EventRequest::Finish(Winner::Draw),
        ])
    );
}

#[test]
fn a_notice_is_a_text_of_the_event_in_the_players_language() {
    let asked = started("ev:notice(\"wave\", 3, 5) ev:notice_team(2, \"wave\", 1)").unwrap();
    let [
        EventRequest::Notice { team: None, text },
        EventRequest::Notice {
            team: Some(2),
            text: second,
        },
    ] = asked.as_slice()
    else {
        panic!("{asked:?}");
    };
    assert_eq!(text.in_language(None), "Wave 3 of 5");
    assert_eq!(text.in_language(Some("tr")), "5 dalgadan 3.");
    assert_eq!(second.numbers, [1]);
    assert_eq!(
        started("ev:notice(\"no_such_text\")"),
        Err(EventScriptError::Failed)
    );
}

#[test]
fn a_text_without_an_english_line_does_not_load() {
    let text =
        "event.define(\"arena\", { texts = { a = { tr = \"x\" } }, started = function() end })";
    let Err(ScriptError::Runtime { message, .. }) = compile(&[("a.luau", text)], &["arena"]) else {
        panic!("it loaded");
    };
    assert!(message.contains("no English line"), "{message}");
}

#[test]
fn players_and_monsters_are_read_only_values() {
    let mut scripts = with_hook(
        "player_entered",
        "assert(what:team() == 2 and what:level() == 80)
assert(what:class() == Class.Warlord and what:nation() == Nation.Elmorad)
ev:win_player(what)",
    );
    assert_eq!(
        call(
            &mut scripts,
            EventHook::PlayerEntered,
            Subject::Player(player())
        ),
        Ok(vec![EventRequest::Finish(Winner::Player(CharacterId(77)))])
    );
    let killed = Subject::Unit {
        unit: ScriptUnit {
            npc: NpcId(1200),
            is_boss: true,
            group: "guards".to_owned(),
            kill_point: 0,
            owner_team: None,
            point: String::new(),
        },
        killer: None,
    };
    let mut scripts = with_hook(
        "unit_killed",
        "assert(what:id() == 1200 and what:is_boss() and what:group() == \"guards\" and who == nil)
ev:win_team(1)",
    );
    assert_eq!(
        call(&mut scripts, EventHook::UnitKilled, killed),
        Ok(vec![EventRequest::Finish(Winner::Team(1))])
    );
    let mut scripts = with_hook("player_left", "what.level = 1");
    assert_eq!(
        call(
            &mut scripts,
            EventHook::PlayerLeft,
            Subject::Player(player())
        ),
        Err(EventScriptError::Failed)
    );
}

#[test]
fn the_hooks_get_what_they_are_about() {
    for (hook, name, subject, check) in [
        (EventHook::Stage, "stage", Subject::Stage(7), "what == 7"),
        (
            EventHook::Timer,
            "timer",
            Subject::Timer("next".to_owned()),
            "what == \"next\"",
        ),
        (
            EventHook::Ended,
            "ended",
            Subject::Result(Winner::Team(2)),
            "what == \"team_2\"",
        ),
    ] {
        let mut scripts = with_hook(name, &format!("assert({check})"));
        assert_eq!(call(&mut scripts, hook, subject), Ok(Vec::new()), "{name}");
    }
}

#[test]
fn an_error_drops_everything_the_call_asked_for() {
    assert_eq!(
        started("ev:add_score(1, 5) error(\"broken\")"),
        Err(EventScriptError::Failed)
    );
}

#[test]
fn a_script_error_costs_only_its_call() {
    let mut scripts = host(
        "event.define(\"arena\", { started = function(ev) error(\"x\") end,
stage = function(ev) ev:draw() end })",
    );
    assert!(call(&mut scripts, EventHook::Started, Subject::Run).is_err());
    assert_eq!(
        call(&mut scripts, EventHook::Stage, Subject::Stage(1)),
        Ok(vec![EventRequest::Finish(Winner::Draw)])
    );
}

#[test]
fn script_cannot_spawn_a_foreign_group() {
    assert_eq!(
        started("ev:spawn(\"dragons\")"),
        Err(EventScriptError::Failed)
    );
}

#[test]
fn only_notices_go_out_after_the_end() {
    let mut told = with_hook("ended", "ev:notice(\"wave\", 1, 1)");
    let result = || Subject::Result(Winner::Nobody);
    assert_eq!(
        call(&mut told, EventHook::Ended, result()).map(|asked| asked.len()),
        Ok(1)
    );
    for request in ["ev:draw()", "ev:spawn(\"guards\")", "ev:set(\"a\", 1)"] {
        let mut scripts = with_hook("ended", request);
        assert_eq!(
            call(&mut scripts, EventHook::Ended, result()),
            Err(EventScriptError::Failed),
            "{request}"
        );
    }
}

#[test]
fn a_hook_has_32_requests_and_no_more() {
    let ask = |count: u32| started(&format!("for i = 1, {count} do ev:add_score(1, 1) end"));
    assert_eq!(ask(32).map(|asked| asked.len()), Ok(32));
    assert_eq!(ask(33), Err(EventScriptError::Failed));
}

#[test]
fn an_endless_hook_ends_and_the_next_one_waits_for_its_tick() {
    let mut scripts = with_hook("started", "while true do end");
    assert_eq!(
        call(&mut scripts, EventHook::Started, Subject::Run),
        Err(EventScriptError::Failed)
    );
    // Without a new tick the steps of the calls add up.
    let answers: Vec<_> = (0..6)
        .map(|_| scripts.call("arena", EventHook::Started, &view(Subject::Run)))
        .collect();
    assert_eq!(answers.last(), Some(&Err(EventScriptError::OverBudget)));
}

#[test]
fn wrong_arguments_are_refused() {
    for body in [
        "ev.draw()",
        "ev:score(3)",
        "ev:score()",
        "ev:add_score(1, 1001)",
        "ev:timer(\"a\", 0)",
        "ev:win_player(1)",
        "ev:notice(\"wave\", \"x\")",
        "ev:notice(\"wave\", 1, 2, 3, 4, 5)",
        "ev:give_item(1)",
        "event.simple(\"arena\")",
    ] {
        assert_eq!(started(body), Err(EventScriptError::Failed), "{body}");
    }
}

#[test]
fn every_function_has_a_hook_a_cost_and_a_line() {
    assert_eq!(event_functions().len(), 19);
    for function in event_functions() {
        assert!(!function.hooks.is_empty(), "{}", function.name);
        assert!(function.cost > 0, "{}", function.name);
        assert!(!function.about.is_empty(), "{}", function.name);
    }
}

#[test]
fn the_written_event_files_are_up_to_date() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (file, wanted) in [
        ("scripts/lua/types/event.d.luau", event_type_file()),
        (
            "docs/tools/event-script-functions.md",
            event_function_page(),
        ),
    ] {
        let written = fs::read_to_string(root.join(file)).unwrap();
        assert!(
            written.replace("\r\n", "\n") == wanted,
            "{file}: run `cargo run -p ro-script --example script_api_files`"
        );
    }
}
