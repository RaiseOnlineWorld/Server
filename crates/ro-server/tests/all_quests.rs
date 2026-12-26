//! All 727 quests of build 2026-12-04, one by one (Phase 5 Task 19), with the imported snapshot and the
//! committed scripts. Three questions, three tests:
//!
//! 1. **Does the server carry each quest from the accept to the reward, once?** ([`run`]) A player of the
//!    right nation, level and class takes it, does its tasks, turns it in, is paid exactly what the data
//!    says, comes back from a relog with everything, and cannot be paid again unless the data allows it.
//!    Quests nobody offers run too: test rows of `content.quest_offer_switch` let one NPC offer all of them.
//! 2. **Can a player really finish each quest that is offered?** ([`verdict`]) Its NPCs stand, its monsters
//!    spawn and its items have a source in the zones players can enter. A quest for which this does not hold
//!    fails the test, unless [`WAITING`] names it with the decision or task it waits for.
//! 3. **Is the table of all quests what the server's own data says?** ([`table`],
//!    `docs/phase-5/quest-coverage.md`)
//!
//! `ro-game` must not know `ro-script` (R-ARCH-5), so this stands in the crate that joins them.
//! `RO_TEST_DB_URL` is mandatory (heavy category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "all_quests/content.rs"]
mod content;
#[path = "all_quests/player.rs"]
mod player;
#[path = "all_quests/run.rs"]
mod run;
#[path = "all_quests/sources.rs"]
mod sources;
#[path = "all_quests/table.rs"]
mod table;
#[path = "all_quests/verdict.rs"]
mod verdict;

use std::collections::BTreeSet;
use std::sync::Arc;

use ro_server::quest_scripts::load_quest_scripts;
use ro_util::{ItemId, SystemClock};
use verdict::{CHRISTMAS, DUNGEONS, EVENT_NPC};

/// The build, its scripts and what its data holds. Client 17.0.0 has its own test: `all_quests_17.rs`.
const BUILD: content::Build = content::Build {
    name: "2026-12-04",
    scripts: "scripts/lua/quests",
    quests: QUESTS,
    deliveries: 33,
    migrations: None,
    serves_older_levels: true,
};
/// The quests of the build.
const QUESTS: usize = 727;

/// The offered quests nobody can finish yet, each with the decision or the task it waits for. That task removes
/// its lines; a quest that is not here must be possible.
const WAITING: [(&str, &str); 12] = [
    ("DorionQuest/85Quest/CollectingMaterialsI", DUNGEONS),
    ("DorionQuest/85Quest/DefeatingEliteMonstersI", DUNGEONS),
    ("DorionQuest/85Quest/DefeatingEliteMonstersII", DUNGEONS),
    ("Haddar/85Quest/Kesme/SweepingHellForces", DUNGEONS),
    ("Haddar/85Quest/Kesme/SweepingMythicalCreatures", DUNGEONS),
    ("Haggard/85Quest/Kesme/SweepingHellForces", DUNGEONS),
    ("Haggard/85Quest/Kesme/SweepingMythicalCreatures", DUNGEONS),
    ("DorionQuest/Ramazan/ChickenwithVegetables", EVENT_NPC),
    ("DorionQuest/Ramazan/MeatwithVegetables", EVENT_NPC),
    ("DorionQuest/Ramazan/SteamedBonito", EVENT_NPC),
    ("Sevenfold/AyazAtaLunaskar", CHRISTMAS),
    ("Sevenfold/AyazAtaProtean", CHRISTMAS),
];

/// The CI runs this test first, on its own, so that the template is built before the others start (K130).
#[tokio::test]
async fn the_snapshot_template_is_built() {
    let (_db, content) = content::official(&BUILD).await;
    assert_eq!(content.quests.len(), QUESTS);
}

/// K228 (4): asks for item 120110001, which does not exist. It can never be finished and stays off.
const NOT_POSSIBLE: &str = "DorionQuest/Toplama/Buy_a_weapon";

#[tokio::test]
async fn every_quest_pays_once_from_the_accept_to_a_relog() {
    let (_db, content) = content::with_every_quest_offered(&BUILD).await;
    let content = Arc::new(content);
    let folder = content::repository_root().join(BUILD.scripts);
    let scripts = load_quest_scripts(folder, Arc::clone(&content), Arc::new(SystemClock))
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    let (mut finished, mut refused) = (0, 0);
    let mut failures = Vec::new();
    for quest in content.quests.iter() {
        let result = if quest.key.as_str() == NOT_POSSIBLE {
            refused += 1;
            run::cannot_be_finished(&content, &scripts, quest).await
        } else {
            finished += 1;
            run::finish_once(&content, &scripts, quest).await
        };
        if let Err(problem) = result {
            failures.push(format!("{} {}: {problem}", quest.id.0, quest.key));
        }
    }
    assert!(
        failures.is_empty(),
        "{} quests:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!((finished, refused), (QUESTS - 1, 1), "every quest ran");
}

/// K298 (2): an item that a quest asks for and nothing else uses comes from gathering by a chance. In the nodes
/// of the build these are the herbs, shells and mushrooms of the collecting quests; the cooking materials, the
/// worm and the stone of the same nodes are ordinary items (`docs/data/quest-item-sources.md` section 3).
#[tokio::test]
async fn the_gathered_quest_items_are_the_herbs_of_the_collecting_quests() {
    let (_db, content) = content::official(&BUILD).await;
    let gathered: BTreeSet<ItemId> = content
        .gathering
        .all_nodes()
        .flat_map(|(_, node)| node.tools.iter())
        .flat_map(|entry| entry.drops.iter().filter_map(|drop| drop.item))
        .collect();
    let quest: BTreeSet<i32> = gathered
        .iter()
        .filter(|item| content.gathering.is_quest_item(**item))
        .map(|item| item.0)
        .collect();
    let herbs = [
        616_100_000,
        616_200_000,
        616_300_000,
        616_400_000,
        616_500_000,
        616_600_000,
        616_800_000,
        616_900_000,
        617_000_000,
    ];
    assert_eq!(quest, BTreeSet::from(herbs));
    // Potato, Tomato, Carrot, Meat, Worm, Stone.
    for item in [
        650_005_020,
        650_005_030,
        650_005_040,
        650_008_010,
        650_007_010,
        389_043_000,
    ] {
        assert!(gathered.contains(&ItemId(item)), "{item} is gathered");
        assert!(!content.gathering.is_quest_item(ItemId(item)), "{item}");
    }
}

/// An offered quest that nobody can finish fails here, and so does an entry of the list that waits for
/// nothing any more: the task that opens a zone removes its lines.
#[tokio::test]
async fn startable_quests_can_be_finished_in_a_served_zone() {
    let (_db, content) = content::official(&BUILD).await;
    let verdicts = verdict::all(&content, &WAITING);
    assert_eq!(verdicts.len(), QUESTS);
    let offered = verdicts.iter().filter(|v| v.is_offered);
    assert_eq!(
        offered.count(),
        516 - 33,
        "K230 (2) and K236 (2) switch the 33 sponsor quests off"
    );
    let unknown: Vec<String> = verdicts
        .iter()
        .filter(|v| v.state() == "not possible")
        .map(|v| format!("{} {}: {}", v.quest.0, v.key, v.obstacles.join("; ")))
        .collect();
    assert!(
        unknown.is_empty(),
        "offered, but nobody can finish them, and no decision says so:\n{}",
        unknown.join("\n")
    );
    let waiting: BTreeSet<&str> = verdicts
        .iter()
        .filter(|v| v.is_offered && !v.obstacles.is_empty())
        .map(|v| v.key.as_str())
        .collect();
    let named: BTreeSet<&str> = WAITING.iter().map(|(key, _)| *key).collect();
    assert_eq!(named.len(), WAITING.len(), "each quest once");
    let done: Vec<_> = named.difference(&waiting).collect();
    assert!(done.is_empty(), "these wait for nothing any more: {done:?}");
}

/// The Phase 5 Task 15a rule on its own: what an offered quest asks for can be had somewhere.
#[tokio::test]
async fn every_bring_item_of_a_startable_quest_has_a_source() {
    let (_db, content) = content::official(&BUILD).await;
    let sources = sources::Sources::of(&content);
    let mut asked = 0;
    let mut missing = BTreeSet::new();
    for quest in content.quests.iter() {
        // The accept of a delivery gives its item.
        if !content.quests.is_offered(quest.id) || quest.ends_at_other_npc {
            continue;
        }
        for task in quest.tasks.bring_tasks() {
            asked += 1;
            if !sources.has(task.item) {
                missing.insert(task.item.0);
            }
        }
    }
    assert!(asked >= 128, "vacuum guard: {asked}");
    // Liverwort and Snail Shell grow only in Darkness Cavern and the clan dungeon (Phase 7 Task 11).
    assert_eq!(missing, BTreeSet::from([616_400_000, 616_800_000]));
}

/// The committed table is the one the server's data gives. The present one is written beside the build, so
/// that a changed table is a copy.
#[tokio::test]
async fn the_table_of_all_quests_is_current() {
    let (_db, content) = content::official(&BUILD).await;
    let present = table::render(&content, &WAITING);
    assert_eq!(table::rows_of(&present), QUESTS, "vacuum guard");
    let committed = content::repository_root().join("docs/phase-5/quest-coverage.md");
    let text = std::fs::read_to_string(&committed)
        .unwrap_or_else(|error| panic!("{}: {error}", committed.display()))
        .replace("\r\n", "\n");
    if text != present {
        let new = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("quest-coverage.md");
        std::fs::write(&new, &present).unwrap();
        let line = text
            .lines()
            .zip(present.lines())
            .position(|(old, new)| old != new);
        panic!(
            "{} is not current, first in line {:?}: copy {} over it and read what changed",
            committed.display(),
            line.map(|line| line + 1),
            new.display()
        );
    }
}
