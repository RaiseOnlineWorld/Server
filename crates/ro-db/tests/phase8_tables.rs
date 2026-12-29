//! Phase 8 Tasks 19 and 22c (K234 (2)): `game.account_event`, `game.content_edit` and
//! `content.imported_value_override`: what the tables themselves refuse. Rollback-mode database
//! (`TestDb::tx`); a refused statement ends the test's transaction, so it is the last one of its own
//! database. `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, KickToClear, PasswordHash, PgAccountEvents, PgAccountHardware, PgAccountRepo,
    SeenMachine,
};
use ro_util::AccountId;
use sqlx::{AssertSqlSafe, PgPool};

/// SQLSTATEs (PostgreSQL appendix A).
const CHECK_VIOLATION: &str = "23514";
const FOREIGN_KEY_VIOLATION: &str = "23503";
const UNIQUE_VIOLATION: &str = "23505";

/// A database with one account, and the account's id.
async fn with_account() -> (TestDb, i64) {
    let db = TestDb::tx().await;
    let account = account_in(&db).await;
    (db, account)
}

async fn account_in(db: &TestDb) -> i64 {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(db.pool().clone())
        .create("Phase8Tables", &hash)
        .await
        .unwrap();
    account.id.0
}

async fn run(pool: &PgPool, sql: String) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(pool)
        .await
        .map(|_| ())
}

/// `statement` (given the account) is refused by `constraint`, after `first` was accepted.
async fn refused(
    first: impl Fn(i64) -> String,
    statement: impl Fn(i64) -> String,
    sqlstate: &str,
    constraint: &str,
) {
    let (db, account) = with_account().await;
    run(db.pool(), first(account)).await.unwrap();
    match run(db.pool(), statement(account)).await {
        Err(sqlx::Error::Database(e)) => assert_eq!(
            (e.code().as_deref(), e.constraint()),
            (Some(sqlstate), Some(constraint)),
            "{e}"
        ),
        other => panic!("{constraint}: {other:?}"),
    }
}

fn event(account: i64, count: &str, detail: &str) -> String {
    format!(
        "INSERT INTO game.account_event (occurred_at, account_id, kind, source, violation_kind, \
         count, detail) VALUES (now(), {account}, 1, 1, 1, {count}, {detail})"
    )
}

#[tokio::test]
async fn an_event_needs_its_account_a_real_count_and_a_short_text() {
    let good = |account| event(account, "20", "repeat('x', 200)");
    refused(
        good,
        |account| event(account, "1", "repeat('x', 201)"),
        CHECK_VIOLATION,
        "account_event_detail_check",
    )
    .await;
    refused(
        good,
        |account| event(account, "0", "'x'"),
        CHECK_VIOLATION,
        "account_event_count_check",
    )
    .await;
    refused(
        good,
        |_| event(987_654_321, "NULL", "'x'"),
        FOREIGN_KEY_VIOLATION,
        "account_event_account_id_fkey",
    )
    .await;
}

fn edit(account: i64, old: &str, new: &str, reason: &str, reverts: &str) -> String {
    format!(
        "INSERT INTO game.content_edit (occurred_at, account_id, table_name, row_key, column_name, \
         old_value, new_value, reason, reverts_edit_id) VALUES (now(), {account}, 'item', \
         '{{\"item_id\": 110010041}}', 'damage', {old}, {new}, '{reason}', {reverts})"
    )
}

#[tokio::test]
async fn an_edit_changes_something_and_says_why() {
    // SQL NULL (no override) and JSON null (an empty column) are two states.
    let good = |account| edit(account, "NULL", "'null'", "too weak", "NULL");
    refused(
        good,
        |account| edit(account, "'12'", "'12'", "too weak", "NULL"),
        CHECK_VIOLATION,
        "content_edit_value_check",
    )
    .await;
    refused(
        good,
        |account| edit(account, "'12'", "NULL", "  ", "NULL"),
        CHECK_VIOLATION,
        "content_edit_reason_check",
    )
    .await;
    refused(
        good,
        |account| edit(account, "'12'", "NULL", "undo", "-1"),
        FOREIGN_KEY_VIOLATION,
        "content_edit_reverts_edit_id_fkey",
    )
    .await;
}

fn over(key: &str, value: &str) -> String {
    format!(
        "INSERT INTO content.imported_value_override (table_name, row_key, column_name, value, \
         is_enabled, changed_by_account_id, updated_at) \
         VALUES ('npc_shop_item', '{key}', 'sell_price', '{value}', true, 1, now())"
    )
}

/// The key is compared as JSON, so the order of its columns makes no second override of one value.
#[tokio::test]
async fn a_value_has_one_override_and_it_is_a_number() {
    let good = |_| over(r#"{"selling_group_id": 1000, "item_id": 5}"#, "2");
    refused(
        good,
        |_| over(r#"{"item_id": 5, "selling_group_id": 1000}"#, "3"),
        UNIQUE_VIOLATION,
        "imported_value_override_cell_key",
    )
    .await;
    refused(
        good,
        |_| over(r#"{"item_id": 6}"#, "\"2\""),
        CHECK_VIOLATION,
        "imported_value_override_value_check",
    )
    .await;
    refused(
        good,
        |_| over("[6]", "2"),
        CHECK_VIOLATION,
        "imported_value_override_row_key_check",
    )
    .await;
}

/// Phase 8 Task 19: a kick is written with its reason, and read again after a restart: those of the rules,
/// since a time, the oldest first.
#[tokio::test]
async fn the_kicks_of_the_rules_are_read_since_a_time() {
    let (db, account) = with_account().await;
    let events = PgAccountEvents::new(db.pool().clone());
    let at = |second| jiff::Timestamp::from_second(second).unwrap();
    // Rows by hand, one of them a GM's kick (`record_kick` with a character: `bank_repo/panel.rs`).
    for (second, source, kind) in [(1_000, 1, 7), (3_000, 1, 1), (2_000, 1, 9), (2_500, 2, 1)] {
        run(
            db.pool(),
            format!(
                "INSERT INTO game.account_event (occurred_at, account_id, kind, source, violation_kind) \
                 VALUES (to_timestamp({second}), {account}, 1, {source}, {kind})"
            ),
        )
        .await
        .unwrap();
    }
    let kicks = events.kicks_since(at(2_000)).await.unwrap();
    let read: Vec<_> = kicks
        .iter()
        .map(|k| (k.account.0, k.violation_kind, k.at))
        .collect();
    assert_eq!(read, [(account, 9, at(2_000)), (account, 1, at(3_000))]);
}

/// G-P8-53: a GM clears the kicks of an account up to a time; they stay on the GMs' list, marked, and no longer
/// come back at a start. A later kick counts again.
#[tokio::test]
async fn a_cleared_kick_stays_listed_and_counts_no_more() {
    let (db, account) = with_account().await;
    let events = PgAccountEvents::new(db.pool().clone());
    let at = |second| jiff::Timestamp::from_second(second).unwrap();
    for second in [2_000, 3_000, 5_000] {
        run(
            db.pool(),
            format!(
                "INSERT INTO game.account_event (occurred_at, account_id, kind, source, violation_kind, count, detail) \
                 VALUES (to_timestamp({second}), {account}, 1, 1, 1, 20, 'kick: speed_exceeded')"
            ),
        )
        .await
        .unwrap();
    }
    // vacuum guard: all three count before the clearing
    assert_eq!(events.kicks_since(at(1_000)).await.unwrap().len(), 3);
    events
        .clear_kicks(&KickToClear {
            account: AccountId(account),
            gm: AccountId(account),
            detail: "a speed check of ours after a content edit".to_owned(),
            at: at(4_000),
        })
        .await
        .unwrap();
    let counted: Vec<_> = events
        .kicks_since(at(1_000))
        .await
        .unwrap()
        .iter()
        .map(|k| k.at)
        .collect();
    assert_eq!(counted, [at(5_000)], "only the kick after the clearing");
    let listed: Vec<_> = events
        .kick_list(at(1_000))
        .await
        .unwrap()
        .iter()
        .map(|k| (k.at, k.is_cleared, k.count, k.detail.clone()))
        .collect();
    let line = |second, cleared| {
        (
            at(second),
            cleared,
            Some(20),
            Some("kick: speed_exceeded".to_owned()),
        )
    };
    assert_eq!(
        listed,
        [line(5_000, false), line(3_000, true), line(2_000, true)]
    );
}

/// Phase 8 Task 20: a repeated report grows nothing but a number, a sixth machine takes the place of the one
/// not seen the longest, and the accounts of a machine are counted.
#[tokio::test]
async fn a_client_cannot_grow_the_hardware_table() {
    // It commits a transaction of its own.
    let db = TestDb::pooled().await;
    let account = account_in(&db).await;
    let hardware = PgAccountHardware::new(db.pool().clone());
    let seen = |machine: u8, second: i64, mac_hash| SeenMachine {
        account: ro_util::AccountId(account),
        hardware_hash: [machine; 32],
        mac_hash,
        at: jiff::Timestamp::from_second(second).unwrap(),
    };
    let mac = Some([200; 32]);
    assert_eq!(hardware.note(&seen(1, 1_000, mac)).await.unwrap(), 1);
    assert_eq!(hardware.note(&seen(1, 9_000, None)).await.unwrap(), 1);
    for machine in 2..=6 {
        let second = 2_000 + i64::from(machine);
        hardware.note(&seen(machine, second, None)).await.unwrap();
    }
    let rows: Vec<(Vec<u8>, Option<Vec<u8>>, i32)> = sqlx::query_as(
        "SELECT hardware_hash, mac_hash, sightings FROM game.account_hardware \
         WHERE account_id = $1 ORDER BY hardware_hash",
    )
    .bind(account)
    .fetch_all(db.pool())
    .await
    .unwrap();
    let kept: Vec<u8> = rows.iter().map(|(hash, _, _)| hash[0]).collect();
    assert_eq!(kept, [1, 3, 4, 5, 6], "2 was not seen the longest");
    assert_eq!(
        (rows[0].1.as_deref(), rows[0].2),
        (Some(&[200_u8; 32][..]), 2),
        "the adapter stays known"
    );
}

/// K301 (1): a machine is kept 12 months after its last login, then the daily purge deletes it. The purge reads
/// the server's clock, injected here: the database's own `now()` plays no part.
#[tokio::test]
async fn a_machine_unseen_for_twelve_months_is_forgotten() {
    let (db, account) = with_account().await;
    let hardware = PgAccountHardware::new(db.pool().clone());
    let now: jiff::Timestamp = "2030-01-15T00:00:00Z".parse().unwrap();
    // Last seen 13 months, 12 months and a second, exactly 12 months and 11 months before `now`.
    for (machine, last_seen) in [
        (1_u8, "2028-12-15 00:00:00+00"),
        (2, "2029-01-14 23:59:59+00"),
        (3, "2029-01-15 00:00:00+00"),
        (4, "2029-02-15 00:00:00+00"),
    ] {
        run(
            db.pool(),
            format!(
                "INSERT INTO game.account_hardware
                     (account_id, hardware_hash, first_seen_at, last_seen_at, sightings)
                 VALUES ({account}, decode(repeat('{machine:02x}', 32), 'hex'),
                         TIMESTAMPTZ '2028-01-01 00:00:00+00', TIMESTAMPTZ '{last_seen}', 1)"
            ),
        )
        .await
        .unwrap();
    }
    let kept = || async {
        let hashes: Vec<Vec<u8>> = sqlx::query_scalar(
            "SELECT hardware_hash FROM game.account_hardware WHERE account_id = $1
             ORDER BY hardware_hash",
        )
        .bind(account)
        .fetch_all(db.pool())
        .await
        .unwrap();
        hashes.iter().map(|hash| hash[0]).collect::<Vec<u8>>()
    };
    assert_eq!(kept().await, [1, 2, 3, 4], "vacuum guard");
    assert_eq!(hardware.forget_unseen(now).await.unwrap(), 2);
    assert_eq!(kept().await, [3, 4], "twelve months to the second are kept");
    assert_eq!(hardware.forget_unseen(now).await.unwrap(), 0);
    // A month later the clock has passed the third one.
    let later: jiff::Timestamp = "2030-02-15T00:00:00Z".parse().unwrap();
    assert_eq!(hardware.forget_unseen(later).await.unwrap(), 1);
    assert_eq!(kept().await, [4]);
}

/// K300 (3): a login is written with the first two parts of its address, the owner reads them, and the daily
/// purge removes the logins older than 90 days and nothing else.
#[tokio::test]
async fn a_login_keeps_its_shortened_address_for_ninety_days() {
    let (db, account) = with_account().await;
    let events = PgAccountEvents::new(db.pool().clone());
    let id = ro_util::AccountId(account);
    let login = ro_db::NewAccountEvent {
        account: id,
        kind: ro_db::AccountEventKind::PanelLogin,
        source: ro_db::AccountEventSource::Panel,
        at: jiff::Timestamp::now(),
    };
    events
        .record_login(&login, "203.0.113.9".parse().unwrap())
        .await
        .unwrap();
    let stored: Vec<Option<String>> =
        sqlx::query_scalar("SELECT detail FROM game.account_event WHERE account_id = $1")
            .bind(account)
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(
        stored,
        [Some("203.0".to_owned())],
        "never the whole address"
    );
    let read = events.for_owner(id, 10).await.unwrap();
    assert_eq!(
        read.iter().map(|row| row.from).collect::<Vec<_>>(),
        [Some(ro_db::AddressPrefix::V4([203, 0]))]
    );
    // An old login and an old event of another kind.
    for kind in [12, 9] {
        run(
            db.pool(),
            format!(
                "INSERT INTO game.account_event (occurred_at, account_id, kind, source)
                 VALUES (now() - make_interval(days => 95), {account}, {kind}, 1)"
            ),
        )
        .await
        .unwrap();
    }
    assert_eq!(
        events.purge_logins(ro_db::LOGIN_KEEP_DAYS).await.unwrap(),
        1
    );
    let kinds: Vec<i16> = sqlx::query_scalar(
        "SELECT kind FROM game.account_event WHERE account_id = $1 ORDER BY kind",
    )
    .bind(account)
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(kinds, [9, 13], "the new login and the other kind stay");
}
