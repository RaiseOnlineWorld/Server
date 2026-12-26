//! The drop tables in the browser editor: a GM's chance empties the measurement of the old one (K239, K266;
//! P9-290), and a GM adds and removes slots and group members, each taken back whole (P9-289).

use super::*;
use ro_content::overrides::NewRow;
use serde_json::Value;

const MONSTER: i32 = 750;
const GROUP: i32 = 3;
const MEASURED: &str = "2026-12-20";

/// Monster 750 with one slot of group 3, whose one member is the knife; the slot's chance and the member's weight
/// were measured in a recording of `MEASURED`.
async fn drops(d: &Desk) {
    exec(
        d.db.pool(),
        &format!(
            "ALTER TABLE content.monster_drop_table DROP CONSTRAINT monster_drop_table_npc_id_fkey; \
             INSERT INTO content.monster_drop_table (npc_id, drop_table_id) VALUES ({MONSTER}, {MONSTER}); \
             INSERT INTO content.monster_drop_group (drop_group_id) VALUES ({GROUP}); \
             INSERT INTO content.monster_drop_group_item \
                 (drop_group_id, member_number, item_id, amount, duration, expiration_time, weight, verified_on) \
             VALUES ({GROUP}, 1, {KNIFE}, 1, 0, 0, 40, '{MEASURED}'); \
             INSERT INTO content.monster_drop_slot \
                 (drop_table_id, slot_number, drop_group_id, drop_rate, rune_type, verified_on, \
                  measured_kills, measured_boxes, measured_finds) \
             VALUES ({MONSTER}, 1, {GROUP}, 300, 0, '{MEASURED}', 40, 30, 3)"
        ),
    )
    .await;
    let content = load_content(d.db.pool()).await.unwrap();
    d.handle.replace(content).unwrap();
}

impl Desk {
    fn drop_edit(
        &self,
        at_ms: i64,
        table: EditTable,
        row: RowKey,
        column: &str,
        seen: i64,
        wanted: i64,
    ) -> EditAction {
        EditAction::Edit(EditRequest {
            editor: self.editor(at_ms),
            table,
            row,
            form: Form::Loaded,
            columns: vec![ColumnEdit {
                column: column.to_owned(),
                seen: CellValue::Integer(seen),
                wanted: CellValue::Integer(wanted),
            }],
        })
    }

    /// The slot's chance and its measurement: the day, kills, boxes, finds.
    async fn slot(
        &self,
    ) -> (
        Option<i32>,
        Option<String>,
        Option<i32>,
        Option<i32>,
        Option<i32>,
    ) {
        sqlx::query_as(
            "SELECT drop_rate, verified_on::text, measured_kills, measured_boxes, measured_finds \
             FROM content.monster_drop_slot",
        )
        .fetch_one(self.db.pool())
        .await
        .unwrap()
    }

    /// The slots of the monster: number and chance.
    async fn slots(&self) -> Vec<(i16, Option<i32>)> {
        sqlx::query_as(
            "SELECT slot_number, drop_rate FROM content.monster_drop_slot ORDER BY slot_number",
        )
        .fetch_all(self.db.pool())
        .await
        .unwrap()
    }

    /// The member numbers of the group.
    async fn members(&self) -> Vec<i16> {
        sqlx::query_scalar(
            "SELECT member_number FROM content.monster_drop_group_item ORDER BY member_number",
        )
        .fetch_all(self.db.pool())
        .await
        .unwrap()
    }

    /// The whole member `number` as `to_jsonb` gives it.
    async fn whole_member(&self, number: i16) -> Value {
        let text: String = sqlx::query_scalar(
            "SELECT to_jsonb(t)::text FROM content.monster_drop_group_item t WHERE member_number = $1",
        )
        .bind(number)
        .fetch_one(self.db.pool())
        .await
        .unwrap();
        serde_json::from_str(&text).unwrap()
    }

    /// The member's amount, weight and the day its weight was measured.
    async fn member(&self) -> (i32, i32, Option<String>) {
        sqlx::query_as(
            "SELECT amount, weight, verified_on::text FROM content.monster_drop_group_item",
        )
        .fetch_one(self.db.pool())
        .await
        .unwrap()
    }
}

/// The day and the sample belong to the measured value: left beside a GM's value, they would say it was
/// measured. The runes and the amount are no chance, so they keep them; an undo brings the chance back
/// without them, until the next measurement writes them again.
#[tokio::test]
async fn a_chance_a_gm_changes_loses_its_measurement() {
    let d = desk().await;
    drops(&d).await;
    let slot = RowKey::two(MONSTER, 1);
    let member = RowKey::two(GROUP, 1);
    let measured = Some(MEASURED.to_owned());
    let slot_table = EditTable::MonsterDropSlot;
    let member_table = EditTable::MonsterDropGroupItem;

    // vacuum guard: the measurement is there before
    let before = (Some(300), measured.clone(), Some(40), Some(30), Some(3));
    assert_eq!(d.slot().await, before);
    assert_eq!(d.member().await, (1, 40, measured.clone()));

    let runes = d.drop_edit(START_MS, slot_table, slot, "rune_type", 0, 5);
    d.bridge.run(runes, true).await.unwrap();
    let amount = d.drop_edit(START_MS, member_table, member, "amount", 1, 2);
    d.bridge.run(amount, true).await.unwrap();
    assert_eq!(d.slot().await, before);
    assert_eq!(d.member().await, (2, 40, measured.clone()));

    // A preview writes nothing.
    let chance = d.drop_edit(START_MS + 1_000, slot_table, slot, "drop_rate", 300, 500);
    d.bridge.run(chance.clone(), false).await.unwrap();
    assert_eq!(d.slot().await, before);
    d.bridge.run(chance, true).await.unwrap();
    assert_eq!(d.slot().await, (Some(500), None, None, None, None));
    let weight = d.drop_edit(START_MS + 1_000, member_table, member, "weight", 40, 60);
    d.bridge.run(weight, true).await.unwrap();
    assert_eq!(d.member().await, (2, 60, None));

    let undo = EditAction::UndoSince {
        filter: UndoFilter {
            from_ms: START_MS + 1_000,
            account: None,
            table: None,
        },
        editor: d.editor(START_MS + 2_000),
    };
    d.bridge.run(undo, true).await.unwrap();
    assert_eq!(d.slot().await, (Some(300), None, None, None, None));
    assert_eq!(d.member().await, (2, 40, None));
    // Each value has its line in the history: four edits and two undone.
    assert_eq!(d.stored().await, (6, 0));
}

fn new_slot(number: i32, item: i64) -> NewRow {
    NewRow {
        table: EditTable::MonsterDropSlot,
        row: RowKey::two(MONSTER, number),
        values: vec![
            ("item_id", CellValue::Integer(item)),
            ("drop_group_id", CellValue::Null),
            ("drop_rate", CellValue::Integer(150)),
            ("rune_type", CellValue::Integer(0)),
        ],
    }
}

/// A slot a GM adds is in the table after the commit, with a line of the history and the GM's reason, and an
/// undo takes it away again. What it names must exist, and its place must be free.
#[tokio::test]
async fn a_gm_adds_a_slot_and_takes_it_back() {
    let d = desk().await;
    drops(&d).await;
    let add = EditAction::AddRow {
        editor: d.editor(START_MS),
        row: new_slot(2, i64::from(KNIFE)),
    };
    let shown = d.bridge.run(add.clone(), false).await.unwrap();
    assert_eq!(shown.rows.len(), 1);
    assert_eq!(shown.changes, []);
    // vacuum guard: a preview writes nothing
    assert_eq!(d.slots().await, [(1, Some(300))]);
    assert_eq!(d.stored().await, (0, 0));

    d.bridge.run(add.clone(), true).await.unwrap();
    assert_eq!(d.slots().await, [(1, Some(300)), (2, Some(150))]);
    assert_eq!(d.stored().await, (1, 0));
    let (reason, column): (String, String) =
        sqlx::query_as("SELECT reason, column_name FROM game.content_edit WHERE old_value IS NULL")
            .fetch_one(d.db.pool())
            .await
            .unwrap();
    assert_eq!((reason.as_str(), column.as_str()), ("a test", "*"));

    let again = d.bridge.run(add, true).await;
    assert!(
        matches!(&again, Err(EditorFailure::Refused(why)) if why.contains("there already")),
        "{again:?}"
    );
    let nowhere = EditAction::AddRow {
        editor: d.editor(START_MS),
        row: new_slot(3, 999_999_999),
    };
    let missing = d.bridge.run(nowhere, true).await;
    assert_eq!(
        missing,
        Err(EditorFailure::Refused(
            "there is no item 999999999".to_owned()
        ))
    );
    assert_eq!(d.stored().await, (1, 0));

    let undo = EditAction::UndoOne {
        id: d.newest().await,
        editor: d.editor(START_MS + 1_000),
    };
    d.bridge.run(undo, true).await.unwrap();
    assert_eq!(d.slots().await, [(1, Some(300))]);
    assert_eq!(d.stored().await, (2, 0));
}

/// A removal writes only the row the page showed; its undo puts back the whole row, its conditions and its
/// measurement included. A lower rank removes nothing.
#[tokio::test]
async fn a_removed_member_comes_back_whole() {
    let d = desk().await;
    drops(&d).await;
    exec(
        d.db.pool(),
        &format!(
            "INSERT INTO content.monster_drop_group_item \
                 (drop_group_id, member_number, item_id, amount, duration, expiration_time, weight, \
                  verified_on, is_active) \
             VALUES ({GROUP}, 2, {KNIFE}, 3, 0, 0, 60, '{MEASURED}', false)"
        ),
    )
    .await;
    let content = load_content(d.db.pool()).await.unwrap();
    d.handle.replace(content).unwrap();
    let before = d.whole_member(2).await;
    let remove = |seen: Option<Value>| EditAction::RemoveRow {
        editor: d.editor(START_MS),
        table: EditTable::MonsterDropGroupItem,
        row: RowKey::two(GROUP, 2),
        seen,
    };

    d.accounts.set_authority("EditorGm", 250).await.unwrap();
    let lower = d.bridge.run(remove(None), true).await;
    assert!(matches!(lower, Err(EditorFailure::Refused(_))), "{lower:?}");
    d.accounts.set_authority("EditorGm", 0).await.unwrap();

    let shown = d.bridge.run(remove(None), false).await.unwrap();
    assert_eq!(shown.rows[0].old, Some(before.clone()));
    assert_eq!(shown.rows[0].new, None);
    let mut other = before.clone();
    other["amount"] = Value::from(4);
    let stale = d.bridge.run(remove(Some(other)), true).await;
    assert!(matches!(stale, Err(EditorFailure::Refused(_))), "{stale:?}");
    assert_eq!(d.members().await, [1, 2]);

    d.bridge
        .run(remove(Some(before.clone())), true)
        .await
        .unwrap();
    assert_eq!(d.members().await, [1]);

    let undo = EditAction::UndoOne {
        id: d.newest().await,
        editor: d.editor(START_MS + 1_000),
    };
    d.bridge.run(undo, true).await.unwrap();
    assert_eq!(d.members().await, [1, 2]);
    assert_eq!(d.whole_member(2).await, before);
    assert_eq!(d.stored().await, (2, 0));
}
