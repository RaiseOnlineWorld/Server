//! Every committed script file, with the server's own compiler and host (Phase 5 Task 12b): each of the 727
//! quests of build 2026-12-04, and of the 853 of build 2026-12-17 in its own folder, is registered once, and
//! its line hands an accept and a turn-in over. That the keys are those of the real catalog is tested with the
//! imported snapshot (`crates/ro-server/tests/quest_scripts_real.rs`); here the keys come from the files, so
//! this test needs no database.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use common::clock;
use ro_content::{Nation, PlayerClass};
use ro_game::quest::script::{QuestContext, QuestHook, ScriptAnswer, ScriptQuestState};
use ro_script::{QuestIndex, ScriptDesk, ScriptLimits};
use ro_util::{ItemId, QuestId, QuestKey};

/// The script folder of each client build and its number of quests.
const BUILDS: [(&str, usize); 2] = [("quests", 727), ("quests-2026-12-17", 853)];

fn folder(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts/lua")
        .join(name)
}

/// The text of every script file below `folder`.
fn texts(folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            texts(&path, found);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "luau")
        {
            found.push(fs::read_to_string(path).unwrap());
        }
    }
}

/// The keys the lines of the files name.
fn keys(folder: &Path) -> BTreeSet<String> {
    let mut files = Vec::new();
    texts(folder, &mut files);
    let entry = |line: &str| {
        let call = line
            .strip_prefix("quest.simple(\"")
            .or_else(|| line.strip_prefix("quest.define(\""))?;
        Some(call.split_once('"')?.0.to_owned())
    };
    files
        .iter()
        .flat_map(|text| text.lines())
        .filter_map(entry)
        .collect()
}

#[test]
fn every_quest_of_each_build_is_registered_once_and_hands_over() {
    for (name, count) in BUILDS {
        registered_once_and_handed_over(&folder(name), count);
    }
}

fn registered_once_and_handed_over(folder: &Path, count: usize) {
    let keys = keys(folder);
    assert_eq!(keys.len(), count, "vacuum guard: the keys in {folder:?}");
    let quests: Vec<(QuestKey, QuestId)> = keys
        .iter()
        .zip(1..)
        .map(|(key, id)| {
            let name = key.rsplit('/').next().unwrap();
            let path = format!("/Game/MMO/Quests/{key}.{name}");
            (QuestKey::from_asset_path(&path).unwrap(), QuestId(id))
        })
        .collect();
    let index = QuestIndex::new(quests.clone(), [] as [ItemId; 0]).unwrap();
    // The load refuses a missing, an unknown and a second registration, and a file that works too much.
    let desk = ScriptDesk::load(folder.to_owned(), index, ScriptLimits::default(), clock())
        .unwrap_or_else(|error| panic!("{error}"));
    let report = desk.report();
    assert_eq!(report.quests, count);

    let mut host = desk.host().unwrap().scripts;
    let mut plain = 0;
    for (key, quest) in quests {
        let context = QuestContext {
            level: 85,
            class: PlayerClass::Warlord,
            nation: Nation::Karus,
            items: Vec::new(),
            quests: vec![(quest, ScriptQuestState::None)],
            tasks: 1,
            progress: Vec::new(),
        };
        if host.handles(quest, QuestHook::CanAccept) || host.needs(quest).is_some() {
            // Its own test proves what it does; none exists in this build.
            continue;
        }
        plain += 1;
        for hook in [QuestHook::Accepted, QuestHook::TurnedIn] {
            host.begin_tick();
            assert_eq!(
                host.call(hook, quest, &context),
                Ok(ScriptAnswer::Standard(Vec::new())),
                "{key}"
            );
        }
    }
    assert!(
        plain >= count - report.special_quests,
        "vacuum guard: {plain}"
    );
}

/// The committed files again while an instance runs: the reload of the real folder succeeds and is taken.
#[test]
fn the_committed_files_can_be_reloaded() {
    let (name, count) = BUILDS[0];
    let folder = folder(name);
    let quests = keys(&folder).into_iter().zip(1..).map(|(key, id)| {
        let name = key.rsplit('/').next().unwrap().to_owned();
        let path = format!("/Game/MMO/Quests/{key}.{name}");
        (QuestKey::from_asset_path(&path).unwrap(), QuestId(id))
    });
    let index = QuestIndex::new(quests, [] as [ItemId; 0]).unwrap();
    let desk = ScriptDesk::load(folder, index, ScriptLimits::default(), clock()).unwrap();
    let mut instance = desk.host().unwrap();
    assert!(instance.feed.newer().is_none());
    let report = desk.reload().unwrap();
    assert_eq!((report.version, report.quests), (2, count));
    let build = instance.feed.newer().unwrap();
    assert!(build().is_some());
}
