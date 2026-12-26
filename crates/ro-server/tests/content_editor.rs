//! The content editor on the database (Phase 8 Tasks 22a and 22b, `ro_server::content_editor`): an edit is in
//! force after its commit and not before, one that breaks a rule leaves nothing, a lower rank writes nothing,
//! and an undo brings the value back. `RO_TEST_DB_URL` is mandatory (db category, never skipped).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use ro_content::overrides::{
    CellValue, ColumnEdit, EditId, EditRequest, EditTable, Editor, Form, RowKey, UndoFilter,
};
use ro_content::{ContentHandle, load_content};
use ro_db::test_support::TestDb;
use ro_db::{AccountAuthority, AccountRepo, PasswordHash, PgAccountRepo, PgPool};
use ro_login::panel::editor::{
    EditAction, EditReport, EditorFailure, EditorGateway, HistoryFilter,
};
use ro_server::content_editor::{ContentDesk, EditorBridge};
use ro_util::{AccountId, ItemId};
use sqlx::AssertSqlSafe;

#[path = "content_editor/drops.rs"]
mod drops;
#[path = "content_editor/jail.rs"]
mod jail;
#[path = "content_editor/window.rs"]
mod window;

const KNIFE: i32 = 110_010_041;
const START_MS: i64 = 1_797_000_000_000;

async fn exec(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// A row of `table` whose NOT NULL columns are 0, '' or false but for `set` (column and literal).
async fn insert(pool: &PgPool, table: &str, set: &[(&str, &str)]) {
    let cases: String = set
        .iter()
        .map(|(column, value)| format!("WHEN column_name = '{column}' THEN '{value}' "))
        .collect();
    exec(
        pool,
        &format!(
            "DO $$ DECLARE c text; v text; BEGIN \
             SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                    string_agg(CASE {cases} WHEN data_type = 'text' THEN '''''' \
                    WHEN data_type = 'boolean' THEN 'false' ELSE '0' END, ', ' \
                    ORDER BY ordinal_position) INTO c, v \
             FROM information_schema.columns WHERE table_schema = 'content' \
             AND table_name = '{table}' AND is_nullable = 'NO' AND column_default IS NULL; \
             EXECUTE format('INSERT INTO content.{table} (%s) VALUES (%s)', c, v); END $$"
        ),
    )
    .await;
}

struct Desk {
    db: TestDb,
    handle: ContentHandle,
    bridge: EditorBridge,
    /// The bridge's, for the game's own window.
    content: ContentDesk,
    gm: AccountId,
    accounts: PgAccountRepo,
}

/// The knife costs 1,000,000 and is sold in a list whose best buyer pays five times the usual share: only its
/// full-price flag (`sell_price` 1) keeps the list from buying it back above its price.
async fn desk() -> Desk {
    let db = TestDb::pooled().await;
    let pool = db.pool().clone();
    exec(
        &pool,
        &format!(
            "INSERT INTO content.build_info VALUES (1, '2026-12-04'); {}",
            ro_content::test_support::NO_IMPORTED_NAMES
        ),
    )
    .await;
    let knife = KNIFE.to_string();
    let item = [
        ("item_id", knife.as_str()),
        ("damage", "8"),
        ("buy_price", "1000000"),
        ("sell_price", "1"),
    ];
    insert(&pool, "item", &item).await;
    let offer = [("selling_group_id", "201"), ("item_id", knife.as_str())];
    insert(&pool, "npc_shop_item", &offer).await;
    insert(&pool, "premium_type", &[("item_sell_percent", "500")]).await;
    let accounts = PgAccountRepo::new(pool.clone());
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let gm = accounts.create("EditorGm", &hash).await.unwrap().id;
    accounts.set_authority("EditorGm", 0).await.unwrap();
    let handle = ContentHandle::new(load_content(&pool).await.unwrap());
    let content = ContentDesk::new(pool, handle.clone());
    let bridge = EditorBridge::new(content.clone(), None);
    Desk {
        db,
        handle,
        bridge,
        content,
        gm,
        accounts,
    }
}

impl Desk {
    fn editor(&self, at_ms: i64) -> Editor {
        Editor {
            account: self.gm,
            at_ms,
            reason: "a test".to_owned(),
        }
    }

    fn edit(&self, at_ms: i64, column: &str, seen: i64, wanted: i64) -> EditAction {
        EditAction::Edit(EditRequest {
            editor: self.editor(at_ms),
            table: EditTable::Item,
            row: RowKey::one(KNIFE),
            form: Form::Loaded,
            columns: vec![ColumnEdit {
                column: column.to_owned(),
                seen: CellValue::Integer(seen),
                wanted: CellValue::Integer(wanted),
            }],
        })
    }

    /// The knife's damage in the running game.
    fn damage(&self) -> i32 {
        let content = self.handle.snapshot();
        content.items.get(ItemId(KNIFE)).unwrap().damage
    }

    /// Rows of the history and of the values that lie over the imported ones.
    async fn stored(&self) -> (i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM game.content_edit), \
             (SELECT count(*) FROM content.imported_value_override WHERE is_enabled)",
        )
        .fetch_one(self.db.pool())
        .await
        .unwrap()
    }

    async fn newest(&self) -> EditId {
        let (edits, _) = self
            .bridge
            .history(HistoryFilter::default(), 0)
            .await
            .unwrap();
        EditId(edits[0].id)
    }
}

fn becomes(report: &EditReport) -> Vec<CellValue> {
    report.changes.iter().map(|c| c.becomes).collect()
}

#[tokio::test]
async fn an_edit_is_in_force_after_the_commit_and_a_preview_leaves_nothing() {
    let d = desk().await;
    let action = d.edit(START_MS, "damage", 8, 15);
    let shown = d.bridge.run(action.clone(), false).await.unwrap();
    assert_eq!(becomes(&shown), [CellValue::Integer(15)]);
    assert_eq!((d.damage(), d.stored().await), (8, (0, 0)));

    let written = d.bridge.run(action.clone(), true).await.unwrap();
    assert_eq!(written, shown, "it does what it showed");
    assert_eq!((d.damage(), d.stored().await), (15, (1, 1)));
    // The same form again: somebody changed the value since it was opened.
    let again = d.bridge.run(d.edit(START_MS, "damage", 8, 20), true).await;
    assert!(matches!(again, Err(EditorFailure::Refused(_))), "{again:?}");
    assert_eq!(d.damage(), 15);
    // After a restart, too.
    let loaded = load_content(d.db.pool()).await.unwrap();
    assert_eq!(loaded.items.get(ItemId(KNIFE)).unwrap().damage, 15);
}

#[tokio::test]
async fn an_edit_that_breaks_a_rule_writes_nothing() {
    let d = desk().await;
    for commit in [false, true] {
        let action = d.edit(START_MS, "sell_price", 1, 0);
        let Err(EditorFailure::Refused(why)) = d.bridge.run(action, commit).await else {
            panic!("the list would buy the knife back above its price");
        };
        assert!(why.contains("breaks a rule"), "{why}");
        assert_eq!(d.stored().await, (0, 0));
        let content = d.handle.snapshot();
        assert!(
            content
                .items
                .get(ItemId(KNIFE))
                .unwrap()
                .sells_at_full_price
        );
    }
}

/// The rank is looked at in the transaction of the edit, whatever session it comes from.
#[tokio::test]
async fn a_lower_rank_writes_nothing() {
    let d = desk().await;
    for rank in [1, 250, 255] {
        d.accounts.set_authority("EditorGm", rank).await.unwrap();
        let refused = d.bridge.run(d.edit(START_MS, "damage", 8, 15), true).await;
        assert!(matches!(refused, Err(EditorFailure::Refused(_))), "{rank}");
        assert_eq!(d.bridge.gm_password(d.gm).await.unwrap(), None);
    }
    assert_eq!((d.damage(), d.stored().await), (8, (0, 0)));
}

#[tokio::test]
async fn an_undo_brings_the_imported_value_back() {
    let d = desk().await;
    d.bridge
        .run(d.edit(START_MS, "damage", 8, 15), true)
        .await
        .unwrap();
    let undo = EditAction::UndoOne {
        id: d.newest().await,
        editor: d.editor(START_MS + 1_000),
    };
    d.bridge.run(undo.clone(), true).await.unwrap();
    // The history grows, the value is the imported one, and nothing lies over it.
    assert_eq!((d.damage(), d.stored().await), (8, (2, 0)));
    let twice = d.bridge.run(undo, true).await;
    assert!(matches!(twice, Err(EditorFailure::Refused(_))), "{twice:?}");
}

#[tokio::test]
async fn everything_since_a_time_goes_back_together() {
    let d = desk().await;
    for (at, from, to) in [(0, 8, 10), (60_000, 10, 20), (120_000, 20, 30)] {
        d.bridge
            .run(d.edit(START_MS + at, "damage", from, to), true)
            .await
            .unwrap();
    }
    let since = |account| EditAction::UndoSince {
        filter: UndoFilter {
            from_ms: START_MS + 60_000,
            account,
            table: None,
        },
        editor: d.editor(START_MS + 200_000),
    };
    let of_another = d
        .bridge
        .run(since(Some(AccountId(d.gm.0 + 1))), true)
        .await
        .unwrap();
    assert_eq!(of_another, EditReport::default());
    assert_eq!(d.damage(), 30);
    let undone = d.bridge.run(since(Some(d.gm)), true).await.unwrap();
    assert_eq!(becomes(&undone), [CellValue::Integer(10)]);
    assert_eq!((d.damage(), d.stored().await), (10, (4, 1)));
}
