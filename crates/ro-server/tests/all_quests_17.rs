//! All 853 quests of client build 2026-12-17 (17.0.0), one by one (Phase 5 Task 19), with the imported snapshot of
//! that build, the migrations of `migrations/content` (9004 of its lists since the build switch, K335) and its script folder
//! `scripts/lua/quests-2026-12-17`. The same three questions as `all_quests.rs` asks of build 2026-12-04, with the
//! same modules:
//!
//! 1. **Does the server carry each quest from the accept to the reward, once?** ([`run`])
//! 2. **Can a player really finish each quest that is offered?** ([`verdict`], with this build's [`WAITING`])
//! 3. **Is the coverage table what the server's own data says?** `docs/phase-5/quest-coverage-17.csv` is written by
//!    `tools/quest-scripts/coverage.py` from the snapshot's files, without a database; this test refuses every row
//!    whose zone, state or script the server's content says otherwise, so the two readings check each other.
//!
//! `RO_TEST_DB_URL` is mandatory (heavy category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]
#![allow(
    dead_code,
    reason = "the modules are shared with all_quests.rs; the table of build 2026-12-04 uses some of their items"
)]

#[path = "all_quests/content.rs"]
mod content;
#[path = "all_quests/player.rs"]
mod player;
#[path = "all_quests/run.rs"]
mod run;
#[path = "all_quests/sources.rs"]
mod sources;
#[path = "all_quests/verdict.rs"]
mod verdict;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ro_content::Content;
use ro_content::quest::QuestZone;
use ro_server::quest_scripts::load_quest_scripts;
use ro_util::{NpcId, SystemClock, ZoneId};
use verdict::{CHRISTMAS, DUNGEONS, EVENT_NPC, NEW_YEAR};

const BUILD: content::Build = content::Build {
    name: "2026-12-17",
    scripts: "scripts/lua/quests-2026-12-17",
    quests: QUESTS,
    deliveries: 33,
    // K272 (2), K335: 9004 of the 17.0.0 lists stands in migrations/content since the build switch.
    migrations: None,
    serves_older_levels: false,
};
/// The quests of the build's packages.
const QUESTS: usize = 853;
/// Offered: 405 of the 853 have no active start registration in `QUEST_MANAGER` of 2026-12-17 (307 only disabled
/// ones, among them the old lines of Lunaskar and Protean and all 34 of Narun Tower; 98 none at all). Our decisions
/// (`quest_decisions.rs`) switch 33 off: the sponsor quests (K230 (2), K236 (2)). The ten New Year quests of Dorion
/// and the 34 of Narun Tower follow the build (K342 (1)): the first offered, the second not.
const OFFERED: usize = QUESTS - (307 + 98) - 33;
/// The quests of Narun Tower, none offered by this build (K342 (1); K271 had switched them on).
const NARUN_TOWER_QUESTS: usize = 34;
const NARUN_TOWER: i32 = 19_000;
/// The coverage table written by `tools/quest-scripts/coverage.py`.
const TABLE: &str = "docs/phase-5/quest-coverage-17.csv";
/// Its columns.
const COLUMNS: &str = "quest,zone,state,reason,script,kind";

/// K228 (4): asks for item 120110001, which does not exist in 2026-12-17 either. It can never be finished and stays
/// off (it has no registration at all).
const NOT_POSSIBLE: &str = "DorionQuest/Toplama/Buy_a_weapon";

/// The offered quests nobody can finish yet, each with the decision or the task it waits for: the twelve of build
/// 2026-12-04 and the ten New Year quests, offered since K342 (1). The task that opens a zone removes its lines; a
/// quest that is not here must be possible.
const WAITING: [(&str, &str); 22] = [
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
    ("DorionQuest/Chat/Xmass/Dino", NEW_YEAR),
    ("DorionQuest/Chat/Xmass/HPIncreaseScroll", NEW_YEAR),
    (
        "DorionQuest/Chat/Xmass/PhysicalDefenseIncreaseScroll",
        NEW_YEAR,
    ),
    ("DorionQuest/Chat/Xmass/Puppy", NEW_YEAR),
    ("DorionQuest/Chat/Xmass/SnowmanHead", NEW_YEAR),
    ("DorionQuest/Chat/Xmass/XmasCostumBox", NEW_YEAR),
    ("DorionQuest/Chat/Xmass/XmasCostumBoxHelmet", NEW_YEAR),
    ("DorionQuest/Chat/Xmass/XmasHat", NEW_YEAR),
    ("DorionQuest/Chat/Xmass/XmasHealPotion", NEW_YEAR),
    ("DorionQuest/Chat/Xmass/XmasManaPotion", NEW_YEAR),
];

/// Hexcaller, new in this build: the monster of the two new quests `RepeatableIT` (content 0173 of the build).
const HEXCALLER: NpcId = NpcId(70_037);

/// The CI runs this test first, on its own, so that the template is built before the others start (K130).
#[tokio::test]
async fn the_snapshot_template_is_built() {
    let (_db, content) = content::official(&BUILD).await;
    assert_eq!(content.quests.len(), QUESTS);
}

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

/// An offered quest that nobody can finish fails here, and so does an entry of the list that waits for nothing
/// any more.
#[tokio::test]
async fn startable_quests_can_be_finished_in_a_served_zone() {
    let (_db, content) = content::official(&BUILD).await;
    let verdicts = verdict::all(&content, &WAITING);
    assert_eq!(verdicts.len(), QUESTS);
    let offered = verdicts.iter().filter(|v| v.is_offered).count();
    assert_eq!(
        offered, OFFERED,
        "QUEST_MANAGER of 2026-12-17 and our decisions"
    );
    let tower = verdicts.iter().filter(|v| {
        matches!(content.quests.zone_of(v.quest), QuestZone::Zone(base) if base.0 == NARUN_TOWER)
    });
    let tower: Vec<_> = tower.map(|v| (v.is_offered, v.state())).collect();
    assert_eq!(
        tower,
        vec![(false, "not offered"); NARUN_TOWER_QUESTS],
        "K342 (1)"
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

/// Phase 7 Task 6 (P9-247): while the New Year event `christmas` runs, the group it adds (`L_Dorion/christmas`,
/// the Snowmen and the Chestmunch of content 0542) stands, and every quest of Ayaz Ata 62019 that waits for the
/// event can be finished. Ayaz Ata himself is the level's NPC and stands without the event (K308 (3)), so the
/// plan's `santa_stands_only_during_the_event` has nothing to prove: the waiting list's other check
/// (`startable_quests_can_be_finished_in_a_served_zone`) shows the quests wait without the event.
#[tokio::test]
async fn christmas_quests_can_be_finished() {
    let (_db, content) = content::official(&BUILD).await;
    let open = sources::Open::with_events(&content, &["christmas"]);
    let verdicts = verdict::all_in(&content, &WAITING, &open);
    let new_year: Vec<&verdict::Verdict> = verdicts
        .iter()
        .filter(|v| v.waits == Some(NEW_YEAR))
        .collect();
    // vacuum guard: the ten quests of Ayaz Ata 62019 (K308 (3)), each offered (K342 (1))
    assert_eq!(new_year.len(), 10, "{new_year:?}");
    assert!(new_year.iter().all(|v| v.is_offered), "{new_year:?}");
    let blocked: Vec<String> = new_year
        .iter()
        .filter(|v| !v.obstacles.is_empty())
        .map(|v| format!("{} {}: {}", v.quest.0, v.key, v.obstacles.join("; ")))
        .collect();
    assert!(
        blocked.is_empty(),
        "the New Year event runs, and still nobody can finish them:\n{}",
        blocked.join("\n")
    );
}

/// What an offered quest asks for can be had somewhere (Phase 5 Task 15a), with the drop lists of this build.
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
    // 118 bring tasks of offered quests (coverage.py); fewer than in 2026-12-04, whose old lines were offered, and
    // fewer than before K342 (1): Narun Tower's quests are not offered, the New Year's are. A slot without a chance
    // would be no source here (`DropSlotDef::can_fire`), so a lost one would show in `missing`.
    assert!(asked >= 118, "vacuum guard: {asked}");
    // Liverwort and Snail Shell grow only in Darkness Cavern and the clan dungeon (Phase 7 Task 11); the New Year's
    // 650005200 comes from the Snowmen, which stand only while their event runs (K342 (1), content 0542).
    assert_eq!(
        missing,
        BTreeSet::from([616_400_000, 616_800_000, 650_005_200])
    );
}

/// Hexcaller has the row of content 0175 and spawns in both renewed castle maps, so its quests can be finished.
#[tokio::test]
async fn the_new_monster_of_the_build_fights_and_spawns() {
    let (_db, content) = content::official(&BUILD).await;
    let stat = content.npc_stats.get(HEXCALLER).expect("content 0175");
    assert!(stat.is_combat_ready());
    let values = (
        stat.level.unwrap().value,
        stat.maximum_health.unwrap().value,
        stat.damage.unwrap().value,
        stat.defense.unwrap().value,
    );
    // The recording of 2026-12-26 (content 9009, K238): level 70 and 45000 HP observed, the attack 933 solved from
    // its hits; the defence, which no recording measured well enough (one sighting), is the K400 fit's (content 9010:
    // 624 over K244 (3)'s 542; data/official-values/calibrated-values.csv)
    assert_eq!(values, (70, 45_000, 933, 624));
    let open = sources::Open::of(&content);
    let zones = open.monsters.get(&HEXCALLER).cloned().unwrap_or_default();
    assert_eq!(zones, BTreeSet::from([ZoneId(3000), ZoneId(4000)]));
}

/// The zone column of a quest, as `coverage.py` writes it.
fn zone_of(content: &Content, quest: ro_util::QuestId) -> String {
    match content.quests.zone_of(quest) {
        QuestZone::Wheel => "wheel".to_owned(),
        QuestZone::Unregistered => "-".to_owned(),
        QuestZone::Zone(base) => base.0.to_string(),
    }
}

/// The cells of one line of the table: comma separated, a cell with a comma or a quote in double quotes.
fn cells(line: &str) -> Vec<String> {
    let (mut out, mut cell, mut quoted, mut chars) =
        (Vec::new(), String::new(), false, line.chars().peekable());
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => out.push(std::mem::take(&mut cell)),
            _ => cell.push(c),
        }
    }
    out.push(cell);
    out
}

#[test]
fn a_cell_with_a_comma_or_a_quote_is_read_whole() {
    assert_eq!(
        cells(r#"a,"b, c",,"d ""e""""#),
        ["a", "b, c", "", r#"d "e""#]
    );
}

/// Both readings of the build agree on every quest: its zone and its state, and its script stands where the table
/// says, with the kind it says.
#[tokio::test]
async fn the_coverage_table_is_what_the_server_says() {
    let (_db, content) = content::official(&BUILD).await;
    let root = content::repository_root();
    let text = std::fs::read_to_string(root.join(TABLE))
        .unwrap_or_else(|error| panic!("{TABLE}: {error}"))
        .replace("\r\n", "\n");
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some(COLUMNS));
    let rows: BTreeMap<String, Vec<String>> = lines
        .map(|line| {
            let row = cells(line);
            assert_eq!(row.len(), 6, "{line}");
            (row[0].clone(), row)
        })
        .collect();
    assert_eq!(rows.len(), QUESTS, "vacuum guard: each quest once");
    let mut differences = Vec::new();
    let mut states = BTreeMap::new();
    for verdict in verdict::all(&content, &WAITING) {
        let Some(row) = rows.get(&verdict.key) else {
            differences.push(format!("{}: not in the table", verdict.key));
            continue;
        };
        let zone = zone_of(&content, verdict.quest);
        if (row[1].as_str(), row[2].as_str()) != (zone.as_str(), verdict.state()) {
            differences.push(format!(
                "{}: the table says zone {} and {} ({}), the server zone {zone} and {} ({})",
                verdict.key,
                row[1],
                row[2],
                row[3],
                verdict.state(),
                verdict.obstacles.join("; ")
            ));
        }
        let script = std::fs::read_to_string(root.join(BUILD.scripts).join(&row[4]))
            .unwrap_or_else(|error| panic!("{}: {}: {error}", verdict.key, row[4]));
        if !script.contains(&format!("{}(\"{}\"", row[5], verdict.key)) {
            differences.push(format!("{}: no {} line in {}", verdict.key, row[5], row[4]));
        }
        *states.entry(verdict.state()).or_insert(0) += 1;
    }
    assert!(
        differences.is_empty(),
        "{} rows:\n{}",
        differences.len(),
        differences.join("\n")
    );
    let expected = BTreeMap::from([
        ("playable", OFFERED - WAITING.len()),
        ("not offered", QUESTS - OFFERED),
        ("waits for a zone", 9 + 10),
        ("waits for its event NPC", 3),
    ]);
    assert_eq!(states, expected);
}

/// P9-125 (`docs/phase-9/re-p9-125-quest-npc-map.md`): every new quest of 17.0.0 names its giver in its asset's
/// `OwnerNpcName`, and the start registrations of `QUEST_MANAGER` (all still disabled, K219 (3)) name the same NPC
/// for 122 of the 124 registered ones. The other two are Lunaskar quests whose asset kept the Protean giver of its
/// mirror quest (`Adamar`, `Shael`: NPCs 80012 and 80019 stand only in the Protean kingdom); their registration
/// names the Lunaskar mirror NPC (`Khal` 81010, `Grasha` 81017), which our content keeps: the RE's count of 12
/// Lunaskar givers comes from those two names, the registrations give 10 on each side. `DailyChallenge` of
/// Lunaskar has no registration at all. Pinned on the imported content, so no migration may move these givers.
#[tokio::test]
async fn the_new_quests_start_at_the_npc_their_asset_names_but_two_lunaskar_copies() {
    let (db, _content) = content::official(&BUILD).await;
    let rows: Vec<(String, String, Option<i32>, Option<String>)> = sqlx::query_as(
        "SELECT m.quest_path, q.owner_npc_name, r.npc_id, n.name \
         FROM content.quest q \
         JOIN content.quest_map m ON m.quest_id = q.quest_id \
         LEFT JOIN content.quest_registration r ON r.quest_id = q.quest_id AND r.quest_type = 1 \
         LEFT JOIN content.npc_template n ON n.npc_id = r.npc_id \
         WHERE m.quest_path LIKE '/Game/MMO/Quests/%/NewQuest/%'",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    // Vacuum guard: 63 new quests of Lunaskar and 62 of Protean, one start row each but one.
    assert_eq!(rows.len(), 125);
    let (mut lunaskar, mut protean) = (BTreeSet::new(), BTreeSet::new());
    let mut differ = Vec::new();
    let mut unregistered = Vec::new();
    for (path, owner, npc, name) in &rows {
        let Some(npc) = *npc else {
            unregistered.push(path.as_str());
            continue;
        };
        let name = name
            .as_deref()
            .unwrap_or_else(|| panic!("{path}: start NPC {npc} is not imported"));
        if name != owner.as_str() {
            differ.push((path.as_str(), owner.as_str(), npc, name));
        }
        if path.contains("/LunaskarQuest/") {
            lunaskar.insert(npc);
        } else {
            protean.insert(npc);
        }
    }
    differ.sort_unstable();
    assert_eq!(
        unregistered,
        ["/Game/MMO/Quests/LunaskarQuest/NewQuest/Kesme/DailyChallenge.DailyChallenge"]
    );
    assert_eq!(
        differ,
        [
            (
                "/Game/MMO/Quests/LunaskarQuest/NewQuest/Kesme/CaptainAwaits.CaptainAwaits",
                "[Quest] Adamar",
                81_010,
                "[Quest] Khal"
            ),
            (
                "/Game/MMO/Quests/LunaskarQuest/NewQuest/Kesme/HarpyHunt.HarpyHunt",
                "[Quest] Shael",
                81_017,
                "[Quest] Grasha"
            ),
        ]
    );
    // The givers by registration: Zurock, Theron, Khal, Vartan, Nakhaz, Chaka, Atah, Ulreg, Grasha, Nambra; and Ozra,
    // Captain Leonar, Adamar, Darmus, Lexia, Alec, Iceheart Harok, Shael, Arcaena, Duarte.
    assert_eq!(
        lunaskar,
        BTreeSet::from([
            81_004, 81_007, 81_010, 81_011, 81_013, 81_014, 81_015, 81_016, 81_017, 81_018
        ])
    );
    assert_eq!(
        protean,
        BTreeSet::from([
            80_006, 80_009, 80_012, 80_013, 80_015, 80_017, 80_018, 80_019, 80_020, 80_027
        ])
    );
}
