//! The admin command `reloadlua` (Phase 5 Task 12b, `ro_server::quest_scripts`): what the caller is told,
//! that a broken file changes nothing, and two callers at once. In-memory content, real files.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use ro_content::test_support::{ContentBuilder, kill_quest};
use ro_protocol::CLIENT_BUILD;
use ro_script::{ScriptDesk, ScriptError};
use ro_server::quest_scripts::{RELOAD_COMMAND, load_quest_scripts, reload_handler};
use ro_util::{ClientBuild, ManualClock, NpcId};
use serde_json::json;
use tempfile::TempDir;

const WOLF: NpcId = NpcId(70_033);
const PLAIN: &str = "quest.simple(\"Test/Wolves\")\nquest.simple(\"Test/Bears\")\n";

/// The scripts of two quests, loaded as at the boot.
async fn load(folder: &Path) -> Result<Arc<ScriptDesk>, ScriptError> {
    let mut builder = ContentBuilder::new(ClientBuild::new(CLIENT_BUILD).unwrap());
    for (id, key) in [(1, "Test/Wolves"), (2, "Test/Bears")] {
        builder = builder.quest(kill_quest(id, key, WOLF, 3));
    }
    let content = builder.npc(wolf()).build().unwrap();
    let clock = Arc::new(ManualClock::new(0));
    load_quest_scripts(folder.to_owned(), Arc::new(content), clock).await
}

fn wolf() -> ro_content::NpcTemplate {
    ro_content::NpcTemplate {
        npc_id: WOLF,
        name: "Wolf".to_owned(),
        actor_class_path: String::new(),
        skeletal_mesh_path: String::new(),
        animation_instance_path: String::new(),
        capsule_height_cm: 90.0,
        capsule_radius_cm: 40.0,
        pawn_capsule_height_cm: 90.0,
        pawn_capsule_radius_cm: 40.0,
        scale_x: 1.0,
        scale_y: 1.0,
        scale_z: 1.0,
        family_type: 0,
        npc_title: 0,
        is_target_select_disabled: false,
        box_life: ro_content::RawBoxLife(0.0),
    }
}

fn folder(text: &str) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("test.luau"), text).unwrap();
    folder
}

/// The boot stops at a broken file, a missing folder and a quest without a line, and says where.
#[tokio::test]
async fn the_boot_refuses_broken_scripts_by_name() {
    for (text, says) in [
        (
            "quest.simple(\"Test/Wolves\")\nquest.simple(",
            "test.luau:2: ",
        ),
        ("quest.simple(\"Test/Wolves\")", "missing: Test/Bears"),
    ] {
        let folder = folder(text);
        let error = load(folder.path()).await.err().unwrap().to_string();
        assert!(error.contains(says), "{error}");
    }
    let folder = folder(PLAIN);
    assert!(load(&folder.path().join("nowhere")).await.is_err());
    let desk = load(folder.path()).await.unwrap();
    assert_eq!(desk.report().quests, 2, "vacuum guard");
}

#[tokio::test]
async fn reloadlua_says_what_is_in_use_or_where_the_mistake_is() {
    let folder = folder(PLAIN);
    let desk = load(folder.path()).await.unwrap();
    let reload = reload_handler(Arc::clone(&desk));

    let wrong = reload(vec!["now".to_owned()]).await;
    assert_eq!(wrong, Err(format!("usage: {RELOAD_COMMAND}")));
    assert_eq!(desk.report().version, 1);

    let file = folder.path().join("test.luau");
    std::fs::write(
        &file,
        "quest.simple(\"Test/Wolves\")\n\nquest.simpel(\"Test/Bears\")",
    )
    .unwrap();
    let error = reload(Vec::new()).await.unwrap_err();
    assert!(
        error.starts_with("nothing was changed: test.luau:3: "),
        "{error}"
    );
    assert_eq!(desk.report().version, 1);

    let special =
        "quest.simple(\"Test/Wolves\")\nquest.define(\"Test/Bears\", { killed = function() end })";
    std::fs::write(&file, special).unwrap();
    assert_eq!(
        reload(Vec::new()).await.unwrap(),
        json!({
            "version": 2,
            "files": 1,
            "quests": 2,
            "special_quests": 1,
            "applies": "in every instance at the start of one of its next ticks",
        })
    );
    assert_eq!(desk.report().version, 2);
}

/// Two GMs call it at the same time: both are answered, each reload is whole.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_gms_can_reload_at_once() {
    let folder = folder(PLAIN);
    let desk = load(folder.path()).await.unwrap();
    let reload = reload_handler(Arc::clone(&desk));
    let (first, second) = tokio::join!(
        tokio::spawn(reload(Vec::new())),
        tokio::spawn(reload(Vec::new()))
    );
    let version = |answer: serde_json::Value| answer["version"].as_u64().unwrap();
    let mut versions = [
        version(first.unwrap().unwrap()),
        version(second.unwrap().unwrap()),
    ];
    versions.sort_unstable();
    assert_eq!(versions, [2, 3]);
    assert_eq!(desk.report().version, 3);
}
