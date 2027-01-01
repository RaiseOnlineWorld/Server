//! The seed command `level_spawner` (`ro-import level-spawner`; `spawn_point.md` section 7, K64, K78)
//! against the real snapshot of build 2026-12-04: the counts of the approved documents
//! (`_approvals.md` group 14h, `event-spawn-model.md` section 6), sample rows of the table documents,
//! a second run that writes nothing, operator edits that survive and are reported, and the refusal of
//! a database whose NPC list was not imported.
//!
//! The scenario is one test on one import: each step builds on the database the previous one left.
//! `RO_TEST_DB_URL` is mandatory.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    reason = "test helpers; the reports are printed for a failing run"
)]

mod common;

use std::fs;
use std::path::PathBuf;

use common::shared::{ImportedGroup, check};
use common::{BUILD, build, exec, texts};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::level_spawner::{
    SeedError, SeedReport, SpawnerOptions, TableOutcome, run_level_spawner,
};
use ro_import::registry::RegistrySteps;
use tempfile::TempDir;

/// The imported tables the seed checks NPCs and items against and takes the calendar from.
const IMPORTED: [&str; 3] = ["npc_template", "item", "event_calendar"];

/// The tables the seed writes, in write order, and their rows after the first run: 28 level groups +
/// 5 time-boss groups + 3 hour-window groups; 2,257 spawners + 237 towers; 3,224 spawner entries + 237
/// tower entries; 2,368 pointList entries of 97 spawners; one zone link per level with spawners;
/// events −1 … −4 with 5 + 1 schedules and 5 + 3 links; the K77/K82 events −5 … −15 with the 21
/// calendar schedules and all 121 room rewards (K88/K90: the 9 class-default rune rows read through
/// their icon), the K83 events −16 … −23 with one dated start and no reward (G-P7-10); the
/// three prizes of the hunting race, whose event is migration content/0544's.
// Build 2026-12-23 (P9-460): the new level L_HaddarLighlandsNew brings its level group, its zone link and 131
// spawner slots, and L_Dorion (+30), L_LunaskarKingdomNew (+14) and L_HagardCastleNew (-2) change theirs: 2,669
// points with 3,636 entries and 2,390 pointList entries (12-04: 37 groups, 2,494, 3,461, 2,368, 29 links).
// Export v9 (K390 (3)): the castle war's crystal and four doors bring L_CastleDefenceWar's level group and zone link,
// and the Sevenfold monument stands in Death Valley's group: six points with one entry each. Export v10: the five Five
// Clan crystals of L_ClanBoss_5v5 (NPC 4317, content 0915) join its level group: five more points and entries.
const FIRST_RUN: [(&str, usize); 9] = [
    // Narungard has no level group since K331: its one spawner stands in the 23:00 event's group (content 0552)
    ("content.spawn_group", 39),
    ("content.spawn_point", 2680),
    ("content.spawn_point_entry", 3647),
    ("content.spawn_point_location", 2390),
    ("content.zone_spawn_group", 31),
    // K410 (16): Death Valley's Deathmatch mode, -110 (content 0971)
    ("content.event_definition", 24),
    // K409 (5): the death match's level 85 round at 18:00 (content 0970); K409 (6): the castle war every two weeks
    // (content 0980, room_events.rs CASTLE_WAR_EVERY_TWO_WEEKS). Titan's Arena's schedule (content 0985) is the
    // one row it had already, moved to 16 Jan 2027.
    ("content.event_schedule", 31),
    ("content.event_spawn", 8),
    ("content.event_completion_reward", 124),
];

/// The rows content migration 0037 (K161) writes before the seed runs: Death Valley's level group
/// (switched on by content 0111, K219) and its zone 6000 link; and content 0547 (K302 (4)) the group of its four
/// skill book bosses with its link. The seed finds them "same" (it compares a group and a link by `level_path`
/// only and never switches a group's `is_enabled`) and adds the groups' points.
const MIGRATED: [(&str, usize); 2] = [("content.spawn_group", 2), ("content.zone_spawn_group", 2)];

/// The rows of content migration 0240 (K219 (4)), which are the server's own: Dorion's two event NPCs, each a
/// point with one entry, in one group with one link. No seed row is like them, and no run touches them.
const EVENT_NPCS: [(&str, i64); 4] = [
    ("content.spawn_group", 1),
    ("content.spawn_point", 2),
    ("content.spawn_point_entry", 2),
    ("content.zone_spawn_group", 1),
];

/// The rows of `table` that are no seed rows ([`EVENT_NPCS`]).
fn event_npcs(table: &str) -> i64 {
    let mut rows = EVENT_NPCS.iter();
    rows.find(|(t, _)| *t == table).map_or(0, |(_, n)| *n)
}

/// The rows of `table` that exist before the first run ([`MIGRATED`]).
fn migrated(table: &str) -> usize {
    MIGRATED
        .iter()
        .find(|(t, _)| *t == table)
        .map_or(0, |(_, n)| *n)
}

/// The rows of `table` that a migration writes and the seed does not know: the five bonus events of content
/// migration 0360 (Phase 7 Task 24); the New Year of content/0542 (seven events, two schedules, one spawn, and Ayaz
/// Ata's group with its point and entry); the weekly hunting race of content/0544 (an event and its schedule; its
/// prizes need imported items, which the migration finds none of here: the seed writes them); Narungard's 23:00
/// group of content/0552 and its event link (K331; the seed puts the point there); the first Collection Race Plus of
/// content/0910 (-104 `dorion_collection_race` and its week, K391 (1)); the Five Clan crystal of content/0912 (-105
/// `five_clan_crystal` and its Sunday, K394). The seed keeps them as additions.
fn beside_the_seed(table: &str) -> i64 {
    match table {
        "content.event_definition" => 5 + 7 + 1 + 1 + 1,
        "content.event_schedule" => 2 + 1 + 1 + 1,
        "content.event_spawn" => 1 + 1,
        // the New Year's group (it has no point of its own since K308 (3): Ayaz Ata stands in the level),
        // Narungard's 23:00 group (K331) and Titan's Arena's boss group (content 0985)
        "content.spawn_group" => 1 + 1 + 1,
        _ => 0,
    }
}

/// Every row could be written.
fn assert_blocked(report: &SeedReport) {
    assert!(report.blocked.is_empty(), "{:#?}", report.blocked);
}

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn import_options() -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
    for name in IMPORTED {
        let file = format!("{name}.toml");
        fs::copy(
            repository().join("docs/data/mapping").join(&file),
            dir.path().join(&file),
        )
        .unwrap();
    }
    let options = ImportOptions {
        builds_dir: repository().join("data/builds"),
        build: build(BUILD),
        mapping_dir: dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository(),
    };
    (dir, options)
}

fn options() -> SpawnerOptions {
    SpawnerOptions {
        builds_dir: repository().join("data/builds"),
        build: build(BUILD),
    }
}

async fn number(pool: &PgPool, sql: &str) -> i64 {
    texts(pool, &format!("SELECT ({sql})::text")).await[0]
        .parse()
        .unwrap()
}

/// One digest per seed table, so a step can prove it changed nothing.
async fn fingerprints(pool: &PgPool) -> Vec<String> {
    let mut all = Vec::new();
    for (table, _) in FIRST_RUN {
        all.extend(
            texts(
                pool,
                &format!(
                    "SELECT count(*) || ':' || coalesce(md5(string_agg(t::text, '|' ORDER BY t::text)), '') FROM {table} t"
                ),
            )
            .await,
        );
    }
    all
}

async fn run(pool: &PgPool) -> SeedReport {
    let report = run_level_spawner(pool, &options()).await.unwrap();
    println!("{report}");
    report
}

#[tokio::test]
async fn the_seed_fills_the_spawn_and_event_tables_once_and_keeps_operator_edits() {
    let (_dir, import) = import_options();
    let group = ImportedGroup::import(&import).await;
    assert!(group.parity.is_parity(), "{}", group.parity);
    let pool = group.db.pool();
    check("first run", first_run(pool)).await;
    check("spawn samples", spawn_samples(pool)).await;
    check("spawn totals of the documents", spawn_totals(pool)).await;
    check("time-boss and hour-window events", events(pool)).await;
    check(
        "calendar and room events (K77, K82, K83)",
        room_events(pool),
    )
    .await;
    check("event rewards", rewards(pool)).await;
    check(
        "the guide's rows leave a seeded database",
        the_guides_rows_leave_a_seeded_database(pool),
    )
    .await;
    check("second run writes nothing", second_run_writes_nothing(pool)).await;
    check(
        "the event NPCs stay as the operator left them",
        a_seed_run_keeps_the_event_npcs(pool),
    )
    .await;
    check(
        "operator edits survive and are reported",
        operator_edits_survive_and_are_reported(pool),
    )
    .await;
}

async fn first_run(pool: &PgPool) {
    for (table, _) in FIRST_RUN {
        assert_eq!(
            number(pool, &format!("SELECT count(*) FROM {table}")).await,
            i64::try_from(migrated(table)).unwrap() + beside_the_seed(table) + event_npcs(table),
            "{table}"
        );
    }
    // Death Valley's level group was created by the migrations: off (K161), then on (K219)
    assert_eq!(
        texts(
            pool,
            "SELECT is_enabled::text FROM content.spawn_group              WHERE spawn_group_code = 'L_IsleOfConquest_Revize/level'"
        )
        .await,
        ["true"]
    );
    let report = run(pool).await;
    assert_blocked(&report);
    assert!(report.removed.is_empty(), "{:?}", report.removed);
    // the dropped list names every member that is not read, with its reason: three of each of the 2,064
    // BP_SpawnerSlot_C of build 2026-12-23 (12-04: 1,891, 5673 values)
    assert!(
        report.dropped.iter().any(|l| l
            == "BP_SpawnerSlot_C: BlueprintCreatedComponents, PrimaryActorTick, UberGraphFrame: engine bookkeeping of the Blueprint actor (created components, event-graph frame, tick settings) (6192 values)"),
        "{:#?}",
        report.dropped
    );
    let outcomes: Vec<(&str, usize, usize, usize)> = report
        .tables
        .iter()
        .map(|t| (t.table, t.seed_rows, t.inserted, t.same))
        .collect();
    let expected: Vec<(&str, usize, usize, usize)> = FIRST_RUN
        .iter()
        .map(|(t, n)| (*t, *n, *n - migrated(t), migrated(t)))
        .collect();
    assert_eq!(outcomes, expected);
    // Export v10 (K390 (3)): every Five Clan crystal of Titan's Arena names its own base (PlayerTown_C.FiveClanCrystal).
    assert_eq!(
        texts(
            pool,
            "SELECT count(DISTINCT parameters->>'base_actor')::text FROM content.spawn_point \
             WHERE spawner_class = 'ATeam_Kristal_C'"
        )
        .await,
        ["5"]
    );
    // the group stays on, now with Death Valley's field slots and boss points
    assert_eq!(
        number(
            pool,
            "SELECT count(*) FROM content.spawn_point p JOIN content.spawn_group g              USING (spawn_group_code) WHERE g.spawn_group_code = 'L_IsleOfConquest_Revize/level'              AND g.is_enabled AND p.spawner_class IN ('BP_SpawnerSlot_C', 'bossSpawner_C')"
        )
        .await,
        // the four skill book bosses stand in their own group (K302 (4))
        92 + 11
    );
    assert!(report.tables.iter().all(TableOutcome::matches));
    // no difference: the command exits 0 on this build
    assert!(report.matches(), "{report}");
    for (table, rows) in FIRST_RUN {
        let rows = i64::try_from(rows).unwrap() + beside_the_seed(table) + event_npcs(table);
        assert_eq!(
            number(pool, &format!("SELECT count(*) FROM {table}")).await,
            rows,
            "{table}"
        );
    }
}

async fn spawn_samples(pool: &PgPool) {
    let cases: [(&str, &[&str]); 7] = [
        // spawn_point.md section 6, event-spawn-model.md case 1
        (
            "SELECT concat_ws(' ', spawn_group_code, spawner_class, slot_name, map_label, slot_zone_id, \
                 position_x, position_y, position_z, coalesce(yaw::text, '-'), radius, is_enabled::text, \
                 is_map_npc::text, source_reference, row_status) \
             FROM content.spawn_point WHERE level_path = '/Game/Maps/Dorion/L_Dorion' AND slot_object_name = 'Azurak'",
            &[
                "L_Dorion/level BP_SpawnerSlot_C Azurak Dorion 7000 -203618.72 -42829.4 -1305.8417 - 200 true true L_Dorion:PersistentLevel.Azurak verified",
            ],
        ),
        (
            "SELECT concat_ws(' ', npc_id, count, coalesce(difficulty::text, '-'), respawn_time_seconds, \
                 maximum_respawn_time_seconds, disappear_time_seconds, row_status) \
             FROM content.spawn_point_entry WHERE level_path = '/Game/Maps/Dorion/L_Dorion' AND slot_object_name = 'Azurak'",
            &["52021 1 - 20 0 60 guessed"],
        ),
        // spawn_point_entry.md section 6, model case 3: 69 locations of radius 0
        (
            "SELECT concat_ws(' ', e.npc_id, e.count, e.respawn_time_seconds, e.maximum_respawn_time_seconds, \
                 e.disappear_time_seconds, (SELECT count(*) FROM content.spawn_point_location l \
                 WHERE l.level_path = e.level_path AND l.slot_object_name = e.slot_object_name AND l.radius = 0)) \
             FROM content.spawn_point_entry e \
             WHERE e.level_path = '/Game/Maps/DeathValley/L_IsleOfConquest_Revize' AND e.slot_object_name = 'BossBloodspiller_0'",
            &["20105 1 3600 14400 10 69"],
        ),
        // spawn_point_location.md section 6: Santa Claus, 3 locations, the first at (20, 101810, 20)
        (
            "SELECT concat_ws(' ', count(*), min(position_x) FILTER (WHERE location_number = 0), \
                 min(position_y) FILTER (WHERE location_number = 0), min(position_z) FILTER (WHERE location_number = 0)) \
             FROM content.spawn_point_location \
             WHERE level_path = '/Game/Maps/Narungard/L_Narungard' AND slot_object_name = 'BossBloodspiller_0'",
            &["3 20 101810 20"],
        ),
        // placed towers: one entry, SSID 100000, RespawnTime 20 s and OnDeathDisappearTime 60 s (Phase 11 BATCH21-M,
        // guessed as a placed pawn's), no slot name or radius
        (
            "SELECT DISTINCT concat_ws(' ', p.spawner_class, coalesce(p.slot_name, '-'), coalesce(p.radius::text, '-'), \
                 (p.parameters ? 'tower_nation')::text, e.entry_number, e.npc_id, e.count, \
                 coalesce(e.respawn_time_seconds::text, '-'), coalesce(e.disappear_time_seconds::text, '-'), e.row_status) \
             FROM content.spawn_point p JOIN content.spawn_point_entry e USING (level_path, slot_object_name) \
             WHERE p.spawner_class = 'AICharacter_ChildKule_C'",
            &["AICharacter_ChildKule_C - - true 0 100000 1 20 60 guessed"],
        ),
        // Kaleb arena: the five lists continue the entry numbers, list = difficulty (6 entries each)
        (
            "SELECT count(*) || ' ' || string_agg(entry_number || ':' || difficulty || ':' || npc_id, ' ' ORDER BY entry_number) \
                 FILTER (WHERE entry_number IN (0, 5, 6, 29)) \
             FROM content.spawn_point_entry WHERE level_path = '/Game/Maps/KalebDungeon/L_KalebDungeon' \
             AND slot_object_name = (SELECT slot_object_name FROM content.spawn_point \
                 WHERE spawner_class = 'EgyptionEventSpawner_C')",
            &["30 0:0:95011 5:0:12039 6:1:95011 29:4:12039"],
        ),
        (
            "SELECT parameters::text FROM content.spawn_point WHERE spawner_class = 'EgyptionEventSpawner_C'",
            &[
                r#"{"wave_break_seconds": 10, "wave_interval_seconds": 30, "door_open_after_seconds": 230.0, "wave_break_every_seconds": 60}"#,
            ],
        ),
    ];
    let mut compared = 0;
    for (sql, expected) in cases {
        assert_eq!(texts(pool, sql).await, expected, "{sql}");
        compared += 1;
    }
    assert_eq!(compared, 7);
}

async fn spawn_totals(pool: &PgPool) {
    // build 2026-12-23 (P9-460): 30 levels with the new L_HaddarLighlandsNew, 2,064 BP_SpawnerSlot_C (12-04:
    // 1,891), 99 spawners with a pointList (97), 1,466 of their entries without a radius (1,444), 2,334 points
    // without a yaw (2,159)
    let cases: [(&str, i64); 14] = [
        // spawn_point.md: 29 levels in 12-04; export v9 adds L_CastleDefenceWar (the castle war's crystal and doors;
        // Titan's Arena of v10 had its boss point already)
        (
            "SELECT count(DISTINCT level_path) FROM content.spawn_point",
            30 + 1,
        ),
        // per class (event-spawn-model.md 1.1)
        (
            "SELECT count(*) FROM content.spawn_point WHERE spawner_class = 'BP_SpawnerSlot_C'",
            2064,
        ),
        (
            "SELECT count(*) FROM content.spawn_point WHERE spawner_class = 'dungeonSpawner_C'",
            236,
        ),
        (
            "SELECT count(*) FROM content.spawn_point WHERE spawner_class = 'bossSpawner_C'",
            64,
        ),
        // spawn_point_location.md: 97 spawners, 1,444 locations on zero-radius points
        (
            "SELECT count(DISTINCT (level_path, slot_object_name)) FROM content.spawn_point_location",
            99,
        ),
        (
            "SELECT count(*) FROM content.spawn_point_location WHERE radius = 0",
            1466,
        ),
        // towers: nation KARUS 130 / ELMORAD 107, yaw absent on 22
        (
            "SELECT count(*) FROM content.spawn_point WHERE parameters->>'tower_nation' = 'KARUS'",
            130,
        ),
        (
            "SELECT count(*) FROM content.spawn_point WHERE parameters->>'tower_nation' = 'ELMORAD'",
            107,
        ),
        (
            "SELECT count(*) FROM content.spawn_point WHERE spawner_class = 'AICharacter_ChildKule_C' AND yaw IS NULL",
            22,
        ),
        // spawn_point.md yaw: no RelativeRotation on 2,159 roots; the four castle doors (v9) and the five Five Clan
        // crystals (v10) have none either, the castle crystal and the Sevenfold monument have theirs
        (
            "SELECT count(*) FROM content.spawn_point WHERE yaw IS NULL",
            2334 + 4 + 5,
        ),
        // spawn_point.md: 43 disabled slots and the two event NPCs, 9 final bosses; entry status by IsLoadDB (246 spawners).
        // K423 (4): the monuments and portals outside the Death Valley zone are off: Arden Valley's monument and the two
        // portals of each of Haddar's and Hagard's four levels.
        (
            "SELECT count(*) FROM content.spawn_point WHERE NOT is_enabled",
            43 + 2 + 1 + 4 * 2,
        ),
        (
            "SELECT count(*) FROM content.spawn_point WHERE NOT is_enabled \
             AND spawner_class IN ('monomentSpawner_C', 'PortalTimeSpawner_C')",
            1 + 4 * 2,
        ),
        (
            "SELECT count(*) FROM content.spawn_point WHERE is_final_boss",
            9,
        ),
        (
            "SELECT count(DISTINCT (level_path, slot_object_name)) FROM content.spawn_point_entry e \
          JOIN content.spawn_point p USING (level_path, slot_object_name) \
          WHERE e.row_status = 'verified' AND p.spawner_class NOT IN ('AICharacter_ChildKule_C', 'EvennRoomActorSpawner_C')",
            246,
        ),
    ];
    for (sql, expected) in cases {
        assert_eq!(number(pool, sql).await, expected, "{sql}");
    }
}

async fn events(pool: &PgPool) {
    let cases: [(&str, &[&str]); 3] = [
        (
            "SELECT concat_ws(' ', event_id, code, module, coalesce(zone_id::text, '-'), run_mode, is_enabled::text, row_status) \
             FROM content.event_definition ORDER BY event_id DESC",
            &[
                "-1 thunderbreath_time_boss_isle boss_time 6000 attach true guessed",
                "-2 thunderbreath_time_boss_classic boss_time 6000 attach true guessed",
                "-3 thunderbreath_time_boss_arden boss_time 6000 attach true guessed",
                "-4 boss_hour_window boss_hour_window - attach true guessed",
            ],
        ),
        // event-spawn-model.md case 2 (−1) and case 3 (−4)
        (
            "SELECT concat_ws(' ', event_id, schedule_number, kind, coalesce(start_minute_of_day::text, '-'), \
                 coalesce(random_delay_maximum_minutes::text, '-'), channel_scope, missed_start, \
                 coalesce(missed_grace_minutes::text, '-'), is_enabled::text) \
             FROM content.event_schedule ORDER BY event_id DESC, schedule_number",
            &[
                // K411 (21): only 23:00, at any minute of that hour (official guide F 16931)
                "-1 1 daily 540 10 main run_if_within 59 false",
                "-1 2 daily 1020 12 main run_if_within 59 false",
                "-1 3 daily 1380 60 main run_if_within 59 true",
                "-2 1 daily 1380 60 main run_if_within 59 true",
                "-3 1 daily 1380 60 main run_if_within 59 true",
                "-4 1 window - - main skip - false",
            ],
        ),
        (
            "SELECT concat_ws(' ', event_id, spawn_group_code, action, despawn_on_end::text) \
             FROM content.event_spawn ORDER BY event_id DESC, spawn_group_code",
            &[
                "-1 L_IsleOfConquest_Revize/time_boss_09 add false",
                "-1 L_IsleOfConquest_Revize/time_boss_17 add false",
                "-1 L_IsleOfConquest_Revize/time_boss_23 add false",
                "-2 L_DeathValleyClassic/time_boss_23 add false",
                "-3 L_65LVLMap/time_boss_23 add false",
            ],
        ),
    ];
    for (sql, expected) in cases {
        let found = texts(pool, sql).await;
        let found: Vec<&str> = found
            .iter()
            .map(String::as_str)
            .take(expected.len())
            .collect();
        assert_eq!(found, expected, "{sql}");
    }
    // the three hour-window links of event −4
    assert_eq!(
        number(pool, "SELECT count(*) FROM content.event_spawn WHERE event_id = -4 AND spawn_group_code LIKE '%/hour_window'").await,
        3
    );
    // time-boss and hour-window groups have no zone link; every level group has one, and so has the group of
    // Death Valley's skill book bosses, on channels 1 and 2 (K302 (4))
    assert_eq!(
        number(pool, "SELECT count(*) FROM content.zone_spawn_group WHERE spawn_group_code NOT LIKE '%/level' AND spawn_group_code <> 'L_Dorion/event_npc'").await,
        1
    );
    assert_eq!(
        texts(
            pool,
            "SELECT concat_ws(' ', g.maximum_channel_number, count(*), min(e.respawn_time_seconds), \
                 max(e.maximum_respawn_time_seconds), max(e.disappear_time_seconds)) \
             FROM content.spawn_group g JOIN content.spawn_point p USING (spawn_group_code, level_path) \
             JOIN content.spawn_point_entry e USING (level_path, slot_object_name) \
             WHERE g.spawn_group_code = 'L_IsleOfConquest_Revize/skill_book' GROUP BY g.maximum_channel_number"
        )
        .await,
        ["2 4 240 240 10"]
    );
}

async fn room_events(pool: &PgPool) {
    let cases: [(&str, &[&str]); 8] = [
        // the approved lists (K82, K83): number, code, room type, zone, levels, duration, preparation, score
        // and configuration (the room's pool draws and settings.rs; jsonb orders keys by length)
        (
            "SELECT concat_ws(' ', event_id, code, module, run_mode, coalesce(room_type::text, '-'), \
                 coalesce(zone_id::text, '-'), coalesce(minimum_level::text, '-'), coalesce(maximum_level::text, '-'), \
                 coalesce(duration_minutes::text, '-'), coalesce(preparation_minutes::text, '-'), \
                 coalesce(winning_score::text, '-'), configuration::text, row_status) \
             FROM content.event_definition WHERE event_id <= -5 ORDER BY event_id DESC",
            &[
                r#"-5 crystal_fortress_war team_war instance 4 10000 60 85 30 - 50 {"leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}, "gift_groups": [{"group": 1, "maximum_level": 69, "minimum_level": 60}, {"group": 2, "maximum_level": 79, "minimum_level": 70}, {"group": 3, "maximum_level": 85, "minimum_level": 80}], "match_groups": [{"maximum_level": 69, "minimum_level": 60}, {"maximum_level": 79, "minimum_level": 70}, {"maximum_level": 85, "minimum_level": 80}], "admits_by_ranking": true, "draw_minimum_score": 25, "forms_room_parties": true, "loser_minimum_score": 25, "is_surrender_allowed": true, "expelled_after_logouts": 3, "completion_reward_count": 3, "refuses_attack_restricted": true} guessed"#,
                r#"-6 blood_valley team_war instance 3 -1 70 85 20 - 750 {"leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}, "team_size": 160, "match_groups": [{"maximum_level": 69, "minimum_level": 60}, {"maximum_level": 79, "minimum_level": 70}, {"maximum_level": 85, "minimum_level": 80}], "is_nation_war": true, "parties_apart": true, "admits_by_ranking": true, "draw_minimum_score": 375, "loser_minimum_score": 375, "expelled_after_logouts": 3, "share_by_battle_points": true, "refuses_attack_restricted": true, "reward_minimum_share_percent": 5} guessed"#,
                "-7 lucky_draw lucky_draw attach - - 1 85 - - - {} guessed",
                r#"-8 mount_race mount_race instance 2 11000 60 85 30 - - {"finish": {"center_cm": [42962, -13044, 433], "half_extent_cm": [32, 32, 32]}, "gift_boxes": [{"center_cm": [-19758, -16918, 221], "radius_cm": 247}, {"center_cm": [-19981, -7707, 221], "radius_cm": 247}, {"center_cm": [-19132, 5012, 221], "radius_cm": 247}, {"center_cm": [-11004, 19727, 263], "radius_cm": 247}, {"center_cm": [2731, 16791, 263], "radius_cm": 247}, {"center_cm": [13307, 20893, 263], "radius_cm": 247}, {"center_cm": [19771, 14538, 240], "radius_cm": 247}, {"center_cm": [15958, -4052, 241], "radius_cm": 247}, {"center_cm": [7353, -4052, 241], "radius_cm": 247}, {"center_cm": [43389, -700, 228], "radius_cm": 247}, {"center_cm": [28661, 17451, -1923], "radius_cm": 247}, {"center_cm": [38388, 23272, -1941], "radius_cm": 247}], "gift_items": [660001110, 660001180, 660001130, 660001140, 660001150, 660001120, 660001190, 660001270], "gate_wait_s": 30, "maximum_players": 20, "completion_reward_count": 3} guessed"#,
                r#"-9 inferno_temple team_war instance 5 12000 84 85 40 - 50 {"party": {"minimum_mages": 1, "minimum_priests": 1, "maximum_per_class": 2}, "temple": {"rooms": [{"team_a": "LunaskarRoom1", "team_b": "ProteanRoom1"}, {"team_a": "LunaskarRoom2", "team_b": "ProteanRoom2"}, {"team_a": "LunaskarRoom3", "team_b": "ProteanRoom3"}], "boss_point": "BossRoom", "boss_points": 100, "room_monsters": 4, "respawn_points": [{"room": 1, "team": 1, "center_cm": [19630, -51407, 20511]}, {"room": 2, "team": 1, "center_cm": [33026, -43182, 22190]}, {"room": 3, "team": 1, "center_cm": [24650, -29843, 23930]}, {"room": 1, "team": 2, "center_cm": [-12110, -8468, 20511]}, {"room": 2, "team": 2, "center_cm": [-25096, -16780, 22190]}, {"room": 3, "team": 2, "center_cm": [-16623, -29937, 23930]}]}, "leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}, "gift_groups": [{"group": 1, "maximum_level": 81, "minimum_level": 79}, {"group": 2, "maximum_level": 83, "minimum_level": 82}, {"group": 3, "maximum_level": 85, "minimum_level": 84}], "locks_market": true, "is_nation_war": true, "premium_types": [3, 4, 5, 6], "parties_by_level": true, "minimum_gear_score": 3000, "is_surrender_allowed": true, "door_interval_minutes": 10, "completion_reward_count": 3} guessed"#,
                r#"-10 deathmatch deathmatch instance 6 18000 84 85 15 1 1000 {"one_class": true, "level_path": "/Game/Maps/Deathmatch/MAP/L_DeathMatch", "character_level": 85, "maximum_players": 50, "schedule_levels": [{"character_level": 65, "schedule_number": 2}], "pool_minimum_kills": 10, "expelled_after_leaves": 3, "completion_reward_count": 3} guessed"#,
                r#"-11 sevenfold sevenfold attach - 7500 84 85 120 - - {"monument_minutes": 30, "owner_clan_minutes": 5, "owner_nation_minutes": 5, "nation_excess_percent": 20} guessed"#,
                r#"-12 snowball_war deathmatch instance 7 18501 - - 15 - 1000 {"snow_war": true, "level_path": "/Game/Maps/Deathmatch/MAP/L_SnowBall", "completion_reward_count": 3} guessed"#,
                r#"-13 abandoners_cave_dungeon dungeon instance 101 17500 - - 30 - - {"entry": {"key": {"price_gold": 10000000}}, "minimum_players": 1} guessed"#,
                r#"-14 lava_dungeon dungeon instance 101 16500 - - 30 - - {"entry": {"key": {"price_gold": 15000000}}, "minimum_players": 1} guessed"#,
                r#"-15 swamp_dungeon dungeon instance 101 17000 - - 60 - - {"entry": {"daily": 1}, "minimum_players": 1} guessed"#,
                "-16 party_arena_8v8 team_war instance - 13000 - - 10 - 100 {} guessed",
                r#"-17 clan_boss dungeon instance 201 8000 - - 30 - - {"entry": {"daily": 1}, "minimum_players": 8} guessed"#,
                r#"-18 clan_dungeon dungeon instance 105 15500 - - 60 - - {"entry": {"daily": 1}, "minimum_players": 8} guessed"#,
                // content 1020 (WP-5.1): Kaleb's Dungeon Pass (Group); Land of Despair twice a day (K411 (19))
                r#"-19 kaleb_dungeon dungeon instance 104 9000 80 - 60 - - {"entry": {"key": {"item_id": 509110002}}, "minimum_players": 8} guessed"#,
                r#"-20 solo_dungeon dungeon instance 101 15000 55 - 30 - - {"entry": {"daily": 2}, "minimum_players": 1} guessed"#,
                r#"-21 svaland_dungeon dungeon instance 103 8500 80 - 30 - - {"entry": {"daily": 1}, "minimum_players": 1} guessed"#,
                "-22 mage_tournament team_war instance - -2 - - 30 - 100 {} guessed",
                // K399 (1), content 0921: in rooms of its own on its event level of zone 5000
                r#"-23 castle_defence_war castle_war instance 1 5000 - - 60 10 - {"clan_seats": 30, "level_path": "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar", "tax_percent": 5, "hold_minutes": 30, "maximum_clans": 15, "refused_skills": [30075636], "maximum_players": 500, "tax_share_percent": 3, "maximum_tax_balance": 4000000000, "refused_on_war_objects": [30155870, 30156890, 30156982, 30159965, 30161077, 30321662, 30322646, 30322682, 30325757, 30326741]} guessed"#,
                // Phase 7: the closed Christmas rows, the bonus events (t24) and the weekly hunting race
                r#"-24 christmas seasonal attach - 7000 - - - - - {"gathering_nodes": ["Lv_1_XmasTree_C"], "basic_attack_only": [62002, 62006], "basic_attack_damage": 20} guessed"#,
                "-25 santa_death_valley boss_time attach - 6000 - - - - - {} guessed",
                "-26 santa_narungard boss_time attach - 5000 - - - - - {} guessed",
                r#"-27 new_year_experience bonus attach - - - - 36000 - - {"bonus_rate": 300, "bonus_type": 1} guessed"#,
                r#"-28 new_year_battle_points bonus attach - - - - 36000 - - {"bonus_rate": 15, "bonus_type": 3} guessed"#,
                r#"-29 new_year_gathering bonus attach - - - - 36000 - - {"bonus_rate": 20, "bonus_type": 4} guessed"#,
                r#"-30 new_year_crafting bonus attach - - - - 36000 - - {"bonus_rate": 10, "bonus_type": 5} guessed"#,
                r#"-31 bonus_experience bonus attach - - - - 60 - - {"bonus_rate": 100, "bonus_type": 1} guessed"#,
                r#"-32 bonus_gold bonus attach - - - - 60 - - {"bonus_rate": 100, "bonus_type": 2} guessed"#,
                r#"-33 bonus_battle_points bonus attach - - - - 60 - - {"bonus_rate": 100, "bonus_type": 3} guessed"#,
                r#"-34 bonus_gathering_experience bonus attach - - - - 60 - - {"bonus_rate": 100, "bonus_type": 4} guessed"#,
                r#"-35 bonus_crafting_experience bonus attach - - - - 60 - - {"bonus_rate": 100, "bonus_type": 5} guessed"#,
                r#"-36 weekly_hunting_race hunting_race attach - - - - 10070 - - {"levels_below": 10, "minimum_kills": 500, "minimum_level": 60} guessed"#,
                // Phase 9: the first Collection Race Plus (content 0910, K391 (1)) and the Five Clan crystal (content
                // 0912, K394; its rules of content 0913 and 0985: the first clan of each nation, no death limit, the
                // boss's delay, respawn and group, no preparation minutes; content 1045 (BATCH24-Q, K410): the skills
                // the fight refuses, Bloodlust and the Stealth Potion)
                r#"-104 dorion_collection_race collection_race attach - - - - 10070 - - {"scenario_id": 1} guessed"#,
                r#"-105 five_clan_crystal five_clan attach - 2500 - - 60 - - {"bases": [{"town": "PlayerTown_C_1", "arena": "FiveClansTownArena_C_1", "yaw_deg": -20, "center_cm": [65501, 40530, -19850], "half_extent_cm": [8706, 5788, 21416]}, {"town": "PlayerTown_C_3", "arena": "FiveClansTownArena_C_2", "yaw_deg": 0, "center_cm": [44460, 27180, -19850], "half_extent_cm": [5550, 8635, 12090]}, {"town": "PlayerTown_C_5", "arena": "FiveClansTownArena_C_3", "yaw_deg": 20, "center_cm": [25710, 40500, -19820], "half_extent_cm": [11219, 5147, 27663]}, {"town": "PlayerTown_C_7", "arena": "FiveClansTownArena_C_5", "yaw_deg": 20, "center_cm": [37369, 65540, -19850], "half_extent_cm": [7721, 9444, 27647]}, {"town": "PlayerTown_C_9", "arena": "FiveClansTownArena_C_7", "yaw_deg": -45, "center_cm": [60010, 62240, -19818], "half_extent_cm": [5783, 8471, 11345]}], "out_hours": 5, "clan_seats": 5, "boss_npc_id": 21005, "maximum_clans": 5, "nation_places": 1, "crystal_losses": 3, "crystal_npc_id": 4317, "refused_skills": [30075636, 30159965, 30161077, 30325757, 30326741], "boss_spawn_group": "L_ClanBoss_5v5/titan_boss", "dead_out_seconds": 120, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "closed_below_percent": 50, "last_clan_below_percent": 20} guessed"#,
                // K410 (16), content 0971: Death Valley's Deathmatch mode, an attached death match without a schedule
                r#"-110 death_valley_deathmatch deathmatch attach - 6000 - - - - - {"open_zone": true, "level_path": "/Game/Maps/DeathValley/L_IsleOfConquest_Revize", "character_level": 85} guessed"#,
            ],
        ),
        // battle points to register: Blood Valley alone (client calendar text)
        (
            "SELECT concat_ws(' ', event_id, minimum_battle_point) FROM content.event_definition \
             WHERE minimum_battle_point IS NOT NULL",
            &["-6 10000"],
        ),
        // the 21 calendar rows: disabled but the four of the lucky draw (K247 (1)), the six of the team wars, the two of
        // Inferno Temple and the seven of the Mount Race and the death match (K409 (4)), one per row; weekday bit =
        // EventDay − 1
        (
            "SELECT concat_ws(' ', count(*), count(*) FILTER (WHERE NOT is_enabled), count(DISTINCT calendar_event_key)) \
             FROM content.event_schedule WHERE calendar_event_key IS NOT NULL",
            &["21 2 21"],
        ),
        // K409 (10): the team wars, the Mount Race and the death match open their registration 4 minutes before the
        // start on their own schedules; the others follow the setting
        (
            "SELECT concat_ws(' ', event_id, count(*)) FROM content.event_schedule \
             WHERE registration_lead_minutes = 4 GROUP BY event_id ORDER BY event_id DESC",
            &["-5 3", "-6 3", "-8 4", "-10 4"],
        ),
        // K409 (4), (5) and (10): the Mount Race and the death match on, registration 4 minutes before the start, and the
        // death match's level 85 round at 18:00 beside the level 65 round of 17:00 (schedule 2)
        (
            "SELECT concat_ws(' ', event_id, schedule_number, kind, start_minute_of_day, \
                 coalesce(calendar_event_key, '-'), registration_lead_minutes, is_enabled::text) \
             FROM content.event_schedule WHERE event_id IN (-8, -10) ORDER BY event_id DESC, schedule_number",
            &[
                "-8 1 daily 600 MountRun 4 true",
                "-8 2 daily 900 MountRun_0 4 true",
                "-8 3 daily 1080 MountRun_1 4 true",
                "-8 4 daily 360 MountRun_2 4 true",
                "-10 1 daily 660 deathmacth 4 true",
                "-10 2 daily 1020 deathmacth_0 4 true",
                "-10 3 daily 180 deathmacth_1 4 true",
                "-10 4 daily 1080 - 4 true",
            ],
        ),
        (
            "SELECT concat_ws(' ', event_id, schedule_number, kind, coalesce(weekday_mask::text, '-'), \
                 coalesce(start_minute_of_day::text, '-'), coalesce(extract(epoch FROM start_at)::bigint::text, '-'), \
                 calendar_event_key, is_enabled::text) \
             FROM content.event_schedule WHERE event_id IN (-6, -7, -11) ORDER BY event_id DESC, schedule_number",
            &[
                "-6 1 weekly 4 1320 - BloodValley true",
                "-6 2 weekly 16 1320 - BloodValley_0 true",
                "-6 3 weekly 64 1320 - BloodValley_1 true",
                "-7 1 daily - 840 - LuckyEvent true",
                "-7 2 daily - 1140 - LuckyEvent_0 true",
                "-7 3 daily - 1260 - LuckyEvent_1 true",
                "-7 4 daily - 60 - LuckyEvent_2 true",
                "-11 1 weekly 2 1320 - Sevenfold false",
                "-11 2 weekly 64 0 - Sevenfold2 false",
            ],
        ),
        // Castle Defence War: the one dated start, 2026-01-03 21:30 UTC+3, disabled (K83); every two weeks from
        // 2027-01-09 21:30 UTC+3, switched on (K409 (6))
        (
            "SELECT concat_ws(' ', kind, extract(epoch FROM start_at)::bigint, \
                 extract(epoch FROM valid_from)::bigint, interval_minutes, is_enabled::text, missed_start) \
             FROM content.event_schedule WHERE event_id = -23 ORDER BY schedule_number",
            &[
                "once 1767465000 false skip",
                "interval 1799519400 20160 true skip",
            ],
        ),
        // Titan's Arena: every two weeks from Saturday 16 Jan 2027 21:30 UTC+3 (1800124200), the Saturday between the
        // castle war's (K410 (15)); off: officially closed since PN 13.0.0 (content 0985)
        (
            "SELECT concat_ws(' ', kind, extract(epoch FROM valid_from)::bigint, interval_minutes, is_enabled::text) \
             FROM content.event_schedule WHERE event_id = -105",
            &["interval 1800124200 20160 false"],
        ),
    ];
    for (sql, expected) in cases {
        assert_eq!(texts(pool, sql).await, expected, "{sql}");
    }
}

async fn rewards(pool: &PgPool) {
    let per_event = texts(
        pool,
        "SELECT event_id || ':' || count(*) || ':' || count(*) FILTER (WHERE result <> 'any') || ':' \
             || count(*) FILTER (WHERE minimum_rank IS NOT NULL) || ':' || count(*) FILTER (WHERE drop_rate IS NOT NULL) \
         FROM content.event_completion_reward GROUP BY event_id ORDER BY event_id DESC",
    )
    .await;
    // event:rows:result:placement:pool
    assert_eq!(
        per_event,
        [
            "-5:29:24:0:5",
            "-6:6:6:0:0",
            "-8:15:0:10:5",
            "-9:32:27:0:5",
            "-10:15:0:10:5",
            "-12:15:0:10:5",
            "-13:3:3:0:0",
            "-14:3:3:0:0",
            "-15:3:3:0:0",
            "-36:3:0:3:0",
        ]
    );
    let cases: [(&str, &[&str]); 5] = [
        // event_completion_reward.md section 6
        (
            "SELECT concat_ws(' ', reward_number, result, item_id, amount, row_status) FROM content.event_completion_reward \
             WHERE event_id = -6 AND result = 'win' ORDER BY reward_number",
            &["1 win 385054000 2 verified", "2 win 900004000 100 verified"],
        ),
        (
            "SELECT concat_ws(' ', item_id, amount, drop_rate, rune_details->'Slot1'->>'SlotType') \
             FROM content.event_completion_reward WHERE event_id = -5 AND item_id = 389020000",
            &["389020000 250 2000 ERuinType::LOCK"],
        ),
        (
            "SELECT concat_ws(' ', reward_number, result, minimum_rank, maximum_rank, item_id, amount) \
             FROM content.event_completion_reward WHERE event_id = -10 AND minimum_rank = 1",
            &["1 any 1 1 508150104 2"],
        ),
        // Inferno: group n = difficulty n − 1 (decision 3); gear-score brackets, the last one open
        (
            "SELECT concat_ws(' ', gift_group, difficulty, count(*)) FROM content.event_completion_reward \
             WHERE event_id = -9 AND gift_group IS NOT NULL GROUP BY gift_group, difficulty ORDER BY gift_group",
            &["1 0 6", "2 1 6", "3 2 6"],
        ),
        (
            "SELECT concat_ws(' ', minimum_gear_score, coalesce(maximum_gear_score::text, 'open'), count(*)) \
             FROM content.event_completion_reward WHERE event_id = -9 AND minimum_gear_score IS NOT NULL \
             GROUP BY minimum_gear_score, maximum_gear_score ORDER BY minimum_gear_score",
            &["5000 6000 3", "6001 7000 3", "7001 open 3"],
        ),
    ];
    for (sql, expected) in cases {
        assert_eq!(texts(pool, sql).await, expected, "{sql}");
    }
    // K88/K90: the class-default runes read through their icon (Epic, Common, Rare Rune), guessed
    assert_eq!(
        texts(
            pool,
            "SELECT string_agg(concat_ws(' ', event_id, reward_number, result, item_id, row_status), ', ' \
                 ORDER BY event_id DESC, reward_number) FROM content.event_completion_reward \
             WHERE event_id IN (-13, -14, -15) AND row_basis LIKE '%is no item; icon = number / 10 = %'",
        )
        .await,
        ["-13 1 win 508150103 guessed, -13 2 lose 508150101 guessed, -13 3 draw 508150102 guessed, \
          -14 1 win 508150103 guessed, -14 2 lose 508150101 guessed, -14 3 draw 508150102 guessed, \
          -15 1 win 508150103 guessed, -15 2 lose 508150101 guessed, -15 3 draw 508150102 guessed"]
    );
    // K90: the lose rune's evidence (8 carriers of icon 70110030, one of the rune kind)
    assert_eq!(
        number(
            pool,
            "SELECT count(*) FROM content.event_completion_reward WHERE item_id = 508150101 AND result = 'lose'              AND row_basis LIKE '%is carried by 8 items; only 508150101 has kind 97%Basic Rune%'",
        )
        .await,
        3
    );
}

/// A database seeded before Phase 4 Task 39: content/0140 takes the unchanged reward rows of the player
/// guide away, keeps every one the operator changed, and gives the texts of the events their new source.
async fn the_guides_rows_leave_a_seeded_database(pool: &PgPool) {
    const MIGRATION: &str =
        include_str!("../../../migrations/content/0140_event_rewards_without_source.sql");
    let clean = fingerprints(pool).await;
    // The rows as the old seed wrote them; item numbers of other events stand for the guide's.
    exec(
        pool,
        "INSERT INTO content.event_completion_reward (event_id, reward_number, result, item_id, amount, \
             duration, remaining_rental_time, expiration_time, flag, row_status, row_basis) \
         SELECT e.event_id, n, 'win', item, 1, 0, 0, 0, 0, 'guessed', \
             'K83 research: the room gives item ' || item || ' (as a win row, amount 1: the operator corrects both); a page' \
         FROM content.event_definition e, \
             (VALUES (1, 508150101), (2, 508150102), (3, 508150103), (4, 385054000), (5, 385053000)) AS r (n, item) \
         WHERE e.code IN ('party_arena_8v8', 'clan_boss', 'kaleb_dungeon', 'svaland_dungeon'); \
         UPDATE content.event_completion_reward SET amount = 3 WHERE event_id = -19 AND reward_number = 1; \
         UPDATE content.event_completion_reward SET item_id = 385055000 WHERE event_id = -19 AND reward_number = 2; \
         UPDATE content.event_completion_reward SET is_enabled = false WHERE event_id = -19 AND reward_number = 3; \
         UPDATE content.event_completion_reward SET row_basis = 'operator' WHERE event_id = -19 AND reward_number = 4;",
    )
    .await;
    assert_eq!(
        number(
            pool,
            // the K83 events -16 to -23; the hunting race (-36) has prizes of its own (K247 (3))
            "SELECT count(*) FROM content.event_completion_reward WHERE event_id BETWEEN -23 AND -16"
        )
        .await,
        20,
        "vacuum guard"
    );
    exec(
        pool,
        // The old seed's text stood where the source stands now, before the settings' text: the four researched
        // events had it in place of their source, 8v8 and the clan boss at the end of a K83 text.
        "UPDATE content.event_definition SET row_basis = \
             regexp_replace(row_basis, '; researched \\(guessed\\): .*?(?=; settings:|$)', \
                            '; researched (guessed): riserehberi page, drop list') \
             WHERE code IN ('kaleb_dungeon', 'solo_dungeon', 'svaland_dungeon', 'castle_defence_war'); \
         UPDATE content.event_definition SET row_basis = \
             regexp_replace(row_basis, '^K77/K82: ', 'K83: ') || '; researched (guessed): riserehberi page, drop list' \
             WHERE code IN ('party_arena_8v8', 'clan_boss'); \
         UPDATE content.event_schedule SET row_basis = \
             regexp_replace(row_basis, 'seeded disabled; .*$', 'seeded disabled; riserehberi page') WHERE kind = 'once';",
    )
    .await;
    exec(pool, MIGRATION).await;
    assert_eq!(
        texts(
            pool,
            // The K83 events only: the hunting race (-36) keeps prizes of its own (K247 (3)).
            "SELECT concat_ws(' ', event_id, reward_number) FROM content.event_completion_reward \
             WHERE event_id BETWEEN -23 AND -16 ORDER BY event_id DESC, reward_number",
        )
        .await,
        ["-19 1", "-19 2", "-19 3", "-19 4"],
        "only what the operator changed is left"
    );
    exec(
        pool,
        "DELETE FROM content.event_completion_reward WHERE event_id = -19",
    )
    .await;
    assert_eq!(
        fingerprints(pool).await,
        clean,
        "as a new database is seeded"
    );
}

async fn second_run_writes_nothing(pool: &PgPool) {
    let before = fingerprints(pool).await;
    let report = run(pool).await;
    assert!(report.matches(), "{report}");
    assert_blocked(&report);
    for (t, (table, rows)) in report.tables.iter().zip(FIRST_RUN) {
        assert_eq!(
            (t.table, t.seed_rows, t.same, t.inserted),
            (table, rows, rows, 0)
        );
    }
    assert_eq!(fingerprints(pool).await, before);
}

/// Switched on, moved by nobody: after another run the two are what they were (K219 (4)).
async fn a_seed_run_keeps_the_event_npcs(pool: &PgPool) {
    let rows = "SELECT concat_ws(' ', slot_object_name, e.npc_id, p.is_enabled::text, p.position_x, p.position_y) \
         FROM content.spawn_point p JOIN content.spawn_point_entry e USING (level_path, slot_object_name) \
         WHERE p.spawner_class = 'server' ORDER BY slot_object_name";
    let off = [
        "EventNpc_Darcia 8100 false -110796 -3978",
        "EventNpc_Ramazan 8325 false -110717 -4267",
    ];
    assert_eq!(texts(pool, rows).await, off);
    let switch = |on: bool| {
        format!(
            "UPDATE content.spawn_point SET is_enabled = {on} WHERE slot_object_name = 'EventNpc_Ramazan'"
        )
    };
    exec(pool, &switch(true)).await;
    let report = run(pool).await;
    assert!(report.matches(), "{report}");
    let on = off.map(|row| match row.contains("Ramazan") {
        true => row.replace("false", "true"),
        false => row.to_owned(),
    });
    assert_eq!(texts(pool, rows).await, on);
    exec(pool, &switch(false)).await;
}

async fn operator_edits_survive_and_are_reported(pool: &PgPool) {
    // operator values: a point moved to a group of its own, a shout, a disabled schedule
    exec(
        pool,
        "INSERT INTO content.spawn_group (spawn_group_code, level_path, description, row_status, row_basis) \
             VALUES ('L_Narungard/operator', '/Game/Maps/Narungard/L_Narungard', 'Christmas', 'guessed', 'operator'); \
         UPDATE content.spawn_point SET spawn_group_code = 'L_Narungard/operator' \
             WHERE level_path = '/Game/Maps/Narungard/L_Narungard' AND slot_object_name = 'BossBloodspiller_0'; \
         UPDATE content.spawn_point_entry SET announce_spawn = true \
             WHERE level_path = '/Game/Maps/Narungard/L_Narungard' AND slot_object_name = 'BossBloodspiller_0'; \
         UPDATE content.event_schedule SET is_enabled = false WHERE event_id = -2;",
    )
    .await;
    let before = fingerprints(pool).await;
    let report = run(pool).await;
    assert!(report.tables.iter().all(TableOutcome::matches), "{report}");
    assert_eq!(fingerprints(pool).await, before);
    // copied columns: an observed monster, a deleted location, a renumbered event
    exec(
        pool,
        "UPDATE content.spawn_point_entry SET npc_id = 52022, row_status = 'observed', row_basis = 'official server' \
             WHERE level_path = '/Game/Maps/Dorion/L_Dorion' AND slot_object_name = 'Azurak'; \
         DELETE FROM content.spawn_point_location \
             WHERE level_path = '/Game/Maps/Narungard/L_Narungard' AND slot_object_name = 'BossBloodspiller_0' AND location_number = 2; \
         INSERT INTO content.event_definition (event_id, code, name, module, room_type, zone_id, run_mode, \
             minimum_level, maximum_level, duration_minutes, winning_score, priority, rule_override, \
             configuration, configuration_version, row_status, row_basis) \
             SELECT 9001, code || '_moving', name, module, room_type, zone_id, run_mode, minimum_level, \
                 maximum_level, duration_minutes, winning_score, priority, rule_override, configuration, \
                 configuration_version, 'observed', 'official number' FROM content.event_definition WHERE event_id = -3; \
         UPDATE content.event_schedule SET event_id = 9001 WHERE event_id = -3; \
         UPDATE content.event_spawn SET event_id = 9001 WHERE event_id = -3; \
         DELETE FROM content.event_definition WHERE event_id = -3; \
         UPDATE content.event_definition SET code = 'thunderbreath_time_boss_arden' WHERE event_id = 9001;",
    )
    .await;
    let before = fingerprints(pool).await;
    let report = run(pool).await;
    assert!(!report.matches());
    assert_eq!(
        fingerprints(pool).await,
        before,
        "the seed changed or wrote a row"
    );
    let entries = report.table("content.spawn_point_entry").unwrap();
    assert_eq!(
        entries.different,
        ["/Game/Maps/Dorion/L_Dorion:Azurak entry 0: npc_id: table 52022, seed 52021"]
    );
    let locations = report.table("content.spawn_point_location").unwrap();
    assert_eq!(
        locations.missing,
        ["/Game/Maps/Narungard/L_Narungard:BossBloodspiller_0 location 2"]
    );
    // the renumbered event is the same event: its rows are compared under 9001, nothing is new; every event of
    // FIRST_RUN is the same (24 with Death Valley's Deathmatch mode, -110, K410 (16), content 0971)
    let events = report.table("content.event_definition").unwrap();
    assert_eq!((events.same, events.inserted), (24, 0));
    assert!(report.tables.iter().all(|t| t.inserted == 0), "{report}");
    assert_blocked(&report);
    assert!(report.removed.is_empty());
}

#[tokio::test]
async fn the_seed_refuses_a_database_without_the_imported_npc_list() {
    let db = TestDb::pooled().await;
    let error = run_level_spawner(db.pool(), &options()).await.unwrap_err();
    assert!(
        matches!(&error, SeedError::NotImported(tables) if tables == &[
            "content.npc_template is not imported",
            "content.item is not imported",
            "content.event_calendar is not imported",
        ]),
        "{error}"
    );
    // the refused run writes nothing: only the rows of the migrations ([`MIGRATED`]) are there
    for (table, _) in FIRST_RUN {
        assert_eq!(
            number(db.pool(), &format!("SELECT count(*) FROM {table}")).await,
            i64::try_from(migrated(table)).unwrap() + beside_the_seed(table) + event_npcs(table),
            "{table}"
        );
    }
}

/// Content 0922: a database whose spawn tables were seeded from the export of build 2026-12-04 takes the seed of level
/// export v11 (build 2026-12-23), which `level-spawner` never writes over a row. Lunaskar Kingdom's level group names the
/// REMAKE package its zone loads, and the old package's spawners go (the next seed writes the new level's); a spawner
/// whose filter class the new export changed takes the seed's parameters, and moved spawners and point-list locations
/// the seed's positions. A row the operator changed is not touched. Vacuum guard: the old rows stand before.
#[tokio::test]
async fn a_database_seeded_before_takes_the_seed_of_level_export_v11() {
    const MIGRATION: &str = include_str!("../../../migrations/content/0922_spawn_seed_v11.sql");
    const OLD: &str = "/Game/Maps/LunaskarKingdomNew/L_LunaskarKingdomNew";
    const NEW: &str = "/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew";
    const ARDEN: &str = "/Game/Maps/ArdenValley/L_65LVLMap";
    const CAVE: &str = "/Game/Maps/AbondenersCave/MAP/L_AbondenersCaveDungeon";
    const HAGARD: &str = "/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew";
    let db = TestDb::pooled().await;
    let pool = db.pool();
    let recast = r#"{"navigation_filter_class": "RecastFilter_UseDefaultArea"}"#;
    exec(
        pool,
        &format!(
            "INSERT INTO content.spawn_group (spawn_group_code, level_path, description, row_status, row_basis) VALUES \
             ('L_LunaskarKingdomNew/level', '{OLD}', 'spawners', 'guessed', 'seed'), \
             ('L_65LVLMap/level', '{ARDEN}', 'spawners', 'guessed', 'seed'), \
             ('L_AbondenersCaveDungeon/level', '{CAVE}', 'spawners', 'guessed', 'seed'), \
             ('L_HagardCastleNew/level', '{HAGARD}', 'spawners', 'guessed', 'seed'); \
             INSERT INTO content.zone_spawn_group (zone_id, spawn_group_code, level_path, row_status, row_basis) VALUES \
             (2000, 'L_LunaskarKingdomNew/level', '{OLD}', 'guessed', 'seed'); \
             INSERT INTO content.spawn_point (level_path, slot_object_name, spawn_group_code, spawner_class, position_x, \
             position_y, position_z, parameters, row_status, row_basis) VALUES \
             ('{OLD}', 'AngryCrab1_87', 'L_LunaskarKingdomNew/level', 'boss', 0, 0, 0, '{recast}', 'guessed', 'seed'), \
             ('{ARDEN}', 'Deathlord1', 'L_65LVLMap/level', 'field_slot', 0, 0, 0, '{recast}', 'guessed', 'seed'), \
             ('{ARDEN}', 'Deathlord2', 'L_65LVLMap/level', 'field_slot', 0, 0, 0, '{{\"navigation_filter_class\": \"Mine\"}}', \
              'guessed', 'operator'), \
             ('{CAVE}', 'Slot8_0', 'L_AbondenersCaveDungeon/level', 'field_slot', 1176.9677, 1534.0842, 255.79688, '{{}}', \
              'guessed', 'seed'), \
             ('{HAGARD}', 'PortalTimeSpawner_C_1', 'L_HagardCastleNew/level', 'boss', 0, 0, 0, '{{}}', 'guessed', 'seed'); \
             INSERT INTO content.spawn_point_location (level_path, slot_object_name, location_number, position_x, position_y, \
             position_z, radius, row_status, row_basis) VALUES \
             ('{OLD}', 'AngryCrab1_87', 0, 0, 0, 0, 0, 'guessed', 'seed'), \
             ('{HAGARD}', 'PortalTimeSpawner_C_1', 11, 0, -30553.746, 104.61567, 0, 'guessed', 'seed')"
        ),
    )
    .await;
    assert_eq!(
        seeded_state(pool).await,
        [
            format!("group {OLD}"),
            format!("link 2000 {OLD}"),
            r#"point AngryCrab1_87 0 0 0 {"navigation_filter_class": "RecastFilter_UseDefaultArea"}"#.to_owned(),
            r#"point Deathlord1 0 0 0 {"navigation_filter_class": "RecastFilter_UseDefaultArea"}"#.to_owned(),
            r#"point Deathlord2 0 0 0 {"navigation_filter_class": "Mine"}"#.to_owned(),
            "point PortalTimeSpawner_C_1 0 0 0 {}".to_owned(),
            "point Slot8_0 1176.9677 1534.0842 255.79688 {}".to_owned(),
            "location AngryCrab1_87 0 0 0".to_owned(),
            "location PortalTimeSpawner_C_1 11 -30553.746 104.61567".to_owned(),
        ],
        "vacuum guard: the rows of the older seed"
    );
    exec(pool, MIGRATION).await;
    assert_eq!(
        seeded_state(pool).await,
        [
            format!("group {NEW}"),
            format!("link 2000 {NEW}"),
            r#"point Deathlord1 0 0 0 {"navigation_filter_class": "SpawnAreaFilter_C"}"#.to_owned(),
            r#"point Deathlord2 0 0 0 {"navigation_filter_class": "Mine"}"#.to_owned(),
            "point PortalTimeSpawner_C_1 0 0 0 {}".to_owned(),
            "point Slot8_0 1151.9677 489.08423 20.314062 {}".to_owned(),
            "location PortalTimeSpawner_C_1 11 -30043.746 1164.6157".to_owned(),
        ]
    );
}

/// What [`a_database_seeded_before_takes_the_seed_of_level_export_v11`] looks at: Lunaskar Kingdom's level group and zone
/// link, and the test's spawners and locations.
async fn seeded_state(pool: &PgPool) -> Vec<String> {
    texts(
        pool,
        "SELECT line FROM ( \
               SELECT 1 AS part, 'group ' || level_path AS line FROM content.spawn_group \
                 WHERE spawn_group_code = 'L_LunaskarKingdomNew/level' \
               UNION ALL SELECT 2, 'link ' || zone_id || ' ' || level_path FROM content.zone_spawn_group \
                 WHERE spawn_group_code = 'L_LunaskarKingdomNew/level' \
               UNION ALL SELECT 3, 'point ' || slot_object_name || ' ' || position_x || ' ' || position_y || ' ' \
                 || position_z || ' ' || parameters::text FROM content.spawn_point \
                 WHERE row_basis IN ('seed', 'operator') \
               UNION ALL SELECT 4, 'location ' || slot_object_name || ' ' || location_number || ' ' || position_y \
                 || ' ' || position_z FROM content.spawn_point_location WHERE row_basis = 'seed' \
             ) AS rows ORDER BY part, line",
    )
    .await
}
