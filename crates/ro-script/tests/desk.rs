//! The scripts in use and their reload while instances run (Phase 5 Task 12b), with real files. That an
//! instance swaps between two ticks is tested in `crates/ro-game/tests/quest_accept/reload.rs`.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::fs;
use std::path::Path;

use common::{REST, clock, index, standard};
use ro_game::quest::script::{
    FollowedScripts, QuestAction, QuestHook, QuestScriptError, QuestScripts, ScriptAnswer,
};
use ro_script::{ScriptDesk, ScriptError, ScriptLimits, ScriptReport};
use tempfile::TempDir;

/// The folder with `Zone/B` and `Zone/C`, and quest `Zone/A` that says `text` when it is accepted.
fn folder(text: &str) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("special")).unwrap();
    fs::write(folder.path().join("rest.luau"), REST).unwrap();
    write_a(folder.path(), &saying(text));
    folder
}

fn saying(text: &str) -> String {
    format!("quest.define(\"Zone/A\", {{\naccepted = function(ctx) ctx:say(\"{text}\") end }})")
}

fn write_a(folder: &Path, text: &str) {
    fs::write(folder.join("special/a.luau"), text).unwrap();
}

fn desk(folder: &TempDir) -> ScriptDesk {
    let limits = ScriptLimits::default();
    ScriptDesk::load(folder.path().to_owned(), index(), limits, clock()).unwrap()
}

/// What quest `Zone/A` answers to an accept.
fn asked(scripts: &mut Box<dyn QuestScripts>) -> Result<ScriptAnswer, QuestScriptError> {
    scripts.begin_tick();
    scripts.call(QuestHook::Accepted, common::A, &common::context())
}

fn says(text: &str) -> Result<ScriptAnswer, QuestScriptError> {
    Ok(ScriptAnswer::Standard(vec![QuestAction::Say(
        text.to_owned(),
    )]))
}

/// What an instance does at the start of a tick: takes over what is newer. Whether there was something.
fn follow(instance: &mut FollowedScripts) -> bool {
    let Some(build) = instance.feed.newer() else {
        return false;
    };
    instance.scripts = build().unwrap();
    true
}

#[test]
fn a_reload_reaches_every_instance_once() {
    let folder = folder("one");
    let desk = desk(&folder);
    let mut instances = [desk.host().unwrap(), desk.host().unwrap()];
    for instance in &mut instances {
        assert!(!follow(instance), "nothing is newer than the boot's");
        assert_eq!(asked(&mut instance.scripts), says("one"));
    }
    write_a(folder.path(), &saying("two"));
    assert_eq!(
        asked(&mut instances[0].scripts),
        says("one"),
        "not reloaded"
    );
    let report = desk.reload().unwrap();
    assert_eq!(
        report,
        ScriptReport {
            version: 2,
            files: 2,
            quests: 3,
            special_quests: 1,
        }
    );
    assert_eq!(desk.report(), report);
    for instance in &mut instances {
        assert_eq!(asked(&mut instance.scripts), says("one"), "until its tick");
        assert!(follow(instance));
        assert_eq!(asked(&mut instance.scripts), says("two"));
        assert!(!follow(instance), "once");
    }
}

/// Nothing changes for a syntax error, an error while the file runs, a quest that is registered twice or
/// not at all, or a file that has no place there; the message names the file, and the line where one is.
#[test]
fn a_failed_reload_keeps_the_old_scripts_and_reports_the_line() {
    let folder = folder("one");
    let desk = desk(&folder);
    let mut instance = desk.host().unwrap();
    let broken = [
        (
            "quest.simple(\"Zone/A\")\nquest.simple(",
            "special/a.luau:2: ",
        ),
        ("local x = 1\n\nquest.simple(x)", "special/a.luau:3: "),
        (
            "quest.simple(\"Zone/A\")\nquest.simple(\"Zone/B\")",
            "rest.luau, special/a.luau",
        ),
        ("", "missing: Zone/A"),
    ];
    for (text, place) in broken {
        write_a(folder.path(), text);
        let error = desk.reload().unwrap_err().to_string();
        assert!(error.contains(place), "{error}");
        assert!(!follow(&mut instance), "{place}");
        assert_eq!(asked(&mut instance.scripts), says("one"));
        // An instance that starts now gets the old ones too.
        assert_eq!(asked(&mut desk.host().unwrap().scripts), says("one"));
        assert_eq!(desk.report().version, 1);
    }
    write_a(folder.path(), &saying("two"));
    fs::write(folder.path().join("notes.txt"), "").unwrap();
    assert!(matches!(
        desk.reload(),
        Err(ScriptError::BadFile { file, .. }) if file == "notes.txt"
    ));
    assert!(!follow(&mut instance));
    // Repaired, it works: the failures left nothing behind.
    fs::remove_file(folder.path().join("notes.txt")).unwrap();
    assert_eq!(desk.reload().unwrap().version, 2);
    assert!(follow(&mut instance));
    assert_eq!(asked(&mut instance.scripts), says("two"));
}

#[test]
fn an_instance_started_during_a_reload_ends_with_the_new_set() {
    let folder = folder("one");
    let desk = desk(&folder);
    // Its host is made from the old set; the reload ends before its first tick.
    let mut early = desk.host().unwrap();
    write_a(folder.path(), &saying("two"));
    desk.reload().unwrap();
    assert!(follow(&mut early));
    assert_eq!(asked(&mut early.scripts), says("two"));
    let mut late = desk.host().unwrap();
    assert!(!follow(&mut late));
    assert_eq!(asked(&mut late.scripts), says("two"));

    // Instances that start at any moment of ten reloads.
    let mut started = std::thread::scope(|scope| {
        let reloads = scope.spawn(|| {
            for number in 0..10 {
                write_a(folder.path(), &saying(&format!("text {number}")));
                desk.reload().unwrap();
            }
        });
        let mut started = Vec::new();
        while !reloads.is_finished() {
            started.push(desk.host().unwrap());
        }
        started
    });
    assert!(!started.is_empty(), "vacuum guard");
    for instance in &mut started {
        while follow(instance) {}
        assert_eq!(asked(&mut instance.scripts), says("text 9"));
    }
}

/// Two GMs reload at once: one after the other, both are answered, and what stands in the files at the end
/// is in use.
#[test]
fn two_reloads_at_once_run_one_after_the_other() {
    let folder = folder("one");
    let desk = desk(&folder);
    let mut instance = desk.host().unwrap();
    for round in 0..5_u64 {
        let text = format!("round {round}");
        write_a(folder.path(), &saying(&text));
        let mut versions = std::thread::scope(|scope| {
            let running = [(); 2].map(|()| scope.spawn(|| desk.reload().unwrap().version));
            running.map(|one| one.join().unwrap())
        });
        versions.sort_unstable();
        assert_eq!(versions, [2 + 2 * round, 3 + 2 * round]);
        while follow(&mut instance) {}
        assert_eq!(asked(&mut instance.scripts), says(&text));
    }
}

/// A reload also replaces a host that ran out of memory and refuses the quests with hooks.
#[test]
fn a_reload_brings_a_damaged_host_back() {
    let folder = folder("one");
    write_a(
        folder.path(),
        "quest.define(\"Zone/A\", { accepted = function(ctx)\nlocal t = {}\nfor i = 1, 9000 do t[i] = string.rep(\"x\", 4000) .. i end\nend })",
    );
    let desk = desk(&folder);
    let mut instance = desk.host().unwrap();
    assert_eq!(asked(&mut instance.scripts), Err(QuestScriptError::Failed));
    write_a(folder.path(), "quest.simple(\"Zone/A\")");
    desk.reload().unwrap();
    assert!(follow(&mut instance));
    assert_eq!(asked(&mut instance.scripts), standard());
}
