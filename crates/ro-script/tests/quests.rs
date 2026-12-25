//! The quest API through the trait the instance calls.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::fs;
use std::path::Path;

use common::{A, B, SCROLL, SWORD, call, context, host, standard, with_hook};
use ro_content::quest::TaskIndex;
use ro_game::quest::script::{
    QuestAction, QuestHook, QuestScriptError, QuestScripts, ScriptAnswer,
};
use ro_script::api::{function_page, functions, type_file};
use ro_util::QuestId;

fn actions(actions: Vec<QuestAction>) -> Result<ScriptAnswer, QuestScriptError> {
    Ok(ScriptAnswer::Standard(actions))
}

#[test]
fn a_plain_quest_hands_over_to_the_data_at_accept_and_turn_in() {
    let mut scripts = host("quest.simple(\"Zone/A\")");
    for hook in [QuestHook::Accepted, QuestHook::TurnedIn] {
        assert!(scripts.handles(A, hook));
        assert_eq!(call(&mut scripts, hook), standard());
    }
    assert_eq!(
        scripts.call(QuestHook::Accepted, QuestId(99), &context()),
        Err(QuestScriptError::Missing)
    );
}

#[test]
fn the_entry_really_runs() {
    // The key is not in the text as a call: only running the file reaches the entry.
    let mut scripts = host(
        r#"
        local entries = { "Zone/A" }
        for _, key in ipairs(entries) do quest.simple(key) end
        "#,
    );
    assert_eq!(call(&mut scripts, QuestHook::Accepted), standard());
}

#[test]
fn a_plain_quest_never_enters_the_vm_on_a_kill() {
    let scripts = host("quest.simple(\"Zone/A\")");
    for hook in [
        QuestHook::CanAccept,
        QuestHook::Killed,
        QuestHook::CanTurnIn,
    ] {
        assert!(!scripts.handles(A, hook));
    }
    assert!(scripts.needs(A).is_none());
}

#[test]
fn a_quest_with_hooks_is_handled_where_it_has_one() {
    let scripts = host(
        "quest.define(\"Zone/A\", { needs = { items = { 120110041 }, quests = { \"Zone/B\" } },\n\
         killed = function() end })",
    );
    assert!(scripts.handles(A, QuestHook::Killed));
    assert!(!scripts.handles(A, QuestHook::CanAccept));
    assert!(!scripts.handles(B, QuestHook::Killed));
    let needs = scripts.needs(A).unwrap();
    assert_eq!(
        (&needs.items[..], &needs.quests[..]),
        (&[SWORD][..], &[B][..])
    );
}

#[test]
fn a_script_reads_the_player() {
    let mut scripts = with_hook(
        "accepted",
        r#"
        assert(ctx:level() == 75)
        assert(ctx:class() == Class.Archmage and Class.Archmage == 110)
        assert(ctx:nation() == Nation.Elmorad and Nation.Karus == 1)
        assert(ctx:has_item(910352000) and ctx:has_item(910352000, 3))
        assert(not ctx:has_item(910352000, 4))
        assert(ctx:quest_state("Zone/A") == "none" and ctx:quest_state("Zone/B") == "completed")
        assert(ctx:progress(0) == 7 and ctx:progress(1) == 0)
        ctx:say("read")
        "#,
    );
    assert_eq!(
        call(&mut scripts, QuestHook::Accepted),
        actions(vec![QuestAction::Say("read".to_owned())])
    );
}

#[test]
fn requests_come_back_in_their_order() {
    let mut scripts = host(
        r#"
        quest.define("Zone/A", {
            accepted = function(ctx)
                ctx:give_item(910352000)
                ctx:take_item(120110041, 2)
                ctx:add_progress(1, 5)
                ctx:say("Çok iyi")
            end,
            can_turn_in = function(ctx) ctx:waive_task(1) end,
        })
        "#,
    );
    assert_eq!(
        call(&mut scripts, QuestHook::Accepted),
        actions(vec![
            QuestAction::GiveItem {
                item: SCROLL,
                count: 1
            },
            QuestAction::TakeItem {
                item: SWORD,
                count: 2
            },
            QuestAction::AddProgress {
                task: TaskIndex(1),
                amount: 5
            },
            QuestAction::Say("Çok iyi".to_owned()),
        ])
    );
    assert_eq!(
        call(&mut scripts, QuestHook::CanTurnIn),
        actions(vec![QuestAction::WaiveTask { task: TaskIndex(1) }])
    );
}

#[test]
fn a_check_can_refuse_and_the_first_text_counts() {
    for (name, hook) in [
        ("can_accept", QuestHook::CanAccept),
        ("can_turn_in", QuestHook::CanTurnIn),
    ] {
        let mut scripts = with_hook(name, "ctx:refuse(\"first\") ctx:refuse(\"second\")");
        assert_eq!(
            call(&mut scripts, hook),
            Ok(ScriptAnswer::Refuse("first".to_owned()))
        );
    }
}

#[test]
fn wrong_calls_are_script_errors() {
    for body in [
        "ctx.level()",
        "ctx:level(1)",
        "ctx:has_item()",
        "ctx:has_item(\"910352000\")",
        "ctx:has_item(910352000, 0)",
        "ctx:has_item(910352000, 1.5)",
        "ctx:has_item(0 / 0)",
        "ctx:has_item(1e300)",
        // Not in the context, so neither in the data nor declared.
        "ctx:has_item(120110041)",
        "ctx:quest_state(\"Zone/C\")",
        "ctx:quest_state(\"Zone/X\")",
        "ctx:progress(2)",
        "ctx:progress(-1)",
        "ctx:give_item(5)",
        "ctx:give_item(910352000, 10000)",
        "ctx:take_item(910352000, -1)",
        "ctx:add_progress(0)",
        "ctx:add_progress(0, 10001)",
        "ctx:say(\"\")",
        "ctx:say(\"a\\nb\")",
        "ctx:say(\"\\255\")",
        "ctx:say(string.rep(\"x\", 201))",
        "ctx:refuse(\"wrong hook\")",
        "ctx:waive_task(0)",
        "ctx:unknown()",
        "quest.simple(\"Zone/A\")",
        "for i = 1, 9 do ctx:say(\"x\") end",
        "for i = 1, 1001 do ctx:level() end",
    ] {
        let mut scripts = with_hook("accepted", body);
        assert_eq!(
            call(&mut scripts, QuestHook::Accepted),
            Err(QuestScriptError::Failed),
            "{body}"
        );
    }
    let mut scripts = with_hook("accepted", "for i = 1, 8 do ctx:say(\"x\") end");
    let Ok(ScriptAnswer::Standard(eight)) = call(&mut scripts, QuestHook::Accepted) else {
        panic!("eight requests are allowed");
    };
    assert_eq!(eight.len(), 8);
}

#[test]
fn a_task_the_quest_does_not_have_cannot_be_waived() {
    let mut scripts = with_hook("can_turn_in", "ctx:waive_task(2)");
    assert_eq!(
        call(&mut scripts, QuestHook::CanTurnIn),
        Err(QuestScriptError::Failed)
    );
}

#[test]
fn a_script_error_refuses_only_its_quest() {
    let mut scripts = with_hook("accepted", "error(\"broken\")");
    assert_eq!(
        call(&mut scripts, QuestHook::Accepted),
        Err(QuestScriptError::Failed)
    );
    assert_eq!(scripts.call(QuestHook::Accepted, B, &context()), standard());
    assert_eq!(scripts.call(QuestHook::TurnedIn, A, &context()), standard());
}

#[test]
fn a_ctx_function_works_only_in_its_hooks() {
    assert_eq!(functions().len(), 12, "vacuum guard");
    for function in functions() {
        assert!(!function.hooks.is_empty(), "{}", function.name);
        assert!(function.cost > 0, "{}", function.name);
    }
    let mut scripts = with_hook("can_accept", "ctx:say(\"no\")");
    assert_eq!(
        call(&mut scripts, QuestHook::CanAccept),
        Err(QuestScriptError::Failed)
    );
}

#[test]
fn the_written_api_files_are_up_to_date() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (file, wanted) in [
        ("scripts/lua/types/quest.d.luau", type_file()),
        ("docs/tools/script-functions.md", function_page()),
    ] {
        let written = fs::read_to_string(root.join(file)).unwrap();
        assert!(
            written.replace("\r\n", "\n") == wanted,
            "{file}: run `cargo run -p ro-script --example script_api_files`"
        );
    }
}
