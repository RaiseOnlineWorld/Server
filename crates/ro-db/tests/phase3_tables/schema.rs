//! The columns, constraints, indexes and comments of both tables, read from the catalog.

use super::*;

/// Columns of `table` in order: name, type, `NOT NULL`, identity.
async fn columns(pool: &PgPool, schema: &str, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT column_name || ' ' || data_type \
             || CASE is_nullable WHEN 'NO' THEN ' NOT NULL' ELSE '' END \
             || CASE is_identity WHEN 'YES' THEN ' IDENTITY ' || identity_generation ELSE '' END \
             FROM information_schema.columns \
             WHERE table_schema = '{schema}' AND table_name = '{table}' ORDER BY ordinal_position"
        ),
    )
    .await
}

/// Keys, checks and foreign keys of `table` by name, as Postgres prints them.
async fn constraints(pool: &PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT conname || ' ' || pg_get_constraintdef(oid) FROM pg_constraint \
             WHERE conrelid = '{table}'::regclass AND contype <> 'n' ORDER BY conname COLLATE \"C\""
        ),
    )
    .await
}

/// Indexes of `table` that no constraint owns.
async fn indexes(pool: &PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT indexdef FROM pg_indexes i WHERE schemaname || '.' || tablename = '{table}' \
             AND NOT EXISTS (SELECT FROM pg_constraint c WHERE c.conrelid = '{table}'::regclass \
             AND c.conname = i.indexname) ORDER BY indexdef COLLATE \"C\""
        ),
    )
    .await
}

/// Section 2 (columns) and section 3 (keys, constraints, indexes) of `mechanic_setting.md` and
/// `economy_log.md`.
#[tokio::test]
async fn columns_keys_checks_and_indexes_are_as_the_table_documents_say() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    assert_eq!(
        columns(pool, "content", "mechanic_setting").await,
        [
            "setting_key text NOT NULL",
            "value numeric NOT NULL",
            "unit text",
            "status text NOT NULL",
            "source text NOT NULL",
            "note text",
        ]
    );
    assert_eq!(
        constraints(pool, "content.mechanic_setting").await,
        [
            "mechanic_setting_pkey PRIMARY KEY (setting_key)",
            "mechanic_setting_source_check CHECK ((source <> ''::text))",
            "mechanic_setting_status_check CHECK ((status = ANY (ARRAY['verified'::text, \
             'observed'::text, 'guessed'::text])))",
        ]
    );
    assert_eq!(
        indexes(pool, "content.mechanic_setting").await,
        Vec::<String>::new()
    );
    assert_eq!(
        columns(pool, "game", "economy_log").await,
        [
            "log_id bigint NOT NULL IDENTITY ALWAYS",
            "occurred_at timestamp with time zone NOT NULL",
            "character_id bigint NOT NULL",
            "kind smallint NOT NULL",
            "reason smallint NOT NULL",
            "item_serial bigint",
            "item_id integer",
            "amount integer",
            "gold_delta bigint",
            "counterpart_kind smallint",
            "counterpart_id bigint",
            "currency_delta bigint",
        ]
    );
    assert_eq!(
        constraints(pool, "game.economy_log").await,
        [
            "economy_log_character_id_fkey FOREIGN KEY (character_id) REFERENCES \
             game.\"character\"(character_id) ON DELETE RESTRICT",
            "economy_log_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item(item_id) \
             ON DELETE RESTRICT",
            "economy_log_kind_check CHECK ((kind = ANY (ARRAY[1, 2, 3, 4, 5])))",
            "economy_log_payload_check CHECK (((reason >= 0) AND ((counterpart_id IS NULL) OR \
             (counterpart_kind IS NOT NULL)) AND (((kind = 1) AND (item_id IS NOT NULL) AND \
             (amount IS NOT NULL) AND (amount <> 0) AND (gold_delta IS NULL) AND \
             (currency_delta IS NULL)) OR ((kind = 2) AND (gold_delta IS NOT NULL) AND \
             (currency_delta IS NULL) AND (item_id IS NULL) AND (amount IS NULL) AND \
             (item_serial IS NULL)) OR ((kind = ANY (ARRAY[3, 4])) AND (currency_delta IS NOT NULL) \
             AND (currency_delta <> 0) AND (gold_delta IS NULL) AND (item_id IS NULL) AND \
             (amount IS NULL) AND (item_serial IS NULL)) OR ((kind = 5) AND \
             (counterpart_id IS NOT NULL) AND (currency_delta IS NULL) AND (gold_delta IS NULL) AND \
             (item_id IS NULL) AND (amount IS NULL) AND (item_serial IS NULL)))))",
            "economy_log_pkey PRIMARY KEY (log_id)",
        ]
    );
    assert_eq!(
        indexes(pool, "game.economy_log").await,
        [
            "CREATE INDEX economy_log_character_id_occurred_at_idx ON game.economy_log USING btree \
             (character_id, occurred_at)",
            "CREATE INDEX economy_log_item_id_idx ON game.economy_log USING btree (item_id)",
        ]
    );
}

/// The table comment, then `column: comment` for every column in order.
async fn comments(pool: &PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT line FROM (\
             SELECT 0 AS number, \
             coalesce(obj_description('{table}'::regclass, 'pg_class'), '(none)') AS line \
             UNION ALL \
             SELECT attnum, attname || ': ' || coalesce(col_description(attrelid, attnum), '(none)') \
             FROM pg_attribute \
             WHERE attrelid = '{table}'::regclass AND attnum > 0 AND NOT attisdropped\
             ) AS lines ORDER BY number"
        ),
    )
    .await
}

/// Naming standard N-24: a column Rise does not have is `server: new`, then what it holds; N-19:
/// an enum column ends with `; enum: <Name>`. The table comments are the approved texts.
#[tokio::test]
async fn comments_follow_the_naming_standard() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    assert_eq!(
        comments(pool, "content.mechanic_setting").await,
        [
            "server: named constants of regeneration, combat windows, death, loot and AI cadence; \
             never written by the import",
            "setting_key: server: new; constant name, equals a variant of the code enum MechanicKey",
            "value: server: new; value in the unit of the key",
            "unit: server: new; ms, cm, percent, factor, count or gold; NULL for a dimensionless \
             count",
            "status: server: new; verified, observed or guessed",
            "source: server: new; capture, session, document or HDKO file the value comes from",
            "note: server: new; free explanation",
        ]
    );
    assert_eq!(
        comments(pool, "game.economy_log").await,
        [
            "server: one row per committed item or gold exchange, append-only",
            "log_id: server: new; row number",
            "occurred_at: server: new; server time of the commit",
            "character_id: server: new; character whose items or gold changed",
            "kind: server: new; 1 = item, 2 = gold",
            "reason: server: new; why the row was written; decoded per row (>= 1000 server enum, \
             gold EGoldLossType, item gain EGiveItemType, item removal EItemDeleteOperationType)",
            "item_serial: server: new; serial of the item involved; NULL for a gold row; no \
             foreign key",
            "item_id: server: new; item table id of the item involved",
            "amount: server: new; signed item count, positive gained, negative removed",
            "gold_delta: server: new; signed change of carried gold",
            "counterpart_kind: server: new; other side kind; enum: EconomyCounterpartKind",
            "counterpart_id: server: new; npc id or, from Phase 4, the other character id; NULL \
             for ground, gm and test shop",
            "currency_delta: server: new; signed change of Cash (kind 3) or Action Points (kind 4)",
        ]
    );
}
