//! The quest id registry in the database: reading it, the checks of rules 5 and 9, and writing the
//! plan. Everything runs in the step's own transaction. Fixed statements are checked at compile time
//! (K81).

use std::collections::BTreeMap;

use sqlx::{AssertSqlSafe, PgConnection};

use super::plan::{FormerPath, MapRow, Plan, State};
use crate::error::ImportError;
use crate::ident::quote;

/// The progress table whose hash copies rule 9 protects.
const PROGRESS: &str = "game.quest_progress";

/// Blocks other writers of the two registry tables until the step's transaction ends.
pub(crate) async fn lock(conn: &mut PgConnection) -> Result<(), ImportError> {
    // runtime: a lock statement (K81)
    sqlx::query(
        "LOCK TABLE content.quest_map, content.quest_map_former_path IN SHARE ROW EXCLUSIVE MODE",
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The registry before the step, and `is_account_quest` of the quests of the last import.
pub(crate) async fn load(conn: &mut PgConnection) -> Result<State, ImportError> {
    let rows = sqlx::query_as!(
        MapRow,
        "SELECT quest_id, quest_path, name, quest_hash, quest_nation, first_build, last_seen_build, \
             removed_in_build \
         FROM content.quest_map ORDER BY quest_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let former = sqlx::query_as!(
        FormerPath,
        "SELECT quest_path, quest_id, replaced_in_build FROM content.quest_map_former_path \
         ORDER BY quest_path, replaced_in_build"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut account_quest = BTreeMap::new();
    if exists(conn, "content.quest").await? {
        let flags = sqlx::query!(
            "SELECT m.quest_path, q.is_account_quest FROM content.quest q \
             JOIN content.quest_map m ON m.quest_id = q.quest_id"
        )
        .fetch_all(&mut *conn)
        .await?;
        account_quest.extend(
            flags
                .into_iter()
                .map(|f| (f.quest_path, f.is_account_quest)),
        );
    }
    Ok(State {
        rows,
        former,
        account_quest,
    })
}

async fn exists(conn: &mut PgConnection, table: &str) -> Result<bool, ImportError> {
    let found = sqlx::query_scalar!(r#"SELECT to_regclass($1) IS NOT NULL AS "found!""#, table)
        .fetch_one(&mut *conn)
        .await?;
    Ok(found)
}

/// A foreign key to `content.quest_map`.
#[derive(Debug)]
struct Reference {
    schema: String,
    table: String,
    columns: Vec<String>,
    /// The `content.quest_map` columns, in the order of `columns`.
    parent_columns: Vec<String>,
}

/// Rule 5: the rows that refer to `quest_id`, per table (`schema.table: <rows>`), in every table with
/// a foreign key to `content.quest_map` except `synced` (the tables the import writes itself). The
/// keys are found in `pg_catalog`, so keys of any width and keys without an index are covered.
pub(crate) async fn references(
    conn: &mut PgConnection,
    quest_id: i32,
    synced: &[String],
) -> Result<(Vec<String>, i64), ImportError> {
    // `!`: expressions over catalog columns that are never NULL, which sqlx cannot infer.
    let keys = sqlx::query_as!(
        Reference,
        r#"SELECT n.nspname::text AS "schema!", t.relname::text AS "table!",
                ARRAY(SELECT a.attname::text FROM unnest(c.conkey) WITH ORDINALITY AS k (attnum, position)
                      JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.attnum
                      ORDER BY k.position) AS "columns!",
                ARRAY(SELECT a.attname::text FROM unnest(c.confkey) WITH ORDINALITY AS k (attnum, position)
                      JOIN pg_attribute a ON a.attrelid = c.confrelid AND a.attnum = k.attnum
                      ORDER BY k.position) AS "parent_columns!"
         FROM pg_constraint c JOIN pg_class t ON t.oid = c.conrelid
              JOIN pg_namespace n ON n.oid = t.relnamespace
         WHERE c.contype = 'f' AND c.confrelid = 'content.quest_map'::regclass AND c.conparentid = 0
         ORDER BY n.nspname, t.relname, c.conname"#
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut tables = Vec::new();
    let mut total = 0_i64;
    for key in keys {
        let name = format!("{}.{}", key.schema, key.table);
        if synced.contains(&name) {
            continue;
        }
        let list = |columns: &[String]| {
            columns
                .iter()
                .map(|c| quote(c))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let sql = format!(
            "SELECT count(*) FROM {}.{} WHERE ({}) = (SELECT {} FROM content.quest_map WHERE quest_id = $1)",
            quote(&key.schema),
            quote(&key.table),
            list(&key.columns),
            list(&key.parent_columns)
        );
        // runtime: built from the referring table and key columns found in `pg_catalog` (K81)
        let rows: i64 = sqlx::query_scalar(AssertSqlSafe(sql))
            .bind(quest_id)
            .fetch_one(&mut *conn)
            .await?;
        if rows > 0 {
            tables.push(format!("{name}: {rows}"));
            total = total.saturating_add(rows);
        }
    }
    Ok((tables, total))
}

/// Rule 9: progress rows of `quest_id` that carry `quest_hash`.
pub(crate) async fn progress_rows_with_hash(
    conn: &mut PgConnection,
    quest_id: i32,
    quest_hash: i32,
) -> Result<i64, ImportError> {
    if !exists(conn, PROGRESS).await? {
        return Ok(0);
    }
    let rows = sqlx::query_scalar!(
        r#"SELECT count(*) AS "rows!" FROM game.quest_progress WHERE quest_id = $1 AND quest_hash = $2"#,
        quest_id,
        quest_hash
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(rows)
}

/// Open progress rows of the quests in `quest_ids` (they are closed when the character loads,
/// `quest_progress.md` section 4).
pub(crate) async fn open_progress_rows(
    conn: &mut PgConnection,
    quest_ids: &[i32],
) -> Result<i64, ImportError> {
    if quest_ids.is_empty() || !exists(conn, PROGRESS).await? {
        return Ok(0);
    }
    let rows = sqlx::query_scalar!(
        r#"SELECT count(*) AS "rows!" FROM game.quest_progress WHERE completed = 0 AND quest_id = ANY($1)"#,
        quest_ids
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(rows)
}

/// Writes the rows of the plan that differ from `state`, new rows, and the former paths.
pub(crate) async fn write(
    conn: &mut PgConnection,
    state: &State,
    plan: &Plan,
) -> Result<(), ImportError> {
    let before: BTreeMap<i32, &MapRow> = state.rows.iter().map(|r| (r.quest_id, r)).collect();
    for row in &plan.rows {
        match before.get(&row.quest_id) {
            Some(old) if *old == row => {}
            Some(_) => {
                sqlx::query!(
                    "UPDATE content.quest_map SET quest_path = $2, name = $3, quest_hash = $4, \
                         quest_nation = $5, first_build = $6, last_seen_build = $7, removed_in_build = $8 \
                     WHERE quest_id = $1",
                    row.quest_id,
                    row.quest_path,
                    row.name,
                    row.quest_hash,
                    row.quest_nation,
                    row.first_build,
                    row.last_seen_build,
                    row.removed_in_build
                )
                .execute(&mut *conn)
                .await?;
            }
            None => {
                sqlx::query!(
                    "INSERT INTO content.quest_map (quest_id, quest_path, name, quest_hash, quest_nation, \
                     first_build, last_seen_build, removed_in_build) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                    row.quest_id,
                    row.quest_path,
                    row.name,
                    row.quest_hash,
                    row.quest_nation,
                    row.first_build,
                    row.last_seen_build,
                    row.removed_in_build
                )
                .execute(&mut *conn)
                .await?;
            }
        }
    }
    for former in &plan.former_added {
        sqlx::query!(
            "INSERT INTO content.quest_map_former_path (quest_path, quest_id, replaced_in_build) \
             VALUES ($1, $2, $3)",
            former.quest_path,
            former.quest_id,
            former.replaced_in_build
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
