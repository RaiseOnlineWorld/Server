//! Behaviour of the game-table constraints of group 14h (section 3 of `event_run.md`, `event_room_run.md`,
//! `character_event_room.md`, `event_state.md`, `character_event_ban.md`, `character_dungeon_entry.md`).
//! The keys to `game.character` (14a) are real; a character needs the 14a content tables, imported from
//! the real snapshot, and a dungeon entry the 14g `content.dungeon` (cross-group migration game 0010,
//! ruling P64; also imported).

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::run_import;

use super::common::{count, exec, texts, violated};
use super::{
    CHECK, FOREIGN_KEY, GENERATED_ALWAYS, RESTRICT, UNIQUE, expect, insert, referred_options,
};

/// A placeholder in the form of an argon2id PHC string; not the hash of any password.
const HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHQ$aGFzaGhhc2hoYXNo";
const HERO: &str = "(SELECT character_id FROM game.character WHERE name = 'Hero_1')";
const OTHER: &str = "(SELECT character_id FROM game.character WHERE name = 'Hero_2')";
/// A character id that no character has (identities start at 1).
const NOBODY: &str = "2000000000";

/// A level-1 warrior of nation 1 (race 8, class 106; class_start.md section 6) of account `ali`.
fn character(name: &str, slot: i32) -> String {
    format!(
        "INSERT INTO game.character (account_id, slot, name, nation, race, class, health, mana, strength, stamina, \
         dexterity, intelligence, charisma, stat_points, skill_point0, zone_id, position_x, position_y, position_z, \
         rotation_yaw, skin_color_index, eye_index, hair_index, hair_color, eye_color, lip_edge_color, lip_center_color, \
         eye_shadow_color, eyelash_color, head_tattoo_image_index, tattoo_color, mask_scalar, fade_distance, morph_array) \
         VALUES ((SELECT account_id FROM game.account WHERE login_name = 'ali'), {slot}, '{name}', 1, 8, 106, 41, 21, 70, 70, \
         60, 50, 40, 10, 0, 7000, -103610, -2891, -57, 0, 0, 0, 0, -1, 0, 0, 0, 0, 0, 255, 0, 16, 1, decode(repeat('00', 123), 'hex'))"
    )
}

/// A migrated database with the 14a content tables and 14g `content.dungeon` imported, two characters
/// and the events of the
/// model's cases 4 (Blood Valley, exclusive group `pvp_event`, one weekly schedule) and 6 (bonus).
async fn prepared() -> TestDb {
    let db = TestDb::pooled().await;
    let (_dir, options) =
        referred_options(&["level_exp", "class_coefficient", "class_start", "dungeon"]);
    run_import(db.pool(), &options).await.unwrap();
    exec(
        db.pool(),
        &format!(
            "INSERT INTO game.account (login_name, password_hash, nation) VALUES ('ali', '{HASH}', 1); {}; {};\n\
             INSERT INTO content.event_definition (event_id, code, name, module, room_type, run_mode, priority, \
             exclusive_group, rule_override, configuration, configuration_version, row_status, row_basis) VALUES \
             (-101, 'blood_valley', 'Blood Valley', 'team_war', 3, 'instance', 0, 'pvp_event', '{{}}', '{{}}', 1, 'guessed', 'case 4'), \
             (-103, 'dorion_experience_weekend', 'EXP Weekend', 'bonus', NULL, 'attach', 10, NULL, '{{}}', '{{}}', 1, 'guessed', 'case 6');\n\
             INSERT INTO content.event_schedule (event_id, schedule_number, kind, weekday_mask, start_minute_of_day, \
             channel_scope, missed_start, row_status, row_basis) VALUES (-101, 1, 'weekly', 4, 1320, 'all', 'skip', 'guessed', 'case 4')",
            character("Hero_1", 0),
            character("Hero_2", 1),
        ),
    )
    .await;
    assert_eq!(count(db.pool(), "game.character").await, 2);
    db
}

/// A run; `set` = `column = value` pairs over an admin run of the bonus event.
fn run(set: &[(&str, &str)]) -> String {
    let columns: Vec<(&str, String)> = vec![
        ("event_id", "-103".to_owned()),
        ("trigger", "'admin'".to_owned()),
        ("requested_by", "'operator'".to_owned()),
        ("state", "2".to_owned()),
        ("updated_at", "now()".to_owned()),
    ];
    insert("game.event_run", columns, set)
}

const SCHEDULED: [(&str, &str); 6] = [
    ("event_id", "-101"),
    ("schedule_number", "1"),
    ("planned_start_at", "'2026-12-09T22:00:00+03:00'"),
    ("trigger", "'schedule'"),
    ("requested_by", "NULL"),
    ("exclusive_group", "'pvp_event'"),
];

async fn runs_refuse_what_the_documents_forbid(pool: &PgPool) {
    // case 4: one scheduled occurrence of Blood Valley
    expect(pool, &run(&SCHEDULED), None).await;
    // the same occurrence never starts twice, also after a crash closed the first run
    exec(
        pool,
        "UPDATE game.event_run SET ended_at = now(), end_reason = 'server_stop', state = 10 WHERE event_id = -101",
    )
    .await;
    expect(pool, &run(&SCHEDULED), Some(UNIQUE)).await;
    // a run of the exclusive group while another one is active
    expect(
        pool,
        &run(&[("event_id", "-101"), ("exclusive_group", "'pvp_event'")]),
        None,
    )
    .await;
    expect(
        pool,
        &run(&[("event_id", "-101"), ("exclusive_group", "'pvp_event'")]),
        Some(UNIQUE),
    )
    .await;
    // many runs of one event without an exclusive group (dungeon rooms, bonus runs)
    expect(pool, &run(&[]), None).await;
    expect(pool, &run(&[]), None).await;
    let refused: Vec<(Vec<(&str, &str)>, &str)> = vec![
        (vec![("trigger", "'schedule'")], CHECK),
        (vec![("event_id", "-101"), ("schedule_number", "1")], CHECK),
        (vec![("trigger", "'cron'")], CHECK),
        (vec![("ended_at", "now()")], CHECK),
        (vec![("end_reason", "'stopped'")], CHECK),
        (
            vec![
                ("started_at", "'2026-12-09T22:00:00Z'"),
                ("ended_at", "'2026-12-09T21:00:00Z'"),
                ("end_reason", "'completed'"),
            ],
            CHECK,
        ),
        (
            vec![
                ("trigger", "'schedule'"),
                ("schedule_number", "2"),
                ("requested_by", "NULL"),
            ],
            FOREIGN_KEY,
        ),
        (vec![("event_id", "-999")], FOREIGN_KEY),
        (vec![("event_run_id", "77")], GENERATED_ALWAYS),
    ];
    // vacuum guard: every refusal case of the list runs
    assert_eq!(refused.len(), 9);
    for (set, code) in &refused {
        expect(pool, &run(set), Some(code)).await;
    }
    // a run names only a zone of content.zone_definition (game 0010, P64); zone 21 is none
    assert_eq!(
        violated(pool, &run(&[("zone_id", "21")])).await.as_deref(),
        Some("event_run_zone_id_fkey")
    );
    // ids come from the database
    assert_eq!(
        texts(
            pool,
            "SELECT bool_and(event_run_id > 0)::text FROM game.event_run"
        )
        .await,
        ["true"]
    );
}

/// The active occurrence of Blood Valley (`runs_refuse_what_the_documents_forbid` leaves one).
const OCCURRENCE: &str =
    "(SELECT event_run_id FROM game.event_run WHERE event_id = -101 AND ended_at IS NULL)";

/// A room; `set` = `column = value` pairs over room 1 of the active occurrence of Blood Valley.
fn room_run(set: &[(&str, &str)]) -> String {
    let columns: Vec<(&str, String)> = vec![
        ("event_run_id", OCCURRENCE.to_owned()),
        ("event_id", "-101".to_owned()),
        ("zone_id", "18000".to_owned()),
        ("room_id", "1".to_owned()),
        ("opened_by", "'match'".to_owned()),
        ("state", "0".to_owned()),
    ];
    insert("game.event_room_run", columns, set)
}

async fn rooms_refuse_what_the_documents_forbid(pool: &PgPool) {
    // two rooms of one occurrence, and two rooms of players without one
    expect(pool, &room_run(&[]), None).await;
    expect(pool, &room_run(&[("room_id", "2")]), None).await;
    for number in ["1", "2"] {
        let opened = [
            ("event_run_id", "NULL"),
            ("event_id", "-103"),
            ("zone_id", "9000"),
            ("room_id", number),
            ("difficulty", "1"),
            ("opened_by", "'player'"),
        ];
        expect(pool, &room_run(&opened), None).await;
    }
    // the number of an open room is taken; it is free again when the room has ended
    expect(pool, &room_run(&[("room_id", "2")]), Some(UNIQUE)).await;
    exec(
        pool,
        "UPDATE game.event_room_run SET ended_at = now(), end_reason = 'server_stop' WHERE zone_id = 18000 AND room_id = 2",
    )
    .await;
    expect(pool, &room_run(&[("room_id", "2")]), None).await;
    let refused: Vec<(Vec<(&str, &str)>, &str)> = vec![
        (vec![("room_id", "3"), ("opened_by", "'schedule'")], CHECK),
        (vec![("room_id", "3"), ("difficulty", "-1")], CHECK),
        (vec![("room_id", "3"), ("ended_at", "now()")], CHECK),
        (vec![("room_id", "3"), ("end_reason", "'stopped'")], CHECK),
        (
            vec![
                ("room_id", "3"),
                ("started_at", "'2026-12-09T22:00:00Z'"),
                ("ended_at", "'2026-12-09T21:00:00Z'"),
                ("end_reason", "'completed'"),
            ],
            CHECK,
        ),
        // the occurrence is one of another event; an unknown event, zone
        (vec![("room_id", "3"), ("event_id", "-103")], FOREIGN_KEY),
        (
            vec![
                ("room_id", "3"),
                ("event_run_id", "NULL"),
                ("event_id", "-999"),
            ],
            FOREIGN_KEY,
        ),
        (vec![("room_id", "3"), ("zone_id", "21")], FOREIGN_KEY),
        (vec![("event_room_run_id", "77")], GENERATED_ALWAYS),
    ];
    // vacuum guard: every refusal case of the list runs
    assert_eq!(refused.len(), 9);
    for (set, code) in &refused {
        expect(pool, &room_run(set), Some(code)).await;
    }
}

fn room(character: &str, run_event: i32, event: i32) -> String {
    format!(
        "INSERT INTO game.character_event_room (character_id, event_room_run_id, old_zone_id, room_id, event_id, room_type, \
         team_number, pvp_gold, entered_at, entry_charge) VALUES ({character}, (SELECT event_room_run_id FROM game.event_room_run \
         WHERE event_id = {run_event} AND ended_at IS NULL ORDER BY event_room_run_id LIMIT 1), 7000, 1, {event}, 3, 1, 0, now(), 'free')"
    )
}

async fn event_rooms_refuse_what_the_documents_forbid(pool: &PgPool) {
    expect(pool, &room(HERO, -101, -101), None).await;
    // one room per character; the event of the record is the event of its room; a real character
    expect(pool, &room(HERO, -101, -101), Some(UNIQUE)).await;
    expect(pool, &room(OTHER, -101, -103), Some(FOREIGN_KEY)).await;
    expect(pool, &room(NOBODY, -101, -101), Some(FOREIGN_KEY)).await;
    expect(
        pool,
        &format!("UPDATE game.character_event_room SET pvp_gold = -1 WHERE character_id = {HERO}"),
        Some(CHECK),
    )
    .await;
    // what was paid is complete, and nothing else stands beside it (game 0320)
    let charges = [
        "entry_charge = 'gold'",
        "entry_charge = 'count'",
        "charge_day = 20000",
        "entry_charge = 'item'",
        "entry_charge = 'item', charge_item_count = 1",
        "charge_item_count = 1",
    ];
    assert_eq!(charges.len(), 6);
    for set in charges {
        expect(
            pool,
            &format!("UPDATE game.character_event_room SET {set}"),
            Some(CHECK),
        )
        .await;
    }
    expect(
        pool,
        "UPDATE game.character_event_room SET entry_charge = 'count', charge_day = 20000",
        None,
    )
    .await;
    expect(
        pool,
        "UPDATE game.character_event_room SET entry_charge = 'free', charge_day = NULL",
        None,
    )
    .await;
    // on the way until the moment of arrival, which is never before the entry
    assert_eq!(
        texts(
            pool,
            "SELECT (arrived_at IS NULL)::text FROM game.character_event_room"
        )
        .await,
        ["true"]
    );
    expect(
        pool,
        "UPDATE game.character_event_room SET arrived_at = entered_at - interval '1 second'",
        Some(CHECK),
    )
    .await;
    expect(
        pool,
        "UPDATE game.character_event_room SET arrived_at = entered_at",
        None,
    )
    .await;
    // the zone the character came from is a zone of content.zone_definition (game 0010, P64)
    assert_eq!(
        violated(
            pool,
            &room(OTHER, -101, -101).replace("LIMIT 1), 7000,", "LIMIT 1), 21,")
        )
        .await
        .as_deref(),
        Some("character_event_room_old_zone_id_fkey")
    );
    // the room and the character of a record cannot be deleted, nor the occurrence of a room
    expect(
        pool,
        "DELETE FROM game.event_room_run WHERE event_id = -101 AND ended_at IS NULL AND room_id = 1",
        Some(RESTRICT),
    )
    .await;
    expect(
        pool,
        "DELETE FROM game.event_run WHERE event_id = -101 AND ended_at IS NULL",
        Some(RESTRICT),
    )
    .await;
    expect(
        pool,
        &format!("DELETE FROM game.character WHERE character_id = {HERO}"),
        Some(RESTRICT),
    )
    .await;
}

async fn states_bans_and_dungeon_entries_refuse_what_the_documents_forbid(pool: &PgPool) {
    let state = |gold: &str, data: &str| {
        format!(
            "INSERT INTO game.event_state (event_id, zone_id, channel_number, state, owner_nation, gold_balance, data, updated_at) \
             VALUES (-101, 5000, 0, 1, 1, {gold}, '{data}', now())"
        )
    };
    expect(pool, &state("-1", "{}"), Some(CHECK)).await;
    expect(pool, &state("0", "[]"), Some(CHECK)).await;
    expect(pool, &state("NULL", "{\"minimum_tax_percent\": 10}"), None).await;
    expect(pool, &state("0", "{}"), Some(UNIQUE)).await;
    expect(
        pool,
        "INSERT INTO game.event_state (event_id, zone_id, channel_number, state, data, updated_at) VALUES (-999, 5000, 0, 1, '{}', now())",
        Some(FOREIGN_KEY),
    )
    .await;
    // states, bans and entries name only known zones and dungeons (game 0010, P64): zone 21 is no zone,
    // zone 7000 is no dungeon
    let zones = [
        (
            "INSERT INTO game.event_state (event_id, zone_id, channel_number, state, data, updated_at) VALUES (-101, 21, 0, 1, '{}', now())".to_owned(),
            "event_state_zone_id_fkey",
        ),
        (
            format!(
                "INSERT INTO game.character_event_ban (character_id, zone_id, escape_count, ban_count, last_operation_at) VALUES ({HERO}, 21, 0, 0, now())"
            ),
            "character_event_ban_zone_id_fkey",
        ),
        (
            format!(
                "INSERT INTO game.character_dungeon_entry (character_id, zone_id, entry_count) VALUES ({HERO}, 7000, 0)"
            ),
            "character_dungeon_entry_zone_id_fkey",
        ),
    ];
    for (sql, constraint) in &zones {
        assert_eq!(
            violated(pool, sql).await.as_deref(),
            Some(*constraint),
            "{sql}"
        );
    }

    let ban = |character: &str, escapes: i32, bans: i32| {
        format!(
            "INSERT INTO game.character_event_ban (character_id, zone_id, escape_count, ban_count, last_operation_at, last_escape_at) \
             VALUES ({character}, 18000, {escapes}, {bans}, now(), NULL)"
        )
    };
    expect(pool, &ban(OTHER, 1, 0), None).await;
    expect(pool, &ban(OTHER, 1, 0), Some(UNIQUE)).await;
    expect(pool, &ban(HERO, -1, 0), Some(CHECK)).await;
    expect(pool, &ban(HERO, 0, -1), Some(CHECK)).await;
    expect(pool, &ban(NOBODY, 0, 0), Some(FOREIGN_KEY)).await;

    let entry = |character: &str, entries: i32| {
        format!(
            "INSERT INTO game.character_dungeon_entry (character_id, zone_id, entry_count) VALUES ({character}, 9000, {entries})"
        )
    };
    expect(pool, &entry(OTHER, 2), None).await;
    expect(pool, &entry(OTHER, 0), Some(UNIQUE)).await;
    expect(pool, &entry(HERO, -1), Some(CHECK)).await;
    expect(pool, &entry(NOBODY, 0), Some(FOREIGN_KEY)).await;
    expect(
        pool,
        &format!("DELETE FROM game.character WHERE character_id = {OTHER}"),
        Some(RESTRICT),
    )
    .await;
    // a dungeon with an entry cannot be deleted (the import refuses to remove it too)
    assert_eq!(
        violated(pool, "DELETE FROM content.dungeon WHERE zone_id = 9000")
            .await
            .as_deref(),
        Some("character_dungeon_entry_zone_id_fkey")
    );
    // an event with state cannot be deleted
    expect(
        pool,
        "DELETE FROM content.event_definition WHERE event_id = -101",
        Some(RESTRICT),
    )
    .await;
}

#[tokio::test]
async fn the_game_tables_refuse_what_the_documents_forbid() {
    let db = prepared().await;
    let pool = db.pool();
    runs_refuse_what_the_documents_forbid(pool).await;
    rooms_refuse_what_the_documents_forbid(pool).await;
    event_rooms_refuse_what_the_documents_forbid(pool).await;
    states_bans_and_dungeon_entries_refuse_what_the_documents_forbid(pool).await;
    // vacuum guard: the accepted rows
    assert_eq!(count(pool, "game.event_run").await, 4);
    assert_eq!(count(pool, "game.event_room_run").await, 5);
    assert_eq!(count(pool, "game.character_event_room").await, 1);
    assert_eq!(count(pool, "game.event_state").await, 1);
    assert_eq!(count(pool, "game.character_event_ban").await, 1);
    assert_eq!(count(pool, "game.character_dungeon_entry").await, 1);
}
