//! What a script can reach.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{B, call, compile, host, standard, with_hook};
use ro_game::quest::script::{QuestAction, QuestHook, QuestScripts, ScriptAnswer};
use ro_script::ScriptError;

/// The message of the error that stops the load of `text`.
fn load_error(text: &str) -> String {
    match compile(text) {
        Err(ScriptError::Runtime { message, .. }) => message,
        other => panic!("{text}: {other:?}"),
    }
}

#[test]
fn io_os_require_and_loadstring_are_absent() {
    let names = [
        "io",
        "os",
        "require",
        "loadstring",
        "load",
        "dofile",
        "package",
        "debug",
        "print",
        "collectgarbage",
        "gcinfo",
        "getfenv",
        "setfenv",
        "getmetatable",
        "setmetatable",
        "rawget",
        "rawset",
        "rawequal",
        "rawlen",
        "newproxy",
        "pcall",
        "xpcall",
        "coroutine",
        "buffer",
        "utf8",
        "bit32",
        "vector",
        "_G",
        "_VERSION",
        "world",
        "event",
        "ctx",
    ];
    for name in names {
        assert_eq!(
            load_error(&format!("local x = {name}")),
            format!("the script environment has no {name}")
        );
    }
}

#[test]
fn slow_and_random_library_functions_are_absent() {
    for (library, name) in [
        ("string", "find"),
        ("string", "match"),
        ("string", "gmatch"),
        ("string", "gsub"),
        ("string", "split"),
        ("string", "pack"),
        ("table", "create"),
        ("table", "move"),
        ("table", "foreach"),
        ("math", "random"),
        ("math", "randomseed"),
        ("math", "noise"),
    ] {
        // The library tables answer nil for what they lost.
        let text = format!("assert({library}.{name} == nil, \"present\") quest.simple(\"Zone/A\")");
        assert!(compile(&text).is_ok(), "{library}.{name}");
    }
    assert!(load_error("(\"x\"):find(\"x\")").contains("find"));
}

#[test]
fn the_kept_library_works() {
    let text = r##"
        assert(math.floor(2.7) == 2 and math.clamp(9, 1, 5) == 5)
        assert(("ab"):rep(3) == "ababab" and string.format("%d", 7) == "7")
        local t = { 3, 1, 2 }
        table.sort(t)
        assert(table.concat(t, ",") == "1,2,3" and table.find(t, 2) == 2)
        table.sort(t, function(a, b) return a > b end)
        assert(select("#", table.unpack(t)) == 3 and t[1] == 3)
        for i, v in ipairs(t) do assert(v == 4 - i) end
        for k, v in pairs({ a = 1 }) do assert(k == "a" and v == 1) end
        quest.simple("Zone/A")
    "##;
    compile(text).unwrap();
}

#[test]
fn nothing_the_scripts_share_can_be_changed() {
    for text in [
        "x = 1",
        "quest.simple = nil",
        "quest = nil",
        "math.floor = nil",
        "string.rep = nil",
        "Nation.Karus = 9",
        "function string.new() end",
    ] {
        assert!(load_error(text).contains("readonly"), "{text}");
    }
    assert_eq!(load_error("local x = Class.Wizard"), "Class has no Wizard");
    assert_eq!(load_error("quest.complete()"), "quest has no complete");
}

#[test]
fn globals_of_one_call_are_not_seen_by_the_next() {
    // File-level locals, upvalues of the hooks and `ctx` are the only places left to keep something.
    let mut scripts = host(
        r#"
        local calls, seen = 0, {}
        quest.define("Zone/A", {
            accepted = function(ctx)
                calls += 1
                seen[#seen + 1] = ctx:level()
                ctx:say(calls .. " " .. #seen)
            end,
        })
        "#,
    );
    for _ in 0..3 {
        assert_eq!(
            call(&mut scripts, QuestHook::Accepted),
            Ok(ScriptAnswer::Standard(vec![QuestAction::Say(
                "1 1".to_owned()
            )]))
        );
    }
    let mut scripts = with_hook("accepted", "ctx.kept = 1");
    assert!(call(&mut scripts, QuestHook::Accepted).is_err());
}

#[test]
fn requests_of_a_failed_call_do_not_reach_the_next() {
    let mut scripts = host(
        r#"
        quest.define("Zone/A", {
            accepted = function(ctx) ctx:say("lost") error("no") end,
            turned_in = function(ctx) ctx:say("kept") end,
        })
        "#,
    );
    assert!(call(&mut scripts, QuestHook::Accepted).is_err());
    assert_eq!(
        call(&mut scripts, QuestHook::TurnedIn),
        Ok(ScriptAnswer::Standard(vec![QuestAction::Say(
            "kept".to_owned()
        )]))
    );
    assert_eq!(
        scripts.call(QuestHook::Accepted, B, &common::context()),
        standard()
    );
}
