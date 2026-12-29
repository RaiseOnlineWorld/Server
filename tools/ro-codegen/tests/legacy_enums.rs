//! The legacy enum converter: the enum records of the dump to catalog files.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests"
)]

mod common;

use common::legacy::{all_enums, find, sample_enums};
use common::{b, fx};
use ro_codegen::legacy::enums::{convert_enums, import_enums};
use ro_codegen::model::{EnumDef, Status};
use ro_codegen::{Severity, load, validate};

// ---------------------------------------------------------------- enums

#[test]
fn enum_sample_converts() {
    let import = sample_enums();
    let (file, e) = find(&import, "AuthorityTypes");
    assert_eq!(file, "rise/system.toml");
    let values: Vec<(&str, i64)> = e
        .values
        .iter()
        .map(|v| (v.name.as_str(), v.value))
        .collect();
    assert_eq!(
        values,
        [
            ("AuthorityTypes::AUTHORITY_GAME_MASTER", 0),
            ("AuthorityTypes::AUTHORITY_PLAYER", 1),
            ("AuthorityTypes::AUTHORITY_MUTED", 11),
            ("AuthorityTypes::AUTHORITY_ATTACK_DISABLED", 12),
            ("AuthorityTypes::AUTHORITY_LIMITED_GAME_MASTER", 250),
            ("AuthorityTypes::AUTHORITY_BANNED", 255),
            ("AuthorityTypes::AUTHORITY_MAX", 256),
        ]
    );
    assert_eq!(e.meta.status, Status::Verified);
    assert_eq!(e.meta.source, "dump-enums-sample.jsonl");
    assert_eq!(e.client_name, None);
    // 9 enum records; the struct record is skipped.
    assert_eq!(import.files.values().map(Vec::len).sum::<usize>(), 9);
}

#[test]
fn enum_source_names_the_dump_without_the_executable_prefix() {
    let dump = r#"{"kind":"enum","name":"EX","path":"//Script/Engine/EX","entries":[{"name":"A","value":0}]}"#;
    let import = convert_enums(
        dump,
        "RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl",
    )
    .unwrap();
    let (_, e) = find(&import, "EX");
    assert_eq!(e.meta.source, "dump-20261204-193545-Ingame.jsonl");
}

#[test]
fn enum_names_in_two_packages_get_the_package_segment() {
    let import = sample_enums();
    for (name, file) in [
        ("RiseOnline_EAudioType", "rise/client.toml"),
        ("UI_EAudioType", "blueprint.toml"),
        ("RiseOnline_ESystemMessageType", "rise/social.toml"),
        ("MMO_ESystemMessageType", "blueprint.toml"),
    ] {
        let (f, e) = find(&import, name);
        assert_eq!(f, file, "{name}");
        assert_eq!(
            e.client_name.as_deref(),
            Some(name.split_once('_').unwrap().1)
        );
    }
}

#[test]
fn enum_value_names_are_restored_from_the_uht_table() {
    let import = sample_enums();
    let (file, e) = find(&import, "PlayerResHpType");
    assert_eq!(file, "rise/character.toml");
    let farm: Vec<&str> = e
        .values
        .iter()
        .filter(|v| (6..=10).contains(&v.value))
        .map(|v| v.name.as_str())
        .collect();
    assert_eq!(
        farm,
        (1..=5)
            .map(|i| format!("PlayerResHpType::Player_USER_IS_FARM_{i}"))
            .collect::<Vec<_>>()
    );
    assert!(
        e.meta.source.contains("UHT enum table at 0x149dfd8b0"),
        "{}",
        e.meta.source
    );
}

/// P9-534: the served client 17.0.1 added the filling-water and crafting values to `PlayerResHpType`; the
/// import of the 2026-12-04 dump appends them from the fix table, so a rerun reproduces the catalog.
#[test]
fn enum_values_of_a_later_build_are_appended_before_max() {
    let import = sample_enums();
    let (_, e) = find(&import, "PlayerResHpType");
    let tail: Vec<(&str, i64)> = e
        .values
        .iter()
        .filter(|v| v.value >= 10)
        .map(|v| (v.name.as_str(), v.value))
        .collect();
    assert_eq!(
        tail,
        [
            ("PlayerResHpType::Player_USER_IS_FARM_5", 10),
            ("PlayerResHpType::Player_USER_IS_FILL_WATER_SMALL", 11),
            ("PlayerResHpType::Player_USER_IS_FILL_WATER_MEDIUM", 12),
            ("PlayerResHpType::Player_USER_IS_FILL_WATER_BIG", 13),
            ("PlayerResHpType::Player_USER_IS_CRAFT_STONEMASONRY", 14),
            ("PlayerResHpType::Player_USER_IS_CRAFT_ALCHEMY", 15),
            ("PlayerResHpType::Player_USER_IS_CRAFT_ARMORSMITHING", 16),
            ("PlayerResHpType::Player_USER_IS_CRAFT_BLACKSMITHING", 17),
            ("PlayerResHpType::Player_USER_IS_CRAFT_CARPENTRY", 18),
            ("PlayerResHpType::Player_USER_IS_CRAFT_COOKING", 19),
            ("PlayerResHpType::Player_USER_IS_CRAFT_JEWELCRAFTING", 20),
            ("PlayerResHpType::Player_USER_IS_CRAFT_TAILORING", 21),
            ("PlayerResHpType::Player_USER_IS_CRAFT_WEAPONCRAFTING", 22),
            ("PlayerResHpType::Player_USER_IS_CRAFT_LEATHERWORKING", 23),
            ("PlayerResHpType::Player_USER_MAX", 24),
        ]
    );
    assert!(
        e.meta
            .source
            .ends_with("(the dump drops FName numbers); values 11 to 23 (filling water, crafting) and _MAX 24 from the object dump of client 17.0.1 (2026-12-25); the layers of 2026-12-04 and 2026-12-17 remove them and keep _MAX 11"),
        "{}",
        e.meta.source
    );
}

#[test]
fn a_later_build_value_already_in_the_dump_stops_the_import() {
    let dump = r#"{"kind":"enum","name":"PlayerResHpType","path":"//Script/RiseOnline/PlayerResHpType","entries":[{"name":"PlayerResHpType::Player_USER_IS_FARM","value":6},{"name":"PlayerResHpType::Player_USER_IS_FARM","value":7},{"name":"PlayerResHpType::Player_USER_IS_FARM","value":8},{"name":"PlayerResHpType::Player_USER_IS_FARM","value":9},{"name":"PlayerResHpType::Player_USER_IS_FARM","value":10},{"name":"PlayerResHpType::Player_USER_IS_FILL_WATER_SMALL","value":11},{"name":"PlayerResHpType::Player_USER_MAX","value":12}]}"#;
    let error = convert_enums(dump, "d.jsonl").unwrap_err().to_string();
    assert!(error.contains("later-build fix is stale"), "{error}");
}

#[test]
fn blueprint_enum_values_get_their_display_names() {
    let import = sample_enums();
    let (_, e) = find(&import, "MMO_ESystemMessageType");
    let first = &e.values[0];
    assert_eq!(first.name, "ESystemMessageType::Normal");
    assert_eq!(
        first.client_name.as_deref(),
        Some("ESystemMessageType::NewEnumerator7")
    );
    let last = e.values.last().unwrap();
    assert_eq!(last.name, "ESystemMessageType::ESystemMessageType_MAX");
    assert_eq!(last.client_name, None);
    assert!(e.meta.source.contains("display names"), "{}", e.meta.source);
}

#[test]
fn enum_value_named_like_a_keyword_is_renamed() {
    let import = sample_enums();
    let (file, e) = find(&import, "EBTFlowAbortMode");
    assert_eq!(file, "engine/AIModule.toml");
    let v = e.values.iter().find(|v| v.value == 2).unwrap();
    assert_eq!(v.name, "EBTFlowAbortMode::SelfValue");
    assert_eq!(v.client_name.as_deref(), Some("EBTFlowAbortMode::Self"));
}

#[test]
fn several_names_of_one_value_keep_declaration_order() {
    let import = sample_enums();
    let (_, e) = find(&import, "PremiumType");
    let five: Vec<&str> = e
        .values
        .iter()
        .filter(|v| v.value == 5)
        .map(|v| v.name.as_str())
        .collect();
    assert_eq!(
        five,
        [
            "PremiumType::PREMIUM_TYPE_GOLD",
            "PremiumType::PREMIUM_TYPE_ROYAL"
        ]
    );
}

#[test]
fn broken_dump_line_names_the_line() {
    let dump = "{\"kind\":\"struct\"}\n{\"kind\":\"enum\",\"name\":";
    let err = convert_enums(dump, "d.jsonl").unwrap_err().to_string();
    assert!(err.contains("d.jsonl:2"), "{err}");
}

#[test]
fn blueprint_enum_without_display_names_is_refused() {
    let dump = r#"{"kind":"enum","name":"ENew","path":"//Game/X/ENew/ENew","entries":[{"name":"ENew::NewEnumerator0","value":0}]}"#;
    let err = convert_enums(dump, "d.jsonl").unwrap_err().to_string();
    assert!(err.contains("ENew"), "{err}");
}

#[test]
fn imported_enum_files_load_and_validate() {
    let out = tempfile::tempdir().unwrap();
    let summary = import_enums(&fx("legacy").join("dump-enums-sample.jsonl"), out.path()).unwrap();
    assert_eq!(summary.records, 9);
    let catalog = load(out.path(), &b("2026-12-04")).unwrap();
    assert_eq!(catalog.enums.len(), 9);
    let errors: Vec<_> = validate(&catalog)
        .into_iter()
        .filter(|f| f.severity() == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    // Files written by the converter read back to exactly what it converted.
    let mut back: Vec<EnumDef> = catalog.enums;
    let mut converted = all_enums(&sample_enums());
    back.sort_by(|a, b| a.name.cmp(&b.name));
    converted.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(back, converted);
}
