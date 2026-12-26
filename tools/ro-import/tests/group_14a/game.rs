//! Behaviour of the game-table constraints (section 3 and 6 of `account.md`, `character.md`,
//! `character_punishment.md`, `character_skillbar.md`, `character_saved_skill.md`). Each test has its own
//! database with the group (and `content.magic`, the skill bar's key target) imported.

use std::borrow::Cow;

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::run_import;
use sqlx::AssertSqlSafe;

use super::common::{texts, violated};
use super::group_options;

const CHECK: &str = "23514";
const FOREIGN_KEY: &str = "23503";
const UNIQUE: &str = "23505";
/// `ON DELETE RESTRICT`
const RESTRICT: &str = "23001";
/// A value for a `GENERATED ALWAYS` identity without `OVERRIDING SYSTEM VALUE`.
const GENERATED_ALWAYS: &str = "428C9";

/// A skill of the snapshot (magic.md section 6) and a number that is no skill (0 = empty slot).
const SKILL: i64 = 29_923_582;
const NO_SKILL: i64 = 0;

/// A placeholder in the form of an argon2id PHC string; not the hash of any password.
const HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHQ$aGFzaGhhc2hoYXNo";

/// A migrated database with the group and `content.magic` imported.
async fn imported() -> TestDb {
    let db = TestDb::pooled().await;
    let (_dir, options) = group_options(&["magic"]);
    run_import(db.pool(), &options).await.unwrap();
    let no_skill = texts(
        db.pool(),
        &format!("SELECT count(*)::text FROM content.magic WHERE magic_id = {NO_SKILL}"),
    )
    .await;
    assert_eq!(no_skill, ["0"]);
    db
}

/// Runs the statements in one transaction and commits; the SQLSTATE of the first failure.
async fn transaction(pool: &PgPool, statements: &[String]) -> Result<(), String> {
    fn code(error: &sqlx::Error) -> String {
        match error {
            sqlx::Error::Database(e) => e.code().map_or_else(String::new, Cow::into_owned),
            other => panic!("{other}"),
        }
    }
    let mut tx = pool.begin().await.unwrap();
    for statement in statements {
        if let Err(e) = sqlx::raw_sql(AssertSqlSafe(statement.clone()))
            .execute(&mut *tx)
            .await
        {
            return Err(code(&e));
        }
    }
    tx.commit().await.map_err(|e| code(&e))
}

async fn one(pool: &PgPool, statement: String) -> Result<(), String> {
    transaction(pool, &[statement]).await
}

fn account(login: &str, nation: &str) -> String {
    format!(
        "INSERT INTO game.account (login_name, password_hash, nation) VALUES ('{login}', '{HASH}', {nation})"
    )
}

fn account_id(login: &str) -> String {
    format!("(SELECT account_id FROM game.account WHERE login_name = '{login}')")
}

fn character_id(name: &str) -> String {
    format!(
        "(SELECT character_id FROM game.character WHERE name = '{name}' AND deleted_at IS NULL)"
    )
}

/// A level-1 warrior of nation 1 (race 8, class 106) of `login` in `slot`, with `changes` applied.
fn character(login: &str, name: &str, slot: i64, changes: &[(&str, &str)]) -> String {
    let mut columns: Vec<(&str, String)> = vec![
        ("account_id", account_id(login)),
        ("slot", slot.to_string()),
        ("name", format!("'{name}'")),
        ("nation", "1".to_owned()),
        ("race", "8".to_owned()),
        ("class", "106".to_owned()),
        ("health", "41".to_owned()),
        ("mana", "21".to_owned()),
        ("strength", "70".to_owned()),
        ("stamina", "70".to_owned()),
        ("dexterity", "60".to_owned()),
        ("intelligence", "50".to_owned()),
        ("charisma", "40".to_owned()),
        ("stat_points", "10".to_owned()),
        ("skill_point0", "0".to_owned()),
        ("zone_id", "7000".to_owned()),
        ("position_x", "-103610".to_owned()),
        ("position_y", "-2891".to_owned()),
        ("position_z", "-57".to_owned()),
        ("rotation_yaw", "0".to_owned()),
        ("skin_color_index", "0".to_owned()),
        ("eye_index", "0".to_owned()),
        ("hair_index", "0".to_owned()),
        ("hair_color", "-1".to_owned()),
        ("eye_color", "0".to_owned()),
        ("lip_edge_color", "0".to_owned()),
        ("lip_center_color", "0".to_owned()),
        ("eye_shadow_color", "0".to_owned()),
        ("eyelash_color", "0".to_owned()),
        ("head_tattoo_image_index", "255".to_owned()),
        ("tattoo_color", "0".to_owned()),
        ("mask_scalar", "16".to_owned()),
        ("fade_distance", "1".to_owned()),
        ("morph_array", "decode(repeat('00', 123), 'hex')".to_owned()),
    ];
    for (column, value) in changes {
        match columns.iter_mut().find(|(c, _)| c == column) {
            Some(entry) => entry.1 = (*value).to_owned(),
            None => columns.push((column, (*value).to_owned())),
        }
    }
    let names: Vec<&str> = columns.iter().map(|(c, _)| *c).collect();
    let values: Vec<&str> = columns.iter().map(|(_, v)| v.as_str()).collect();
    format!(
        "INSERT INTO game.character ({}) VALUES ({})",
        names.join(", "),
        values.join(", ")
    )
}

#[tokio::test]
async fn accounts_refuse_what_the_design_forbids() {
    let db = imported().await;
    let pool = db.pool();
    assert_eq!(one(pool, account("Ali", "1")).await, Ok(()));
    // the same name in another case, also with the Turkish dotless i (account.md section 3)
    assert_eq!(one(pool, account("ALI", "NULL")).await, Err(UNIQUE.into()));
    assert_eq!(one(pool, account("alı", "NULL")).await, Err(CHECK.into()));
    assert_eq!(one(pool, account("Al", "NULL")).await, Err(CHECK.into()));
    assert_eq!(one(pool, account("a?b=c", "NULL")).await, Err(CHECK.into()));
    assert_eq!(
        one(pool, account(&"a".repeat(33), "NULL")).await,
        Err(CHECK.into())
    );
    assert_eq!(
        one(pool, account("Ali.Kaan-2_x", "NULL")).await,
        Ok(()),
        "the allowed characters"
    );
    // a readable password can never be stored
    assert_eq!(
        one(
            pool,
            "INSERT INTO game.account (login_name, password_hash) VALUES ('plain', 'not-a-hash')"
                .to_owned()
        )
        .await,
        Err(CHECK.into())
    );
    assert_eq!(
        one(
            pool,
            format!(
                "INSERT INTO game.account (login_name, password_hash, status) VALUES ('closing', '{HASH}', 'banned')"
            )
        )
        .await,
        Err(CHECK.into())
    );
    assert_eq!(
        one(
            pool,
            format!(
                "INSERT INTO game.account (login_name, password_hash, bank_money) VALUES ('poor', '{HASH}', -1)"
            )
        )
        .await,
        Err(CHECK.into())
    );
    // ids come from the identity only, and must fit the int32 of the wire
    assert_eq!(
        one(
            pool,
            format!(
                "INSERT INTO game.account (account_id, login_name, password_hash) VALUES (5, 'chosen', '{HASH}')"
            )
        )
        .await,
        Err(GENERATED_ALWAYS.into())
    );
    assert_eq!(
        one(
            pool,
            format!(
                "INSERT INTO game.account (account_id, login_name, password_hash) OVERRIDING SYSTEM VALUE VALUES (2147483648, 'wide', '{HASH}')"
            )
        )
        .await,
        Err(CHECK.into())
    );
    // the defaults of a new account
    assert_eq!(
        texts(
            pool,
            "SELECT concat_ws(' ', authority, coalesce(nation::text, 'none'), status, bank_money, created_at IS NOT NULL, last_login_at IS NULL) FROM game.account WHERE login_name = 'Ali.Kaan-2_x'"
        )
        .await,
        ["1 none active 0 t t"]
    );
}

#[tokio::test]
async fn characters_refuse_what_the_design_forbids() {
    let db = imported().await;
    let pool = db.pool();
    assert_eq!(one(pool, account("ali", "1")).await, Ok(()));
    assert_eq!(one(pool, account("nonation", "NULL")).await, Ok(()));
    assert_eq!(one(pool, character("ali", "Hero_1", 0, &[])).await, Ok(()));

    let refused: Vec<(&str, String, &str)> = vec![
        (
            "name in another case",
            character("ali", "HERO_1", 1, &[]),
            UNIQUE,
        ),
        ("dotless i", character("ali", "Herı", 1, &[]), CHECK),
        ("too short", character("ali", "Hi", 1, &[]), CHECK),
        ("too long", character("ali", &"h".repeat(21), 1, &[]), CHECK),
        ("a dot", character("ali", "He.ro", 1, &[]), CHECK),
        ("slot taken", character("ali", "Second", 0, &[]), UNIQUE),
        ("fifth slot", character("ali", "Fifth", 4, &[]), CHECK),
        (
            "other nation",
            character(
                "ali",
                "Other",
                1,
                &[("nation", "2"), ("race", "0"), ("class", "206")],
            ),
            FOREIGN_KEY,
        ),
        (
            "account without nation",
            character("nonation", "Orphan", 0, &[]),
            FOREIGN_KEY,
        ),
        (
            "illegal race and class",
            character("ali", "Mixed", 1, &[("class", "108")]),
            FOREIGN_KEY,
        ),
        (
            "Kurian class 115",
            character("ali", "Kurian", 1, &[("class", "115")]),
            FOREIGN_KEY,
        ),
        (
            "level 101",
            character("ali", "Too_high", 1, &[("level", "101")]),
            FOREIGN_KEY,
        ),
        (
            // character_zone_id_fkey (cross-group migration, P64): zone 1 is no content.zone_definition row
            "unknown zone",
            character("ali", "Nowhere", 1, &[("zone_id", "1")]),
            FOREIGN_KEY,
        ),
        (
            "strength 256",
            character("ali", "Strong", 1, &[("strength", "256")]),
            CHECK,
        ),
        (
            "negative gold",
            character("ali", "Poor", 1, &[("gold", "-1")]),
            CHECK,
        ),
        (
            "negative experience",
            character("ali", "Lost", 1, &[("experience", "-1")]),
            CHECK,
        ),
        (
            "skin index 256",
            character("ali", "Skin", 1, &[("skin_color_index", "256")]),
            CHECK,
        ),
        (
            "121 morph bytes",
            character(
                "ali",
                "Short_morph",
                1,
                &[("morph_array", "decode(repeat('00', 121), 'hex')")],
            ),
            CHECK,
        ),
        (
            "chosen id",
            character("ali", "Chosen", 1, &[])
                .replace(
                    "INSERT INTO game.character (",
                    "INSERT INTO game.character (character_id, ",
                )
                .replace("VALUES (", "VALUES (7, "),
            GENERATED_ALWAYS,
        ),
    ];
    for (what, statement, code) in &refused {
        assert_eq!(
            one(pool, statement.clone()).await,
            Err((*code).to_owned()),
            "{what}"
        );
    }
    // vacuum guard: every case above ran
    assert_eq!(refused.len(), 19);

    // four characters at most
    for (slot, name) in [(1, "Second"), (2, "Third"), (3, "Fourth")] {
        assert_eq!(one(pool, character("ali", name, slot, &[])).await, Ok(()));
    }
    for slot in 0..=3 {
        assert_eq!(
            one(pool, character("ali", "Fifth", slot, &[])).await,
            Err(UNIQUE.into()),
            "slot {slot}"
        );
    }
    // a zone a character stands in cannot be deleted (character_zone_id_fkey, ON DELETE RESTRICT); zone
    // 16000 (the old number of L_SoloDungeon) has no zone_map row since K316 (content 0550), so only the
    // character holds it
    assert_eq!(
        one(
            pool,
            "UPDATE game.character SET zone_id = 16000 WHERE name = 'Hero_1'".to_owned()
        )
        .await,
        Ok(())
    );
    assert_eq!(
        violated(
            pool,
            "DELETE FROM content.zone_definition WHERE zone_id = 16000"
        )
        .await
        .as_deref(),
        Some("character_zone_id_fkey")
    );
    // an account with characters cannot be deleted
    assert_eq!(
        one(
            pool,
            "DELETE FROM game.account WHERE login_name = 'ali'".to_owned()
        )
        .await,
        Err(RESTRICT.into())
    );

    // deletion frees slot and name at once (character.md decision 9)
    assert_eq!(
        one(
            pool,
            "UPDATE game.character SET deleted_at = now() WHERE name IN ('Hero_1', 'Fourth')"
                .to_owned()
        )
        .await,
        Ok(())
    );
    assert_eq!(one(pool, character("ali", "HERO_1", 0, &[])).await, Ok(()));
    // restoring needs a free slot and a free name: a rename in the same transaction
    let restore = |changes: &str| {
        format!(
            "UPDATE game.character SET deleted_at = NULL{changes} WHERE name = 'Hero_1' AND deleted_at IS NOT NULL"
        )
    };
    assert_eq!(one(pool, restore("")).await, Err(UNIQUE.into()));
    assert_eq!(one(pool, restore(", slot = 3")).await, Err(UNIQUE.into()));
    assert_eq!(
        one(pool, restore(", slot = 3, name = 'Restored'")).await,
        Ok(())
    );
    assert_eq!(
        texts(
            pool,
            "SELECT string_agg(slot || ' ' || name || ' ' || (deleted_at IS NULL), ', ' ORDER BY deleted_at NULLS FIRST, slot) FROM game.character"
        )
        .await,
        ["0 HERO_1 true, 1 Second true, 2 Third true, 3 Restored true, 3 Fourth false"]
    );
}

#[tokio::test]
async fn a_nation_transfer_changes_account_and_characters_in_one_deferred_transaction() {
    let db = imported().await;
    let pool = db.pool();
    assert_eq!(one(pool, account("kaan", "1")).await, Ok(()));
    assert_eq!(one(pool, character("kaan", "Mover", 0, &[])).await, Ok(()));
    let transfer = [
        "UPDATE game.account SET nation = 2 WHERE login_name = 'kaan'".to_owned(),
        "UPDATE game.character SET nation = 2, race = 0, class = 206 WHERE name = 'Mover'"
            .to_owned(),
    ];
    // without deferring, the first statement breaks the nation key
    assert_eq!(transaction(pool, &transfer).await, Err(FOREIGN_KEY.into()));
    let mut deferred = vec!["SET CONSTRAINTS ALL DEFERRED".to_owned()];
    deferred.extend(transfer.iter().cloned());
    assert_eq!(transaction(pool, &deferred).await, Ok(()));
    assert_eq!(
        texts(
            pool,
            "SELECT a.nation || ' ' || c.nation || ' ' || c.race || ' ' || c.class FROM game.account a JOIN game.character c USING (account_id)"
        )
        .await,
        ["2 2 0 206"]
    );
}

#[tokio::test]
async fn punishments_skill_bars_and_saved_skills_refuse_what_the_design_forbids() {
    let db = imported().await;
    let pool = db.pool();
    assert_eq!(one(pool, account("ali", "1")).await, Ok(()));
    assert_eq!(one(pool, character("ali", "Hero", 0, &[])).await, Ok(()));
    let hero = character_id("Hero");
    let ali = account_id("ali");

    let punishment = |owners: &str, values: &str, ends: &str| {
        format!(
            "INSERT INTO game.character_punishment ({owners}, punishment_type, starts_at, ends_at) VALUES ({values}, 1, '2026-12-07T10:00:00Z', {ends})"
        )
    };
    let cases: Vec<(&str, String, Result<(), String>)> = vec![
        (
            "character ban",
            punishment("character_id", &hero, "NULL"),
            Ok(()),
        ),
        (
            "account ban, lifted before it started",
            punishment("account_id", &ali, "'2026-12-07T10:00:00Z'"),
            Ok(()),
        ),
        (
            "no owner",
            punishment("character_id", "NULL", "NULL"),
            Err(CHECK.into()),
        ),
        (
            "two owners",
            punishment(
                "account_id, character_id",
                &format!("{ali}, {hero}"),
                "NULL",
            ),
            Err(CHECK.into()),
        ),
        (
            "ends before it starts",
            punishment("character_id", &hero, "'2026-12-07T09:59:59Z'"),
            Err(CHECK.into()),
        ),
        (
            "unknown character",
            punishment("character_id", "999999", "NULL"),
            Err(FOREIGN_KEY.into()),
        ),
    ];
    let bar = |bar: i64, slot: i64, magic: i64| {
        format!(
            "INSERT INTO game.character_skillbar (character_id, bar, slot, magic_id) VALUES ({hero}, {bar}, {slot}, {magic})"
        )
    };
    let saved = |character: &str, magic: i64| {
        format!(
            "INSERT INTO game.character_saved_skill (character_id, magic_id, expires_at) VALUES ({character}, {magic}, now() + interval '1 hour')"
        )
    };
    let more: Vec<(&str, String, Result<(), String>)> = vec![
        ("skill on the bar", bar(0, 0, SKILL), Ok(())),
        ("last slot", bar(7, 9, SKILL), Ok(())),
        ("same slot twice", bar(0, 0, SKILL), Err(UNIQUE.into())),
        ("bar 8", bar(8, 0, SKILL), Err(CHECK.into())),
        ("slot 10", bar(0, 10, SKILL), Err(CHECK.into())),
        (
            "empty slot as a row",
            bar(1, 1, NO_SKILL),
            Err(FOREIGN_KEY.into()),
        ),
        ("saved buff", saved(&hero, SKILL), Ok(())),
        ("same buff twice", saved(&hero, SKILL), Err(UNIQUE.into())),
        (
            "unknown skill",
            saved(&hero, NO_SKILL),
            Err(FOREIGN_KEY.into()),
        ),
        (
            "unknown character",
            saved("999999", SKILL),
            Err(FOREIGN_KEY.into()),
        ),
        (
            "delete a character with rows",
            "DELETE FROM game.character WHERE name = 'Hero'".to_owned(),
            Err(RESTRICT.into()),
        ),
    ];
    let mut ran = 0;
    for (what, statement, expected) in cases.into_iter().chain(more) {
        assert_eq!(one(pool, statement).await, expected, "{what}");
        ran += 1;
    }
    // vacuum guard: every case above ran
    assert_eq!(ran, 17);
    assert_eq!(
        texts(
            pool,
            "SELECT concat_ws(' ', count(*), bool_and(NOT is_ip_address_affected AND NOT is_hardware_affected AND parameters = '')) FROM game.character_punishment"
        )
        .await,
        ["2 t"]
    );
}
