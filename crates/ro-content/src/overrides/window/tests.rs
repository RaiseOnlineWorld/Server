use super::*;
use crate::overrides::{EditRefusal, Editor};
use crate::overrides::{EditRequest, Form, plan_edit};
use ro_util::AccountId;

const KNIFE: i32 = 110_010_041;

/// The tables that have a page.
const PAGES: [EditTable; 15] = [
    EditTable::Item,
    EditTable::ItemSet,
    EditTable::ItemSetExtra,
    EditTable::Magic,
    EditTable::MagicTrigger,
    EditTable::MagicType1,
    EditTable::MagicType2,
    EditTable::MagicType3,
    EditTable::MagicType4,
    EditTable::MagicType5,
    EditTable::MagicType6,
    EditTable::MagicType7,
    EditTable::MagicType8,
    EditTable::MagicType9,
    EditTable::MagicType18,
];

/// A row of `table` with `set` and otherwise 0 or an empty text in every column the page asks for.
fn columns(table: EditTable, set: &[(&str, Value)]) -> Map<String, Value> {
    let mut row: Map<String, Value> = set
        .iter()
        .map(|(column, value)| ((*column).to_owned(), value.clone()))
        .collect();
    while let Some(Err(DoesNotFit { column })) = WindowRow::read(table, &row) {
        let next = match row.get(column) {
            None => Value::from(0),
            Some(zero) if *zero == 0 => Value::from(""),
            Some(other) => panic!("{table:?}.{column} does not take {other}"),
        };
        row.insert(column.to_owned(), next);
    }
    row
}

fn row(table: EditTable, set: &[(&str, Value)]) -> WindowRow {
    WindowRow::read(table, &columns(table, set))
        .unwrap()
        .unwrap()
}

fn knife() -> WindowRow {
    let set = [
        ("item_id", Value::from(KNIFE)),
        ("name", Value::from("Knife")),
        ("damage", Value::from(8)),
        ("required_level", Value::from(10)),
    ];
    row(EditTable::Item, &set)
}

/// Everything an edit may change can be changed on its page, and a page that is sent back untouched changes
/// nothing.
#[test]
fn every_editable_column_has_its_field() {
    for table in EditTable::ALL {
        if !PAGES.contains(&table) {
            assert!(WindowRow::read(table, &Map::new()).is_none(), "{table:?}");
            continue;
        }
        let cells = columns(table, &[]);
        let shown = WindowRow::read(table, &cells).unwrap().unwrap();
        assert_eq!(shown.table(), table);
        assert_eq!(shown.compare(&shown), Some(Compared::default()));
        for column in table.columns() {
            let mut changed = cells.clone();
            changed.insert(column.name.to_owned(), Value::from(7));
            let wanted = WindowRow::read(table, &changed).unwrap().unwrap();
            let compared = shown.compare(&wanted).unwrap();
            assert_eq!(compared.columns.len(), 1, "{table:?}.{}", column.name);
            assert_eq!(compared.columns[0].column, column.name);
            assert!(compared.texts.is_empty());
        }
    }
}

#[test]
fn a_page_shows_the_row_and_the_difference_is_the_edit() {
    let shown = knife();
    let WindowRow::Item(item) = &shown else {
        panic!("{shown:?}");
    };
    assert_eq!((item.num, item.damage, item.req_level), (KNIFE, 8, 10));
    assert_eq!(item.str_name.to_text().unwrap(), "Knife");
    let mut wanted = item.clone();
    wanted.damage = 12;
    wanted.str_name = FString::new("Sword");
    let compared = shown.compare(&WindowRow::Item(wanted)).unwrap();
    assert_eq!(
        compared,
        Compared {
            columns: vec![ColumnEdit {
                column: "damage".to_owned(),
                seen: CellValue::Integer(8),
                wanted: CellValue::Integer(12),
            }],
            texts: vec!["name"],
        }
    );
}

/// The kind of an item is not the window's to change: the edit is refused by name, not half done.
#[test]
fn a_number_that_nobody_may_edit_refuses_the_edit() {
    let shown = knife();
    let WindowRow::Item(item) = &shown else {
        panic!("{shown:?}");
    };
    let mut wanted = item.clone();
    wanted.damage = 12;
    wanted.kind = 3;
    let request = EditRequest {
        editor: Editor {
            account: AccountId(1),
            at_ms: 0,
            reason: WINDOW_REASON.to_owned(),
        },
        table: shown.table(),
        row: shown.key(),
        form: Form::Loaded,
        columns: shown.compare(&WindowRow::Item(wanted)).unwrap().columns,
    };
    let refused = plan_edit(&request, |_| None);
    assert_eq!(
        refused,
        Err(EditRefusal::NotEditable {
            column: "kind".to_owned()
        })
    );
}

/// The struct has a second required item that no table of the client holds: it is sent as 0, and a GM who
/// fills it is refused.
#[test]
fn the_member_without_a_column_is_nobodys() {
    let shown = row(EditTable::Magic, &[("magic_id", Value::from(5))]);
    let WindowRow::Magic(skill) = &shown else {
        panic!("{shown:?}");
    };
    assert_eq!(skill.reg_item, 0);
    let mut wanted = skill.clone();
    wanted.reg_item = 389_010_000;
    let compared = shown.compare(&WindowRow::Magic(wanted)).unwrap();
    assert_eq!(compared.columns[0].column, "reg_item");
    assert!(EditTable::Magic.column("reg_item").is_none());
}

#[test]
fn another_row_or_page_is_no_edit_of_this_one() {
    let shown = knife();
    let other = row(EditTable::Item, &[("item_id", Value::from(KNIFE + 1))]);
    assert_eq!(shown.compare(&other), None);
    // The same number on another page.
    let skill = row(EditTable::Magic, &[("magic_id", Value::from(KNIFE))]);
    assert_eq!(shown.compare(&skill), None);
}

#[test]
fn a_value_without_room_in_the_window_is_named() {
    let mut cells = columns(EditTable::Item, &[]);
    cells.insert("required_level".to_owned(), Value::from(300));
    let refused = WindowRow::read(EditTable::Item, &cells).unwrap();
    assert_eq!(
        refused,
        Err(DoesNotFit {
            column: "required_level"
        })
    );
}
