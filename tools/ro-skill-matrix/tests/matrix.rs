//! The skill matrix (K224) of the real snapshot of build 2026-12-04 against the committed pages: a page
//! that differs fails. `RO_SKILL_MATRIX=write` writes the pages first (`docs/tools/skill-matrix.md`).
//! The template clone (K130) holds the whole import, the spawn seed and the drop copy, because every
//! table that can name a skill or give an item is read. `RO_TEST_DB_URL` is mandatory (heavy category,
//! never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use ro_codegen::matrix::TestEvidence;
use ro_content::{Content, load_content};
use ro_db::test_support::{KeyHasher, TestDb};
use ro_import::drops::{CopyOptions, run_drop_copy};
use ro_import::extract::ExtractorRegistry;
use ro_import::level_spawner::{SpawnerOptions, run_level_spawner};
use ro_import::registry::RegistrySteps;
use ro_import::{ImportOptions, run_import};
use ro_skill_matrix::model::{Group, Inputs, MARKER, Matrix, State};
use ro_skill_matrix::render::{FOLDER, OVERVIEW, pages};
use ro_skill_matrix::settings::Settings;
use ro_skill_matrix::source::Source;
use ro_util::ClientBuild;

const BUILD: &str = "2026-12-23";

/// Set to `write`, the test writes the pages before it compares them.
const MODE: &str = "RO_SKILL_MATRIX";

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn imported() -> TestDb {
    let root = repository_root();
    let options = ImportOptions {
        builds_dir: root.join("data/builds"),
        build: ClientBuild::new(BUILD).unwrap(),
        mapping_dir: root.join("docs/data/mapping"),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: root.clone(),
    };
    let spawner = SpawnerOptions {
        builds_dir: root.join("data/builds"),
        build: ClientBuild::new(BUILD).unwrap(),
    };
    let mut key = KeyHasher::new();
    key.feed(ro_import::test_support::snapshot_key(&options).as_bytes());
    key.feed(b"level_spawner copy_drops");
    let (db, _) = TestDb::from_template(&key.finish(), |pool| async move {
        run_import(&pool, &options)
            .await
            .map_err(|e| e.to_string())?;
        let report = run_level_spawner(&pool, &spawner)
            .await
            .map_err(|e| e.to_string())?;
        if !report.blocked.is_empty() {
            return Err(format!(
                "the spawn seed blocked rows: {:#?}",
                report.blocked
            ));
        }
        run_drop_copy(&pool, &CopyOptions::default())
            .await
            .map(|_| String::new())
            .map_err(|e| e.to_string())
    })
    .await;
    db
}

/// K130: this binary's import as a clone of its snapshot template. The CI runs this test first, on its
/// own, so the template is built before the other tests start.
#[tokio::test]
async fn the_snapshot_template_is_built() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    assert_eq!(content.build.as_str(), BUILD);
}

async fn built() -> (Content, Settings, Matrix, Source) {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let source = Source::read(db.pool()).await.unwrap();
    let root = repository_root();
    let settings = Settings::load(&root).unwrap_or_else(|e| panic!("{e}"));
    let evidence = TestEvidence::scan_tag(&root, MARKER).unwrap_or_else(|e| panic!("{e}"));
    let matrix = Matrix::build(&Inputs {
        content: &content,
        source: &source,
        settings: &settings,
        evidence: &evidence,
    })
    .unwrap_or_else(|e| panic!("{e}"));
    (content, settings, matrix, source)
}

#[tokio::test]
async fn the_committed_matrix_is_current() {
    let (content, settings, matrix, _source) = built().await;
    let root = repository_root();
    let wanted = pages(&matrix, &settings, &content);
    if std::env::var(MODE).as_deref() == Ok("write") {
        std::fs::create_dir_all(root.join(FOLDER)).unwrap();
        for (path, text) in &wanted {
            std::fs::write(root.join(path), text).unwrap();
        }
    }
    let mut wrong: Vec<String> = Vec::new();
    for (path, text) in &wanted {
        let committed = std::fs::read_to_string(root.join(path)).unwrap_or_default();
        if committed.replace("\r\n", "\n") != *text {
            wrong.push(path.clone());
        }
    }
    let mut stale: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(root.join(FOLDER)).unwrap() {
        let path = format!("{FOLDER}/{}", entry.unwrap().file_name().to_string_lossy());
        if !wanted.contains_key(&path) {
            stale.push(path);
        }
    }
    assert!(
        wrong.is_empty() && stale.is_empty(),
        "the skill matrix is not current: {wrong:#?} differ, {stale:#?} are stale. Write it anew with \
         {MODE}=write (docs/tools/skill-matrix.md)"
    );
}

/// Vacuum guards: every skill of the build has a row, every group and every table that names a user
/// is there, and the cases that went wrong before the matrix existed show.
#[tokio::test]
async fn the_matrix_holds_every_skill_and_shows_the_known_gaps() {
    let (content, settings, matrix, source) = built().await;
    // Build 2026-12-23 (P9-460): 1894 skills, the three `Provoke` rows 30318808 to 30318810 new.
    assert_eq!(matrix.rows.len(), 1_894);
    let ids: BTreeSet<i32> = matrix.rows.iter().map(|r| r.id).collect();
    assert_eq!(ids.len(), 1_894, "one row per skill");
    let count = |group: Group| matrix.rows.iter().filter(|r| r.group == group).count();
    // 1289 skills stand on class pages; the procs of the sets among them belong to the sets.
    assert!(
        (1_240..1_289).contains(&count(Group::Class)),
        "{}",
        count(Group::Class)
    );
    // The monsters' skills: those `npc_agree_mode` names (108 in build 2026-12-04), those the swings of the
    // field monsters land (`content.npc_swing_skill`, Phase 4 Task 38c) and those observed on the official server
    // (`observed-users.toml`), each once and without a class page (a class page makes it a class skill).
    let monster: BTreeSet<i32> = source
        .turns
        .keys()
        .copied()
        .chain(
            content
                .swing_skills
                .iter()
                .flat_map(|(_, skills)| skills.iter().map(|skill| skill.magic.0)),
        )
        .chain(settings.observed.iter().map(|seen| seen.skill))
        .filter(|id| {
            content
                .magic
                .get(ro_content::MagicId(*id))
                .is_some_and(|def| def.base.class.is_none())
        })
        .collect();
    assert!(monster.len() >= 110, "vacuum guard: {}", monster.len());
    assert_eq!(count(Group::Monster), monster.len());
    assert!(count(Group::Item) > 350, "{}", count(Group::Item));
    assert!(matrix.rows.iter().any(|r| r.state == State::Tested));
    assert!(matrix.rows.iter().all(|r| !r.text.name.is_empty()));
    assert!(
        matrix.rows.iter().all(|r| r.check.is_some()),
        "every skill was checked by hand once (Task 38b)"
    );
    let row = |id: i32| matrix.rows.iter().find(|r| r.id == id).unwrap();
    // The Repair Hammer (K222, c8672a852: its repair of the worn items), the Scroll of Valor (buff-55)
    // and the experience scroll (buff-11) once took a use and did nothing; all three are built now.
    // A phase whose test covers one of them shows it as tested (Phase 6: the Scroll of Valor).
    for id in [30_075_397, 30_028_180, 30_028_691] {
        assert!(
            matches!(row(id).state, State::Implemented | State::Tested),
            "{id}: {:?}",
            row(id).state
        );
    }
    assert!(OVERVIEW.ends_with("skill-matrix.md"));
}

/// Phase 6 T7b's guard, carried as A-3/D-6 (P9-407) to Phase 7 Task 1: no part of a skill that reaches the
/// caster's party still waits for the party. The party casts (`party-members`) and the party warps (WarpType
/// 12, 15, 20, 26, 30 and 35 of `kinds.toml`, phase 6) are built (59 is an event's jump, phase 7, not a party warp); Mark the Weakling's party marker
/// (`action-255`, K344) is the one part that may stay without the party, its minimap record being unknown.
/// Vacuum guard: the parts are there.
#[tokio::test]
async fn no_skill_waits_for_party_or_clan() {
    let (_, _, matrix, _) = built().await;
    let party_kinds = [
        "party-members",
        "warp-12",
        "warp-15",
        "warp-20",
        "warp-26",
        "warp-30",
        "warp-35",
    ];
    let mut seen = 0;
    let mut waiting = Vec::new();
    for row in &matrix.rows {
        for part in &row.audit.parts {
            let kind = part.kind.to_string();
            if !party_kinds.contains(&kind.as_str()) {
                continue;
            }
            seen += 1;
            if part.support != ro_game::audit::Support::Built {
                waiting.push((row.id, kind, part.detail.clone()));
            }
        }
    }
    assert!(seen >= 20, "vacuum guard: {seen} party parts");
    assert_eq!(waiting, Vec::<(i32, String, String)>::new());
}

/// K224 (Phase 5 Task 16): the 140 skills of a skill quest say that they need it; the skills that
/// `TargetAction` 1 closes without a skill quest (the two Red Dragon procs, the two `Onslaught 2`, Mana
/// Infusion) say that none unlocks them.
#[tokio::test]
async fn the_quest_skills_name_their_skill_quest() {
    let (content, _settings, matrix, _source) = built().await;
    let saying = |words: &str| -> BTreeSet<i32> {
        let says = |users: &[String]| users.iter().any(|w| w == words);
        let rows = matrix.rows.iter().filter(|r| says(&r.users));
        rows.map(|r| r.id).collect()
    };
    let quests: BTreeSet<i32> = content.quests.skill_quests().map(|q| q.magic.0).collect();
    assert_eq!(quests.len(), 140, "vacuum guard: every skill quest");
    assert_eq!(saying("needs its skill quest"), quests);
    let without: BTreeSet<i32> = content
        .magic
        .defs()
        .filter(|d| d.base.needs_unlock && !quests.contains(&d.base.magic_id.0))
        .map(|d| d.base.magic_id.0)
        .collect();
    assert_eq!(without.len(), 5, "{without:?}");
    for engine_fired in [30_158_986, 30_324_266, 30_028_737, 30_028_740] {
        assert!(without.contains(&engine_fired), "{engine_fired}");
    }
    assert!(
        without
            .iter()
            .filter_map(|id| matrix.rows.iter().find(|r| r.id == *id))
            .any(|r| r.text.name == "Mana Infusion"),
        "{without:?}"
    );
    assert_eq!(
        saying("TargetAction 1 without a skill quest: closed as a player's own skill (K221)"),
        without
    );
}
