//! Loading: a set is complete and correct, or there is none.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::fs;
use std::sync::Arc;

use common::{REST, call, clock, compile, index, standard};
use ro_game::quest::script::{QuestAction, QuestHook, ScriptAnswer};
use ro_script::{LuaScripts, ScriptError, ScriptLimits, ScriptSet, ScriptSources};

fn set_of(files: &[(&str, &str)]) -> Result<Arc<ScriptSet>, ScriptError> {
    let sources = ScriptSources::from_texts(files.iter().copied());
    ScriptSet::compile(&sources, index(), ScriptLimits::default(), clock())
}

#[test]
fn a_broken_file_keeps_the_old_set() {
    let old = compile("quest.simple(\"Zone/A\")").unwrap();
    let mut running = LuaScripts::new(Arc::clone(&old), clock()).unwrap();
    match compile("quest.simple(\"Zone/A\")\nquest.simple(") {
        Err(ScriptError::Compile { at, message }) => {
            assert_eq!(at.to_string(), "special/a.luau:2");
            assert!(message.contains("<eof>"), "{message}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(call(&mut running, QuestHook::Accepted), standard());

    let new =
        compile("quest.define(\"Zone/A\", { accepted = function(ctx) ctx:say(\"new\") end })")
            .unwrap();
    let mut running = LuaScripts::new(new, clock()).unwrap();
    assert_eq!(
        call(&mut running, QuestHook::Accepted),
        Ok(ScriptAnswer::Standard(vec![QuestAction::Say(
            "new".to_owned()
        )]))
    );
}

#[test]
fn a_runtime_error_at_load_names_file_and_line() {
    match compile("local x = 1\nquest.simple(x)") {
        Err(ScriptError::Runtime { at, message }) => {
            assert_eq!(at.to_string(), "special/a.luau:2");
            assert_eq!(
                message,
                "simple: argument key must be a quest key of 1 to 200 characters"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_catalog_quest_is_registered_once() {
    let set = compile("quest.simple(\"Zone/A\")").unwrap();
    assert_eq!((set.quests(), set.special_quests()), (3, 0));

    let Err(ScriptError::Registrations(problems)) =
        set_of(&[("a.luau", "quest.simple(\"Zone/a\")"), ("b.luau", REST)])
    else {
        panic!("a wrong key was accepted");
    };
    assert_eq!(problems.missing, ["Zone/A"]);
    assert_eq!(
        problems.unknown,
        [("Zone/a".to_owned(), "a.luau".to_owned())]
    );
    assert!(problems.duplicate.is_empty());
}

#[test]
fn a_duplicate_registration_names_both_files() {
    let Err(ScriptError::Registrations(problems)) = set_of(&[
        ("a.luau", "quest.simple(\"Zone/A\")"),
        ("b.luau", REST),
        (
            "special/c.luau",
            "quest.define(\"Zone/A\", { killed = function() end })",
        ),
    ]) else {
        panic!("a double registration was accepted");
    };
    assert_eq!(
        problems.duplicate,
        [(
            "Zone/A".to_owned(),
            vec!["a.luau".to_owned(), "special/c.luau".to_owned()]
        )]
    );
}

#[test]
fn a_wrong_definition_stops_the_load() {
    for (definition, problem) in [
        ("{}", "has no hook; use quest.simple"),
        (
            "{ acepted = function() end }",
            "there is no field \"acepted\"",
        ),
        ("{ accepted = 1 }", "accepted must be a function"),
        (
            "{ needs = 1, killed = function() end }",
            "needs must be a table",
        ),
        (
            "{ needs = { item = {} }, killed = function() end }",
            "needs has no field \"item\"",
        ),
        (
            "{ needs = { items = { 1.5 } }, killed = function() end }",
            "needs.items is not a plain list of valid entries",
        ),
        (
            "{ needs = { items = { a = 1 } }, killed = function() end }",
            "needs.items is not a plain list of valid entries",
        ),
    ] {
        match compile(&format!("quest.define(\"Zone/A\", {definition})")) {
            Err(ScriptError::Runtime { message, .. }) => {
                assert_eq!(message, format!("quest.define \"Zone/A\": {problem}"));
            }
            other => panic!("{definition}: {other:?}"),
        }
    }
}

#[test]
fn needs_must_exist_in_the_catalog() {
    for (needs, what) in [
        ("items = { 5 }", "item 5"),
        ("quests = { \"Zone/X\" }", "quest Zone/X"),
    ] {
        let text = format!(
            "quest.define(\"Zone/A\", {{ needs = {{ {needs} }}, killed = function() end }})"
        );
        assert_eq!(
            compile(&text).unwrap_err(),
            ScriptError::Needs {
                file: "special/a.luau".to_owned(),
                key: "Zone/A".to_owned(),
                what: what.to_owned(),
            }
        );
    }
}

#[test]
fn a_file_that_works_too_much_at_its_top_is_refused() {
    let text = "for i = 1, 6000 do end quest.simple(\"Zone/A\")";
    assert!(matches!(
        compile(text),
        Err(ScriptError::BadFile { file, .. }) if file == "special/a.luau"
    ));
}

#[test]
fn the_folder_is_read_with_its_sub_folders() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path();
    fs::create_dir_all(path.join("special/deep")).unwrap();
    fs::write(path.join(".gitkeep"), "").unwrap();
    fs::write(path.join("rest.luau"), REST).unwrap();
    fs::write(
        path.join("special/deep/a.luau"),
        "quest.simple(\"Zone/A\") error(\"here\")",
    )
    .unwrap();
    let sources = ScriptSources::read(path).unwrap();
    assert_eq!(sources.len(), 2);
    match ScriptSet::compile(&sources, index(), ScriptLimits::default(), clock()) {
        Err(ScriptError::Runtime { at, message }) => {
            assert_eq!(at.to_string(), "special/deep/a.luau:1");
            assert_eq!(message, "here");
        }
        other => panic!("{other:?}"),
    }

    fs::write(path.join("old.lua"), "").unwrap();
    assert!(matches!(
        ScriptSources::read(path),
        Err(ScriptError::BadFile { file, .. }) if file == "old.lua"
    ));
    assert!(ScriptSources::read(&path.join("missing")).is_err());
}
