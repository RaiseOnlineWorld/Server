//! The tables of the daily sign-in (Phase 7 Task 27, K217; content 0320, game 0330) against their mappings, those of
//! the bingo (Task 29, K309 (1); content 0549, game 0543),
//! and those of the king's titles (Task 26; content 0361, game 0380) and of the rankings (Task 25; game 0541)
//! against theirs, and section 3 of their documents (`docs/data/tables/sign_in_event.md`, `sign_in_reward.md`,
//! `account_sign_in.md`): columns, types, nullability, comments, keys, checks, indexes. One migrated
//! database, read only (`RO_TEST_DB_URL` is mandatory). The checks at work: `ro-db::item_repo`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::fs;
use std::path::PathBuf;

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Column, Mapping, ValueSource, parse_mapping};
use sqlx::AssertSqlSafe;

const TABLES: [&str; 14] = [
    "sign_in_event",
    "sign_in_reward",
    "account_sign_in",
    "king_title",
    "king_title_bonus",
    "king_title_holder",
    "ranking_period",
    "ranking_result",
    "bingo_event",
    "bingo_reward",
    "bingo_number_source",
    "account_bingo_ticket",
    "account_bingo_number",
    "account_bingo_row",
];

fn mapping(name: &str) -> Mapping {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/data/mapping")
        .join(format!("{name}.toml"));
    let text = fs::read_to_string(path).unwrap();
    parse_mapping(name, &text, &ExtractorRegistry::builtin()).unwrap_or_else(|e| panic!("{e:?}"))
}

async fn texts(pool: &PgPool, sql: String) -> Vec<String> {
    sqlx::query_scalar(AssertSqlSafe(sql))
        .fetch_all(pool)
        .await
        .unwrap()
}

/// `name type null | comment`, the comment as naming standard N-24 asks for it.
fn designed(column: &Column) -> String {
    let ValueSource::NotImported { original } = &column.value else {
        panic!("{}: {:?}", column.target, column.value)
    };
    let mut comment = original
        .as_ref()
        .map_or_else(|| "server: new".to_owned(), |o| format!("Rise: {o}"));
    if let Some(unit) = column.unit {
        comment.push_str("; unit: ");
        comment.push_str(unit.comment_word());
    }
    if let Some(name) = &column.enum_name {
        comment.push_str("; enum: ");
        comment.push_str(name);
    }
    let null = if column.nullable { "null" } else { "not null" };
    format!(
        "{} {} {null} | {comment}",
        column.target,
        column.ty.sql_name()
    )
}

#[tokio::test]
async fn columns_and_comments_are_as_the_mappings_say() {
    let db = TestDb::tx().await;
    let mut columns = 0;
    for name in TABLES {
        let mapping = mapping(name);
        let stored = texts(
            db.pool(),
            format!(
                "SELECT a.attname || ' ' || format_type(a.atttypid, a.atttypmod) || ' ' \
                 || CASE WHEN a.attnotnull THEN 'not null' ELSE 'null' END \
                 || ' | ' || coalesce(col_description(a.attrelid, a.attnum), '') \
                 FROM pg_attribute a WHERE a.attrelid = '{}'::regclass AND a.attnum > 0 \
                 AND NOT a.attisdropped ORDER BY a.attnum",
                mapping.target
            ),
        )
        .await;
        let designed: Vec<String> = mapping.columns.iter().map(designed).collect();
        assert_eq!(stored, designed, "{name}");
        columns += designed.len();
    }
    // ... and the six of the bingo (Phase 7 Task 29, K309 (1); content 0549, game 0543); the king's note added two
    // columns to the title holders (K331, game 0545)
    assert_eq!(
        columns,
        6 + 6 + 5 + 4 + 4 + 7 + 4 + 5 + 11 + 8 + 4 + 6 + 5 + 3,
        "vacuum guard"
    );
}

#[tokio::test]
async fn keys_checks_and_indexes_are_as_the_table_documents_say() {
    let db = TestDb::tx().await;
    let designed = [
        (
            "content.sign_in_event",
            vec![
                "sign_in_event_completes_at_check CHECK ((completes_at > starts_at))",
                "sign_in_event_event_hash_key UNIQUE (event_hash)",
                "sign_in_event_event_name_check CHECK ((btrim(event_name) <> ''::text))",
                "sign_in_event_pkey PRIMARY KEY (sign_in_event_id)",
            ],
        ),
        (
            "content.sign_in_reward",
            vec![
                "sign_in_reward_duration_check CHECK ((duration >= 0))",
                "sign_in_reward_item_count_check CHECK ((item_count > 0))",
                "sign_in_reward_pkey PRIMARY KEY (sign_in_event_id, reward_index)",
                "sign_in_reward_reward_index_check CHECK ((reward_index >= 0))",
                "sign_in_reward_sign_in_event_id_fkey FOREIGN KEY (sign_in_event_id) REFERENCES content.sign_in_event(sign_in_event_id) ON DELETE RESTRICT",
                "sign_in_reward_unused_expiry_minutes_check CHECK ((unused_expiry_minutes > 0))",
            ],
        ),
        (
            "game.account_sign_in",
            vec![
                "account_sign_in_account_id_fkey FOREIGN KEY (account_id) REFERENCES game.account(account_id) ON DELETE RESTRICT",
                "account_sign_in_claimed_count_check CHECK ((claimed_count > 0))",
                "account_sign_in_pkey PRIMARY KEY (account_id, sign_in_event_id)",
                "account_sign_in_sign_in_event_id_fkey FOREIGN KEY (sign_in_event_id) REFERENCES content.sign_in_event(sign_in_event_id) ON DELETE RESTRICT",
            ],
        ),
        (
            "content.king_title",
            vec![
                "king_title_pkey PRIMARY KEY (title_id)",
                "king_title_required_class_check CHECK (((required_class >= 1) AND (required_class <= 4)))",
                "king_title_required_gender_check CHECK ((required_gender = ANY (ARRAY[1, 2])))",
                "king_title_title_id_check CHECK (((title_id >= 1) AND (title_id <= 16)))",
                "king_title_title_name_check CHECK ((btrim(title_name) <> ''::text))",
            ],
        ),
        (
            "content.king_title_bonus",
            vec![
                "king_title_bonus_bonus_type_check CHECK (((bonus_type >= 1) AND (bonus_type <= 50)))",
                "king_title_bonus_pkey PRIMARY KEY (title_id, bonus_type)",
                "king_title_bonus_title_id_fkey FOREIGN KEY (title_id) REFERENCES content.king_title(title_id) ON DELETE RESTRICT",
            ],
        ),
        (
            "game.king_title_holder",
            vec![
                "king_title_holder_assigned_by_character_id_fkey FOREIGN KEY (assigned_by_character_id) REFERENCES game.\"character\"(character_id) ON DELETE RESTRICT",
                "king_title_holder_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.\"character\"(character_id) ON DELETE RESTRICT",
                "king_title_holder_character_id_key UNIQUE (character_id)",
                "king_title_holder_nation_check CHECK ((nation = ANY (ARRAY[1, 2])))",
                "king_title_holder_note_check CHECK (((note IS NULL) OR ((char_length(note) >= 1) AND (char_length(note) <= 255))))",
                "king_title_holder_note_title_check CHECK (((note IS NULL) OR (title_id = 1)))",
                "king_title_holder_note_written_at_check CHECK (((note IS NULL) = (note_written_at IS NULL)))",
                "king_title_holder_pkey PRIMARY KEY (nation, title_id)",
                "king_title_holder_title_id_fkey FOREIGN KEY (title_id) REFERENCES content.king_title(title_id) ON DELETE RESTRICT",
            ],
        ),
        (
            "game.ranking_period",
            vec![
                "ranking_period_pkey PRIMARY KEY (ranking_period_id)",
                "ranking_period_time_check CHECK ((((ends_at IS NULL) OR (ends_at > started_at)) AND ((closed_at IS NULL) OR (closed_at >= started_at))))",
            ],
        ),
        (
            "game.ranking_result",
            vec![
                "ranking_result_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.\"character\"(character_id) ON DELETE RESTRICT",
                "ranking_result_character_key UNIQUE (character_id, ranking_period_id)",
                "ranking_result_pkey PRIMARY KEY (ranking_period_id, nation, placement)",
                "ranking_result_ranking_period_id_fkey FOREIGN KEY (ranking_period_id) REFERENCES game.ranking_period(ranking_period_id) ON DELETE RESTRICT",
                "ranking_result_value_check CHECK (((nation = ANY (ARRAY[1, 2])) AND (placement >= 1) AND (battle_points > 0)))",
            ],
        ),
    ];
    for (table, constraints) in designed {
        let stored = texts(
            db.pool(),
            format!(
                "SELECT conname || ' ' || pg_get_constraintdef(oid) FROM pg_constraint \
                 WHERE conrelid = '{table}'::regclass AND contype <> 'n' ORDER BY conname"
            ),
        )
        .await;
        assert_eq!(stored, constraints, "{table}");
    }
    let indexes = texts(
        db.pool(),
        "SELECT indexdef FROM pg_indexes WHERE tablename = 'account_sign_in' \
         AND indexname <> 'account_sign_in_pkey'"
            .to_owned(),
    )
    .await;
    assert_eq!(
        indexes,
        [
            "CREATE INDEX account_sign_in_sign_in_event_id_idx ON game.account_sign_in USING btree (sign_in_event_id)"
        ]
    );
    let indexes = texts(
        db.pool(),
        "SELECT indexdef FROM pg_indexes WHERE tablename = 'king_title_holder' \
         AND indexname LIKE '%\\_idx' ORDER BY indexname"
            .to_owned(),
    )
    .await;
    assert_eq!(
        indexes,
        [
            "CREATE INDEX king_title_holder_assigned_by_character_id_idx ON game.king_title_holder USING btree (assigned_by_character_id)",
            "CREATE INDEX king_title_holder_title_id_idx ON game.king_title_holder USING btree (title_id)"
        ]
    );
}

/// The keys and checks of the bingo's tables (Phase 7 Task 29), by name; their wording is the table documents'
/// (`docs/data/tables/bingo_event.md` ... `account_bingo_row.md`).
#[tokio::test]
async fn the_bingo_tables_have_their_keys_and_checks() {
    let db = TestDb::tx().await;
    let designed: [(&str, &[&str]); 6] = [
        (
            "content.bingo_event",
            &[
                "bingo_event_draw_ticket_price_check",
                "bingo_event_ends_at_check",
                "bingo_event_event_id_fkey",
                "bingo_event_number_max_check",
                "bingo_event_pkey",
            ],
        ),
        (
            "content.bingo_reward",
            &[
                "bingo_reward_bingo_event_id_fkey",
                "bingo_reward_duration_check",
                "bingo_reward_flag_check",
                "bingo_reward_item_count_check",
                "bingo_reward_line_number_check",
                "bingo_reward_pkey",
                "bingo_reward_row_number_check",
            ],
        ),
        (
            "content.bingo_number_source",
            &[
                "bingo_number_source_bingo_event_id_fkey",
                "bingo_number_source_chance_check",
                "bingo_number_source_pkey",
            ],
        ),
        (
            "game.account_bingo_ticket",
            &[
                "account_bingo_ticket_account_id_bingo_event_id_key",
                "account_bingo_ticket_account_id_fkey",
                "account_bingo_ticket_bingo_event_id_fkey",
                "account_bingo_ticket_draw_tickets_check",
                "account_bingo_ticket_pkey",
                "account_bingo_ticket_status_check",
            ],
        ),
        (
            "game.account_bingo_number",
            &[
                "account_bingo_number_bingo_ticket_id_fkey",
                "account_bingo_number_bingo_ticket_id_number_key",
                "account_bingo_number_number_check",
                "account_bingo_number_pkey",
                "account_bingo_number_place_check",
            ],
        ),
        (
            "game.account_bingo_row",
            &[
                "account_bingo_row_bingo_ticket_id_fkey",
                "account_bingo_row_pkey",
                "account_bingo_row_row_number_check",
            ],
        ),
    ];
    for (table, constraints) in designed {
        let stored = texts(
            db.pool(),
            format!(
                "SELECT conname::text FROM pg_constraint \
                 WHERE conrelid = '{table}'::regclass AND contype <> 'n' ORDER BY conname"
            ),
        )
        .await;
        assert_eq!(stored, constraints, "{table}");
    }
    // The season of 2027, its chip (docs/phase-9/re-p9-bingo-coupon-register.md Q3) and the three rewards of its
    // card are seeded (content 0549).
    let chip = texts(
        db.pool(),
        "SELECT chip_item_id::text FROM content.bingo_event WHERE bingo_event_id = 1".to_owned(),
    )
    .await;
    assert_eq!(chip, ["800655000"]);
    let rewards = texts(
        db.pool(),
        "SELECT concat_ws(' ', row_number, item_id, item_count, duration, flag, drop_rate) \
         FROM content.bingo_reward WHERE bingo_event_id = 1 ORDER BY row_number"
            .to_owned(),
    )
    .await;
    assert_eq!(
        rewards,
        [
            "1 800021000 1 10 10 10000",
            "2 800022000 1 10 10 10000",
            "3 800023000 1 10 10 10000"
        ]
    );
}
