//! The rights of the three database roles (`scripts/db/grants.sql`, Phase 8 Task 5; gap G-P3-26) and
//! the save trial of a deployment's health check.
//!
//! Roles belong to the whole test cluster, so every test makes three of its own and drops them at its
//! end. A test that fails leaves its three behind (`ro_roletest_...`, no login); they hold nothing once
//! the pool database is reset and can be dropped by hand.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use std::str::FromStr;
use std::sync::atomic::{AtomicU32, Ordering};

use glam::Vec3;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, DbError, MORPH_ARRAY_LEN, NewCharacter, PasswordHash,
    PgAccountRepo, PgCharacterRepo, PgPool, Rights, RoleNames, StartGrant, apply_rights,
    migrate_all, try_character_save,
};
use ro_util::CharacterId;
use sqlx::AssertSqlSafe;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

/// SQLSTATE `insufficient_privilege`.
const DENIED: &str = "42501";
const RIGHTS: [&str; 4] = ["SELECT", "INSERT", "UPDATE", "DELETE"];

/// Names of roles that do not exist yet.
fn fresh_names() -> RoleNames {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let id = format!(
        "ro_roletest_{}_{}_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    RoleNames {
        owner: format!("{id}_o"),
        server: format!("{id}_s"),
        backup: format!("{id}_b"),
    }
}

async fn exec(pool: &PgPool, sql: String) {
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
}

async fn create_roles(pool: &PgPool, names: &RoleNames) {
    for role in [&names.owner, &names.server, &names.backup] {
        exec(pool, format!("CREATE ROLE \"{role}\" NOLOGIN")).await;
    }
}

/// Gives the objects back to the test's login and drops the roles, in the documented order: the default
/// privileges first (`ALTER DEFAULT PRIVILEGES ... REVOKE ALL`, in each schema the owner has defaults in),
/// then `REASSIGN OWNED`, then `DROP OWNED` of each role, then `DROP ROLE`, each its own statement.
///
/// p8-fix4 and p8-batch2: `DROP OWNED BY owner, server, backup` in one statement failed with "could not find
/// tuple for default ACL" (`dependency.c`), the pool's event triggers off or not: the owner's default ACL rows
/// name the other two roles, and one statement deleted them twice. The default ACLs of the roles are printed
/// before and after, so a failure names what was left.
async fn drop_roles(pool: &PgPool, names: &RoleNames) {
    let RoleNames {
        owner,
        server,
        backup,
    } = names;
    let defaults = || async {
        sqlx::query_as::<_, (String, String, String)>(
            "SELECT pg_get_userbyid(d.defaclrole)::text, coalesce(n.nspname, '-'), d.defaclacl::text
             FROM pg_default_acl d LEFT JOIN pg_namespace n ON n.oid = d.defaclnamespace
             WHERE pg_get_userbyid(d.defaclrole) IN ($1, $2, $3) ORDER BY 1, 2",
        )
        .bind(owner)
        .bind(server)
        .bind(backup)
        .fetch_all(pool)
        .await
        .unwrap()
    };
    let before = defaults().await;
    eprintln!("default ACLs of {owner} before the drop: {before:?}");
    let schemas: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT n.nspname FROM pg_default_acl d JOIN pg_namespace n ON n.oid = d.defaclnamespace
         WHERE d.defaclrole = (SELECT oid FROM pg_roles WHERE rolname = $1)",
    )
    .bind(owner)
    .fetch_all(pool)
    .await
    .unwrap();
    let mut statements = vec![
        "ALTER EVENT TRIGGER ro_test_ddl_end DISABLE".to_owned(),
        "ALTER EVENT TRIGGER ro_test_dropped DISABLE".to_owned(),
    ];
    for schema in &schemas {
        for kind in ["TABLES", "SEQUENCES", "FUNCTIONS", "TYPES"] {
            statements.push(format!(
                "ALTER DEFAULT PRIVILEGES FOR ROLE \"{owner}\" IN SCHEMA \"{schema}\" \
                 REVOKE ALL ON {kind} FROM \"{server}\", \"{backup}\", PUBLIC"
            ));
        }
    }
    statements.extend([
        format!("REASSIGN OWNED BY \"{owner}\" TO CURRENT_USER"),
        format!("DROP OWNED BY \"{owner}\""),
        format!("DROP OWNED BY \"{server}\""),
        format!("DROP OWNED BY \"{backup}\""),
        format!("DROP ROLE \"{owner}\", \"{server}\", \"{backup}\""),
        "ALTER EVENT TRIGGER ro_test_ddl_end ENABLE ALWAYS".to_owned(),
        "ALTER EVENT TRIGGER ro_test_dropped ENABLE ALWAYS".to_owned(),
        "UPDATE ro_test.state SET schema_dirty = true".to_owned(),
    ]);
    // One call of several statements is one transaction: a failure leaves the triggers on.
    let script = statements.join(";\n");
    if let Err(error) = sqlx::raw_sql(AssertSqlSafe(script)).execute(pool).await {
        panic!(
            "dropping the roles failed: {error}; default ACLs before: {before:?}; now: {:?}",
            defaults().await
        );
    }
    let after = defaults().await;
    assert!(after.is_empty(), "default ACLs left: {after:?}");
}

/// A migrated database, three fresh roles and their rights.
async fn with_rights() -> (TestDb, RoleNames) {
    let db = TestDb::pooled().await;
    let names = fresh_names();
    create_roles(db.pool(), &names).await;
    assert_eq!(
        apply_rights(db.pool(), &names).await.unwrap(),
        Rights::Applied
    );
    (db, names)
}

/// Runs `sql` as `role` and takes it back; the SQLSTATE of a refusal.
async fn as_role(pool: &PgPool, role: &str, sql: &str) -> Result<(), String> {
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(AssertSqlSafe(format!("SET LOCAL ROLE \"{role}\"")))
        .execute(&mut *tx)
        .await
        .unwrap();
    let done = sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(&mut *tx)
        .await;
    tx.rollback().await.unwrap();
    match done {
        Ok(_) => Ok(()),
        Err(sqlx::Error::Database(e)) => Err(e.code().unwrap_or_default().into_owned()),
        Err(e) => panic!("{sql}: {e}"),
    }
}

/// A pool whose every connection acts as `role`.
async fn pool_as(db: &TestDb, role: &str) -> PgPool {
    let role = role.to_owned();
    PgPoolOptions::new()
        .max_connections(2)
        .after_connect(move |conn, _meta| {
            let sql = format!("SET ROLE \"{role}\"");
            Box::pin(async move {
                sqlx::raw_sql(AssertSqlSafe(sql)).execute(conn).await?;
                Ok(())
            })
        })
        .connect_with(PgConnectOptions::from_str(db.url()).unwrap())
        .await
        .unwrap()
}

/// Every table of both schemas with its owner.
async fn tables(pool: &PgPool) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT schemaname || '.' || tablename, tableowner::text FROM pg_tables
         WHERE schemaname IN ('content', 'game') ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The rights of [`RIGHTS`] `role` has on the whole table.
async fn rights_of(pool: &PgPool, role: &str, table: &str) -> Vec<&'static str> {
    let mut held = Vec::new();
    for right in RIGHTS {
        let has: bool = sqlx::query_scalar("SELECT has_table_privilege($1, $2, $3)")
            .bind(role)
            .bind(table)
            .bind(right)
            .fetch_one(pool)
            .await
            .unwrap();
        if has {
            held.push(right);
        }
    }
    held
}

/// The rights are no migration: a database migrated before the roles existed gets them all the same.
#[tokio::test]
async fn roles_created_after_the_migration_still_get_their_grants() {
    let db = TestDb::pooled().await;
    let names = fresh_names();
    assert_eq!(
        apply_rights(db.pool(), &names).await.unwrap(),
        Rights::RolesMissing(vec![
            names.backup.clone(),
            names.owner.clone(),
            names.server.clone()
        ])
    );
    create_roles(db.pool(), &names).await;
    // Twice: the script gives the same state however often it runs.
    for _ in 0..2 {
        assert_eq!(
            apply_rights(db.pool(), &names).await.unwrap(),
            Rights::Applied
        );
        assert_eq!(
            rights_of(db.pool(), &names.server, "game.account").await,
            RIGHTS
        );
    }
    drop_roles(db.pool(), &names).await;
}

#[tokio::test]
async fn the_grants_do_nothing_without_the_roles() {
    let db = TestDb::pooled().await;
    let before = tables(db.pool()).await;
    assert!(before.len() > 100, "vacuum guard: {}", before.len());
    let names = fresh_names();
    assert!(matches!(
        apply_rights(db.pool(), &names).await.unwrap(),
        Rights::RolesMissing(_)
    ));
    // The script by itself, as a person runs it with psql, warns and changes nothing either.
    let mut tx = db.pool().begin().await.unwrap();
    for setting in ["owner", "server", "backup"] {
        sqlx::query("SELECT set_config('rizeonline.' || $1 || '_role', $2, true)")
            .bind(setting)
            .bind(&names.owner)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    sqlx::raw_sql(include_str!("../../../scripts/db/grants.sql"))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(tables(db.pool()).await, before);
}

#[tokio::test]
async fn every_table_and_sequence_belongs_to_the_owner_role() {
    let (db, names) = with_rights().await;
    let relations: Vec<(String, String)> = sqlx::query_as(
        "SELECT c.oid::regclass::text, pg_get_userbyid(c.relowner)::text
         FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname IN ('content', 'game') AND c.relkind IN ('r', 'p', 'S', 'v', 'm')",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert!(relations.len() > 100, "vacuum guard: {}", relations.len());
    let foreign: Vec<_> = relations
        .iter()
        .filter(|(_, owner)| *owner != names.owner)
        .collect();
    assert!(foreign.is_empty(), "{foreign:?}");
    drop_roles(db.pool(), &names).await;
}

/// Walks the database's own list of tables, so a new table without a decision is found.
#[tokio::test]
async fn every_game_table_has_a_decided_grant() {
    let (db, names) = with_rights().await;
    let (mut game, mut content) = (0, 0);
    for (table, _) in tables(db.pool()).await {
        let server = rights_of(db.pool(), &names.server, &table).await;
        let expected: &[&str] = match table.as_str() {
            "game._sqlx_migrations" => &["SELECT"],
            "game.economy_log"
            | "game.account_event"
            | "game.cash_shop_order_item"
            | "game.content_edit"
            | "game.support_ticket_message"
            | "game.quest_log" => &["SELECT", "INSERT"],
            "content.imported_value_override" => &["SELECT", "INSERT", "UPDATE"],
            // the operator's drop tables a GM edits, adds to and removes from (P9-289); their UPDATE is
            // granted on columns only (scripts/db/grants.sql)
            "content.monster_drop_slot" | "content.monster_drop_group_item" => {
                &["SELECT", "INSERT", "DELETE"]
            }
            game_table if game_table.starts_with("game.") => {
                game += 1;
                &RIGHTS
            }
            _ => {
                content += 1;
                &["SELECT"]
            }
        };
        assert_eq!(server, expected, "the server role on {table}");
        assert_eq!(
            rights_of(db.pool(), &names.backup, &table).await,
            ["SELECT"],
            "the backup role on {table}"
        );
    }
    assert!(game > 25 && content > 100, "vacuum guard: {game} {content}");
    drop_roles(db.pool(), &names).await;
}

#[tokio::test]
async fn the_server_role_cannot_write_the_migration_tables() {
    let (db, names) = with_rights().await;
    for schema in ["content", "game"] {
        let table = format!("{schema}._sqlx_migrations");
        let run = |sql: String| {
            let (pool, role) = (db.pool().clone(), names.server.clone());
            async move { as_role(&pool, &role, &sql).await }
        };
        assert_eq!(run(format!("SELECT count(*) FROM {table}")).await, Ok(()));
        for sql in [
            format!("DELETE FROM {table}"),
            format!("UPDATE {table} SET success = false"),
            format!("INSERT INTO {table} SELECT * FROM {table}"),
        ] {
            assert_eq!(run(sql.clone()).await, Err(DENIED.to_owned()), "{sql}");
        }
    }
    drop_roles(db.pool(), &names).await;
}

#[tokio::test]
async fn append_only_tables_refuse_update_and_delete() {
    let (db, names) = with_rights().await;
    for sql in [
        "DELETE FROM game.economy_log",
        "UPDATE game.economy_log SET reason = 0",
        "TRUNCATE game.economy_log",
        "DELETE FROM game.account_event",
        "UPDATE game.account_event SET kind = 1",
        "DELETE FROM game.cash_shop_order_item",
        "DELETE FROM game.content_edit",
        "DELETE FROM game.support_ticket_message",
        "UPDATE game.support_ticket_message SET body = body",
        "DELETE FROM game.quest_log",
        "UPDATE game.quest_log SET event = 1",
    ] {
        assert_eq!(
            as_role(db.pool(), &names.server, sql).await,
            Err(DENIED.to_owned()),
            "{sql}"
        );
        // vacuum guard: the statement itself is good; its owner may run it
        assert_eq!(as_role(db.pool(), &names.owner, sql).await, Ok(()), "{sql}");
    }
    drop_roles(db.pool(), &names).await;
}

/// Of `content` the running server writes the stock of a limited product, the values a GM changed
/// (never deleting one), the numbers of the drop tables a GM edits (Phase 8 Task 22b) with the emptied
/// measurement of a changed chance (K239), their slots and group members a GM adds and removes (P9-289), and
/// nothing else.
#[tokio::test]
async fn the_server_role_writes_only_the_stock_in_content() {
    let (db, names) = with_rights().await;
    let run = |sql: &'static str| as_role(db.pool(), &names.server, sql);
    assert_eq!(
        // Only rows with stock left: a product sold out (stock 0) may not go below it (`stock_check`).
        run("UPDATE content.cash_shop_product SET stock = stock - 1 WHERE stock > 0").await,
        Ok(())
    );
    for sql in [
        "UPDATE content.monster_drop_slot SET drop_rate = drop_rate, rune_type = rune_type",
        "UPDATE content.monster_drop_group_item SET amount = amount, weight = weight, \
         rune_type = rune_type",
        // A GM's chance empties the measurement of the old one (K239, K266).
        "UPDATE content.monster_drop_slot SET verified_on = NULL, measured_kills = NULL, \
         measured_boxes = NULL, measured_finds = NULL",
        "UPDATE content.monster_drop_group_item SET verified_on = NULL",
        // A GM adds and removes slots and group members (P9-289).
        "INSERT INTO content.monster_drop_slot SELECT * FROM content.monster_drop_slot WHERE false",
        "DELETE FROM content.monster_drop_slot WHERE false",
        "INSERT INTO content.monster_drop_group_item \
         SELECT * FROM content.monster_drop_group_item WHERE false",
        "DELETE FROM content.monster_drop_group_item WHERE false",
    ] {
        assert_eq!(run(sql).await, Ok(()), "{sql}");
    }
    for sql in [
        "UPDATE content.monster_drop_slot SET item_id = item_id",
        "DELETE FROM content.monster_drop_table WHERE false",
        "INSERT INTO content.monster_drop_group SELECT * FROM content.monster_drop_group WHERE false",
        "UPDATE content.cash_shop_product SET price = 1",
        "DELETE FROM content.cash_shop_product",
        "DELETE FROM content.imported_value_override",
        "UPDATE content.item SET item_id = item_id",
        "DELETE FROM content.import_meta",
        "CREATE TABLE content.extra (id integer)",
        "CREATE TABLE game.extra (id integer)",
        "DROP TABLE game.economy_log",
    ] {
        assert_eq!(run(sql).await, Err(DENIED.to_owned()), "{sql}");
    }
    drop_roles(db.pool(), &names).await;
}

#[tokio::test]
async fn a_table_made_later_can_be_used_by_the_server_role() {
    let (db, names) = with_rights().await;
    // As a later migration makes it: by the owner role, before the rights are given again.
    exec(
        db.pool(),
        format!(
            "SET ROLE \"{}\";
             CREATE TABLE game.later (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, n integer);
             CREATE TABLE content.later (id integer PRIMARY KEY);
             RESET ROLE;",
            names.owner
        ),
    )
    .await;
    assert_eq!(
        as_role(
            db.pool(),
            &names.server,
            "INSERT INTO game.later (n) VALUES (1); UPDATE game.later SET n = 2; \
             DELETE FROM game.later; SELECT * FROM content.later"
        )
        .await,
        Ok(())
    );
    assert_eq!(
        as_role(
            db.pool(),
            &names.server,
            "INSERT INTO content.later VALUES (1)"
        )
        .await,
        Err(DENIED.to_owned())
    );
    drop_roles(db.pool(), &names).await;
}

#[tokio::test]
async fn the_server_role_cannot_migrate() {
    let (db, names) = with_rights().await;
    let server = pool_as(&db, &names.server).await;
    assert!(
        migrate_all(&server).await.is_err(),
        "the server role ran the migrations"
    );
    server.close().await;
    drop_roles(db.pool(), &names).await;
}

const NATION: i32 = 1;
const RACE: i32 = 12;
const CLASS: i32 = 101;
const ZONE: i32 = 7000;

/// The content rows a character's foreign keys need (as `repo_character.rs` seeds them).
async fn seed(pool: &PgPool) {
    exec(
        pool,
        format!(
            // The baseline migration seeds zone 7000 already (zone_definition.md section 7), and the
            // other rows may be there too: each is added only when missing, as `repo_character.rs` does.
            "INSERT INTO content.class_coefficient VALUES ({CLASS}, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1)
                 ON CONFLICT DO NOTHING;
             INSERT INTO content.class_start VALUES ({RACE}, {NATION}, 0, {CLASS}, 100, 60, 60, 40, 40, 0,
                 'guessed', 41, 21, 'guessed', {ZONE}, 0, 0, 0, 0, 0) ON CONFLICT DO NOTHING;
             INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING;
             INSERT INTO content.zone_definition VALUES
             ({ZONE}, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, 100, 0, 0, 0, 0,
              false, false, false, false, 0, false, false, false, false, false, false, false,
              false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', 'test')
                 ON CONFLICT DO NOTHING;"
        ),
    )
    .await;
}

/// Makes an account and a character with the repositories, over `pool`.
async fn character(pool: &PgPool) -> CharacterId {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(pool.clone())
        .create("roles", &hash)
        .await
        .unwrap();
    PgCharacterRepo::new(pool.clone())
        .create(&NewCharacter {
            account: account.id,
            name: "roles_hero".to_owned(),
            nation: NATION,
            race: RACE,
            class: CLASS,
            level: 1,
            experience: 12,
            health: 41,
            mana: 21,
            strength: 100,
            stamina: 60,
            dexterity: 60,
            intelligence: 40,
            charisma: 40,
            stat_points: 0,
            skill_points: [0; 11],
            zone_id: ZONE,
            position: Vec3::new(1000.0, -2000.0, 300.0),
            rotation_yaw: 167.0,
            appearance: Appearance {
                skin_color_index: 17,
                eye_index: 9,
                hair_index: 8,
                hair_color: 1,
                eye_color: 1,
                lip_edge_color: 2,
                lip_center_color: 3,
                eye_shadow_color: 4,
                eyelash_color: 5,
                head_tattoo_image_index: 255,
                tattoo_color: 6,
                mask_scalar: 10,
                fade_distance: 100,
                morph_array: vec![0; MORPH_ARRAY_LEN],
            },
            start: StartGrant::default(),
            guessed_fields: vec![],
        })
        .await
        .unwrap()
        .id
}

/// The repositories work with the server role's rights: a character is made, loaded, saved.
#[tokio::test]
async fn the_server_role_can_play() {
    let (db, names) = with_rights().await;
    seed(db.pool()).await;
    let server = pool_as(&db, &names.server).await;
    let id = character(&server).await;
    let entry = PgCharacterRepo::new(server.clone())
        .load_entry(id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(entry.row.experience, 12);
    server.close().await;
    drop_roles(db.pool(), &names).await;
}

/// The health check of a deployment: a load and a save that leave no trace.
#[tokio::test]
async fn the_save_trial_keeps_nothing() {
    let db = TestDb::pooled().await;
    assert_eq!(
        try_character_save(db.pool()).await.unwrap(),
        None,
        "no character, nothing to try"
    );
    seed(db.pool()).await;
    let id = character(db.pool()).await;
    let version = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT xmin::text || ':' || ctid::text FROM game.character",
        )
        .fetch_one(db.pool())
        .await
        .unwrap()
    };
    let before = version().await;
    assert_eq!(try_character_save(db.pool()).await.unwrap(), Some(id));
    assert_eq!(version().await, before, "the row was not written");
}

/// The points the trial earns twice (Phase 6 points path) are read back inside it and never kept: the stored
/// values are those of before, with and without a stored game day.
#[tokio::test]
async fn the_save_trial_keeps_no_points() {
    let db = TestDb::pooled().await;
    seed(db.pool()).await;
    let id = character(db.pool()).await;
    let stored = || async {
        sqlx::query_as::<_, (i64, i64, i32, Option<String>)>(
            "SELECT loyalty, loyalty_monthly, action_points, action_points_reset_day::text
             FROM game.character",
        )
        .fetch_one(db.pool())
        .await
        .unwrap()
    };
    let none = (0, 0, 0, None);
    assert_eq!(stored().await, none);
    assert_eq!(try_character_save(db.pool()).await.unwrap(), Some(id));
    assert_eq!(stored().await, none, "a character without a game day");
    exec(
        db.pool(),
        "UPDATE game.character SET loyalty = 7, loyalty_monthly = 3, action_points = 5,
             action_points_reset_day = '2026-12-20'"
            .to_owned(),
    )
    .await;
    let some = (7, 3, 5, Some("2026-12-20".to_owned()));
    assert_eq!(stored().await, some);
    assert_eq!(try_character_save(db.pool()).await.unwrap(), Some(id));
    assert_eq!(stored().await, some, "a character with a game day");
}

/// A points save that is lost, or that stores the difference as the value, fails the trial. Each break is
/// a trigger on the column; before it the same character passes.
#[tokio::test]
async fn the_save_trial_finds_a_points_save_that_does_not_add() {
    for (column, break_it) in [
        ("loyalty", "OLD.loyalty"),
        ("loyalty_monthly", "OLD.loyalty_monthly"),
        ("action_points", "OLD.action_points"),
        ("loyalty", "NEW.loyalty - OLD.loyalty"),
    ] {
        let db = TestDb::pooled().await;
        seed(db.pool()).await;
        let id = character(db.pool()).await;
        exec(
            db.pool(),
            "UPDATE game.character SET loyalty = 7, loyalty_monthly = 3, action_points = 5,
                 action_points_reset_day = '2026-12-20'"
                .to_owned(),
        )
        .await;
        let passes = try_character_save(db.pool()).await.unwrap();
        assert_eq!(passes, Some(id), "{column} = {break_it}: before the break");
        exec(
            db.pool(),
            format!(
                "CREATE FUNCTION game.trial_break() RETURNS trigger LANGUAGE plpgsql AS $$
                 BEGIN NEW.{column} := {break_it}; RETURN NEW; END $$;
                 CREATE TRIGGER trial_break BEFORE UPDATE ON game.character
                 FOR EACH ROW EXECUTE FUNCTION game.trial_break();"
            ),
        )
        .await;
        let found = try_character_save(db.pool()).await;
        assert!(
            matches!(found, Err(DbError::StoredValue(_))),
            "{column} = {break_it}: {found:?}"
        );
    }
}

/// The trial fails where the server could not save: the row cannot be written.
#[tokio::test]
async fn the_save_trial_finds_a_database_that_cannot_save() {
    let db = TestDb::pooled().await;
    seed(db.pool()).await;
    character(db.pool()).await;
    exec(
        db.pool(),
        "ALTER TABLE game.character ADD CONSTRAINT broken CHECK (level > 1) NOT VALID".to_owned(),
    )
    .await;
    assert!(try_character_save(db.pool()).await.is_err());
}
