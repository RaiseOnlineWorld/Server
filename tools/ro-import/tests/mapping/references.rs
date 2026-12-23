//! `[[reference]]` blocks: checked references that are no foreign keys (`_format.md` section 5a).

use ro_import::ident::TableName;
use ro_import::mapping::{Reference, ReferenceTarget, ReferenceValue};

use super::*;

/// `BASE` with an integer `effect_type` and an integer `item_id` column and the given reference text.
fn with_reference(reference: &str) -> String {
    format!(
        "{BASE}\n[[column]]\ntarget = \"effect_type\"\nsource = \"Type\"\nty = \"smallint\"\n\n[[column]]\ntarget = \"item_id\"\nsource = \"Item\"\nty = \"integer\"\n\n[[reference]]\n{reference}\n"
    )
}

fn target(table: &str, columns: &[&str]) -> ReferenceTarget {
    ReferenceTarget {
        table: TableName::parse(table).unwrap(),
        columns: columns.iter().map(|c| s(c)).collect(),
    }
}

#[test]
fn a_reference_is_read_completely() {
    let mapping = parse(&with_reference(
        "from = \"item_id\"\nto = \"content.ware(item_id)\"\nkind = \"checked\"\nnone_value = [0, 1]\nwhen = { column = \"effect_type\", equals = 4 }\nexpected_violations = 7",
    ))
    .unwrap();
    assert_eq!(
        mapping.references,
        [Reference {
            from: vec![s("item_id")],
            to: vec![target("content.ware", &["item_id"])],
            none_values: vec![ReferenceValue::Integer(0), ReferenceValue::Integer(1)],
            when: Some(ro_import::mapping::ReferenceCondition {
                column: s("effect_type"),
                equals: ReferenceValue::Integer(4),
            }),
            expected_violations: Some(7),
        }]
    );
    assert_eq!(
        mapping.references[0].to_string(),
        "item_id -> content.ware(item_id) when effect_type = 4, none = 0, 1"
    );
}

#[test]
fn the_minimal_reference_and_the_list_forms() {
    let mapping = parse(&with_reference(
        "from = \"item_id\"\nto = \"content.ware(item_id)\"\nkind = \"checked\"",
    ))
    .unwrap();
    let r = &mapping.references[0];
    assert_eq!(
        (r.none_values.len(), r.when.is_none(), r.expected_violations),
        (0, true, None)
    );
    assert_eq!(r.to_string(), "item_id -> content.ware(item_id)");

    // several columns, several targets (the value must exist in one of them), a text none value
    let mapping = parse(&with_reference(
        "from = [\"thing_id\", \"item_id\"]\nto = [\"content.pair(a, b)\", \"game.other_pair( c ,d )\"]\nkind = \"checked\"",
    ))
    .unwrap();
    let r = &mapping.references[0];
    assert_eq!(r.from, [s("thing_id"), s("item_id")]);
    assert_eq!(
        r.to,
        [
            target("content.pair", &["a", "b"]),
            target("game.other_pair", &["c", "d"])
        ]
    );
    assert_eq!(
        r.to_string(),
        "(thing_id, item_id) -> content.pair(a, b) | game.other_pair(c, d)"
    );
    let mapping = parse(&with_reference(
        "from = \"label\"\nto = \"content.word(text)\"\nkind = \"checked\"\nnone_value = \"\"\nwhen = { column = \"label\", equals = \"x\" }",
    ))
    .unwrap();
    assert_eq!(
        mapping.references[0].none_values,
        [ReferenceValue::Text(String::new())]
    );
    // every kind may have references
    let schema_only = format!(
        "{SCHEMA_ONLY}\n[[reference]]\nfrom = \"zone_id\"\nto = \"content.area_row(zone_id)\"\nkind = \"checked\"\n"
    );
    assert_eq!(parse(&schema_only).unwrap().references.len(), 1);
}

#[test]
fn the_kind_is_required_and_only_checked_exists_and_keys_are_known() {
    assert_toml_error(
        &with_reference("from = \"item_id\"\nto = \"content.ware(item_id)\""),
        "kind",
    );
    assert_toml_error(
        &with_reference(
            "from = \"item_id\"\nto = \"content.ware(item_id)\"\nkind = \"foreign_key\"",
        ),
        "foreign_key",
    );
    assert_toml_error(
        &with_reference(
            "from = \"item_id\"\nto = \"content.ware(item_id)\"\nkind = \"checked\"\nnote = \"x\"",
        ),
        "note",
    );
    assert_toml_error(
        &with_reference(
            "from = \"item_id\"\nto = \"content.ware(item_id)\"\nkind = \"checked\"\nwhen = { column = \"effect_type\", equal = 4 }",
        ),
        "equal",
    );
}

#[test]
fn the_target_must_be_a_table_with_columns() {
    for bad in [
        "content.ware",
        "item(item_id)",
        "public.item(item_id)",
        "content.Item(item_id)",
        "content.ware()",
        "content.ware(item_id",
        "content.ware(Item)",
        "content.ware(item_id, )",
        "content.ware(item_id) x",
    ] {
        assert_only_error(
            &with_reference(&format!(
                "from = \"item_id\"\nto = \"{bad}\"\nkind = \"checked\""
            )),
            &E::ReferenceTarget {
                reference: 1,
                to: s(bad),
            },
        );
    }
    assert_only_error(
        &with_reference("from = \"item_id\"\nto = []\nkind = \"checked\""),
        &E::ReferenceMismatch {
            reference: 1,
            reason: s("`to` is empty"),
        },
    );
}

#[test]
fn from_and_when_name_columns_of_the_table() {
    assert_only_error(
        &with_reference("from = \"itemid\"\nto = \"content.ware(item_id)\"\nkind = \"checked\""),
        &E::ReferenceColumnUnknown {
            reference: 1,
            column: s("itemid"),
        },
    );
    assert_only_error(
        &with_reference(
            "from = \"item_id\"\nto = \"content.ware(item_id)\"\nkind = \"checked\"\nwhen = { column = \"kind\", equals = 1 }",
        ),
        &E::ReferenceColumnUnknown {
            reference: 1,
            column: s("kind"),
        },
    );
    for (from, reason) in [
        ("[]", "`from` is empty"),
        (
            "[\"item_id\", \"item_id\"]",
            "column `item_id` is listed twice in `from`",
        ),
    ] {
        assert_error(
            &with_reference(&format!(
                "from = {from}\nto = \"content.ware(item_id)\"\nkind = \"checked\""
            )),
            &E::ReferenceMismatch {
                reference: 1,
                reason: s(reason),
            },
        );
    }
}

#[test]
fn every_target_has_as_many_columns_as_from() {
    assert_only_error(
        &with_reference(
            "from = [\"thing_id\", \"item_id\"]\nto = [\"content.pair(a, b)\", \"content.ware(item_id)\"]\nkind = \"checked\"",
        ),
        &E::ReferenceMismatch {
            reference: 1,
            reason: s("`content.ware(item_id)` has 1 column(s), `from` has 2"),
        },
    );
}

#[test]
fn only_integer_and_text_columns_refer() {
    let text = format!(
        "{}\n[[column]]\ntarget = \"rate\"\nsource = \"Rate\"\nty = \"real\"\n\n[[reference]]\nfrom = \"rate\"\nto = \"content.rate(rate)\"\nkind = \"checked\"\n",
        BASE
    );
    assert_only_error(
        &text,
        &E::ReferenceMismatch {
            reference: 1,
            reason: s("column `rate` has type real; a reference needs an integer or text column"),
        },
    );
}

#[test]
fn none_values_and_the_condition_fit_their_columns() {
    let cases = [
        (
            "from = [\"thing_id\", \"item_id\"]\nto = \"content.pair(a, b)\"\nnone_value = 0",
            "`none_value` needs exactly one `from` column",
        ),
        (
            "from = \"item_id\"\nto = \"content.ware(item_id)\"\nnone_value = \"0\"",
            "`none_value` \"0\" does not fit column `item_id` (integer)",
        ),
        (
            "from = \"item_id\"\nto = \"content.ware(item_id)\"\nnone_value = [0, 2147483648]",
            "`none_value` 2147483648 does not fit column `item_id` (integer)",
        ),
        (
            "from = \"item_id\"\nto = \"content.ware(item_id)\"\nnone_value = []",
            "`none_value` is an empty list",
        ),
        (
            "from = \"item_id\"\nto = \"content.ware(item_id)\"\nnone_value = [0, 0]",
            "`none_value` 0 is listed twice",
        ),
        (
            "from = \"label\"\nto = \"content.word(text)\"\nnone_value = 1.5",
            "`none_value` 1.5 does not fit column `label` (text)",
        ),
        (
            "from = \"item_id\"\nto = \"content.ware(item_id)\"\nwhen = { column = \"effect_type\", equals = 40000 }",
            "`when.equals` 40000 does not fit column `effect_type` (smallint)",
        ),
        (
            "from = \"item_id\"\nto = \"content.ware(item_id)\"\nwhen = { column = \"effect_type\", equals = true }",
            "`when.equals` true does not fit column `effect_type` (smallint)",
        ),
        (
            "from = \"item_id\"\nto = \"content.ware(item_id)\"\nexpected_violations = -1",
            "`expected_violations` is negative",
        ),
    ];
    for (reference, reason) in cases {
        assert_only_error(
            &with_reference(&format!("{reference}\nkind = \"checked\"")),
            &E::ReferenceMismatch {
                reference: 1,
                reason: s(reason),
            },
        );
    }
}

#[test]
fn the_same_reference_twice_is_an_error() {
    let one = "from = \"item_id\"\nto = \"content.ware(item_id)\"\nkind = \"checked\"";
    let text = format!(
        "{}\n[[reference]]\nfrom = \"item_id\"\nto = \"content.ware(item_id)\"\nkind = \"checked\"\nwhen = {{ column = \"effect_type\", equals = 1 }}\n\n[[reference]]\n{one}\nexpected_violations = 1\n",
        with_reference(one)
    );
    assert_only_error(
        &text,
        &E::ReferenceRepeated {
            reference: 3,
            first: 1,
        },
    );
}

#[test]
fn unit_comment_words_follow_the_naming_standard() {
    // the table under N-24 of the naming standard is the source of the words
    let standard = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/data/naming-standard.md"),
    )
    .unwrap();
    let mut rows = Vec::new();
    for line in standard.lines() {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        if let [_, unit, word, _, ..] = cells.as_slice()
            && let (Some(unit), Some(word)) = (
                unit.strip_prefix('`').and_then(|u| u.strip_suffix('`')),
                word.strip_prefix("`unit: ")
                    .and_then(|w| w.strip_suffix('`')),
            )
        {
            rows.push((unit.to_owned(), word.to_owned()));
        }
    }
    let all = [
        Unit::PercentX1,
        Unit::BasisPoints,
        Unit::Sec,
        Unit::Ms,
        Unit::Minutes,
        Unit::Hours,
        Unit::Unresolved,
    ];
    // vacuum guard: one row per unit
    assert_eq!(rows.len(), all.len(), "{rows:?}");
    for unit in all {
        let key = unit.mapping_key();
        let row = rows.iter().find(|(u, _)| u == key);
        assert_eq!(
            row.map(|(_, w)| w.as_str()),
            Some(unit.comment_word()),
            "{key}"
        );
    }
}
