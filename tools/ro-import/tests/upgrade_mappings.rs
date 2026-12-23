//! The mappings of the upgrade tables (Phase 4 Task 11a, K188), read with the real extractors from
//! records cut out of the client assets: rows, asserted defaults and refusals. No database; the import
//! of the real snapshot is `group_upgrade.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use std::fs;
use std::path::PathBuf;

use common::{Fixture, parse};
use ro_import::ImportError;
use ro_import::extract::ExtractorRegistry;
use ro_import::source::{IdMaps, read_table};

const ASSETS: &str = "data/assets/pak_data_assets.jsonl";
const DATATABLES: &str = "data/database/pak_mmo_datatables.jsonl";

fn mapping(table: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/data/mapping");
    fs::read_to_string(dir.join(format!("{table}.toml"))).unwrap()
}

/// The rows of the mapping of `table` as `column=value` texts.
fn read(table: &str, file: &str, records: &[String]) -> Result<Vec<Vec<String>>, ImportError> {
    read_files(&mapping(table), &[(file, records)])
}

/// The rows of a mapping text over several files.
fn read_files(text: &str, files: &[(&str, &[String])]) -> Result<Vec<Vec<String>>, ImportError> {
    let mut fixture = Fixture::new();
    for (file, records) in files {
        fixture.file(file, format!("{}\n", records.join("\n")));
    }
    let registry = ExtractorRegistry::builtin();
    let mapping = parse(text, &registry);
    let mut rows = Vec::new();
    read_table(
        &mapping,
        &fixture.snapshot(),
        &registry,
        &IdMaps::default(),
        &mut |row| {
            rows.push(
                mapping
                    .columns
                    .iter()
                    .zip(&row)
                    .map(|(c, cell)| format!("{}={cell}", c.target))
                    .collect(),
            );
            Ok(())
        },
    )?;
    Ok(rows)
}

fn refusal(table: &str, records: &[String]) -> String {
    match read(table, ASSETS, records) {
        Ok(rows) => panic!("accepted {} rows", rows.len()),
        Err(e) => e.to_string(),
    }
}

fn asset(class: &str, package: &str, properties: &str) -> String {
    let name = package.rsplit('/').next().unwrap();
    format!(
        r#"{{"path":"RiseOnline/Content/{package}.uasset","exports":[{{"Type":"{class}","Name":"{name}","Flags":"RF_Public","Class":"UScriptClass'{class}'","Package":"/Game/{package}","Properties":{{{properties}}}}}]}}"#
    )
}

fn text(value: &str) -> String {
    format!(r#"{{"Namespace":"","Key":"K","SourceString":"{value}","LocalizedString":"{value}"}}"#)
}

/// A `RewindableRewardItemInfo` as every recipe stores it: one piece, all rune sockets locked.
fn reward(item: i64, rune: &str) -> String {
    let slot = format!(
        r#"{{"isSlotEmpty":false,"isSlotOpen":false,"SlotType":"ERuinType::{rune}","SlotValue":0,"LimitedSlot":"ERuinLimitedSlotType::None","RuinFlag":"ERuinFlagType::None","RuinExpirationTime":0}}"#
    );
    format!(
        r#"{{"ItemNum":{item},"Amount":1,"Duration":1,"RemainingRentalTime":0,"ExpirationTime":0,"Ruin":{{"Slot1":{slot},"Slot2":{slot},"Slot3":{slot},"Slot4":{slot}}},"bFlag":0,"Droprate":10000}}"#
    )
}

fn recipe(item: i64, grade: i64, fail: i64, materials: &str, rune: &str, pool: &str) -> String {
    format!(
        r#"{{"SubDescription":{},"IsActive":true,"ItemNum":{item},"MaterialData":[{materials}],"BoosterItemNum":379258000,"UseSuccessRewardRandomPool":false,"SuccessItemInfo":{},"SuccessItemInfoPool":[{pool}],"UseFailRewardRandomPool":false,"FailItemInfo":{},"FailItemInfoPool":[],"nGrade":{grade},"nNextGrade":{}}}"#,
        text("Nyra Upgrade"),
        reward(item + 1, rune),
        reward(fail, "LOCK"),
        grade + 1
    )
}

const MATERIALS: &str = r#"{"SuccessRate":1500,"BoosterRate":1500,"TaxPrice":15000,"ScrollItemNum":379262000},{"SuccessRate":2500,"BoosterRate":2500,"TaxPrice":25000,"ScrollItemNum":379263000}"#;

/// The Nyra asset with the recipes of levels 5 and 6, whose failures both give level 5.
fn nyra(rune: &str, pool: &str) -> Vec<String> {
    let properties = format!(
        r#""Description":{},"IsActive":true,"IsAcceptPassCoupon":true,"ItemDataArray":[{},{}]"#,
        text("Nyra"),
        recipe(620_012_005, 5, 620_012_005, MATERIALS, rune, pool),
        recipe(620_012_006, 6, 620_012_005, MATERIALS, "LOCK", ""),
    );
    vec![asset(
        "RewindableItemUpgradeExchangeAsset",
        "MMO/RewindableConversion/NyraUpgrade",
        &properties,
    )]
}

#[test]
fn a_rewindable_recipe_gives_its_outcomes_and_a_row_per_scroll() {
    let rows = read("rewindable_upgrade", ASSETS, &nyra("LOCK", "")).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[1],
        [
            "rewindable_upgrade_asset=/Game/MMO/RewindableConversion/NyraUpgrade.NyraUpgrade",
            "item_id=620012006",
            "is_active=true",
            "grade=6",
            "next_grade=7",
            "booster_item_id=379258000",
            "success_item_id=620012007",
            "success_item_amount=1",
            "success_item_duration=1",
            "success_item_drop_rate=10000",
            "fail_item_id=620012005",
            "fail_item_amount=1",
            "fail_item_duration=1",
            "fail_item_drop_rate=10000",
        ]
    );
    let rows = read("rewindable_upgrade_material", ASSETS, &nyra("LOCK", "")).unwrap();
    assert_eq!(rows.len(), 4);
    assert_eq!(
        rows[3],
        [
            "rewindable_upgrade_asset=/Game/MMO/RewindableConversion/NyraUpgrade.NyraUpgrade",
            "item_id=620012006",
            "scroll_item_id=379263000",
            "success_rate_basis_points=2500",
            "booster_rate_basis_points=2500",
            "gold_cost=25000",
        ]
    );
}

#[test]
fn a_recipe_that_leaves_the_asserted_defaults_is_refused() {
    // an open rune socket on the result, then a filled reward pool
    let error = refusal("rewindable_upgrade", &nyra("HPBONUS", ""));
    assert!(error.contains("not the default"), "{error}");
    assert!(error.contains("SlotType"), "{error}");
    let error = refusal("rewindable_upgrade", &nyra("LOCK", r#"{"ItemNum":1}"#));
    assert!(error.contains("SuccessItemInfoPool"), "{error}");
}

/// The refusal of reading the Nyra records after `from` became `to`.
fn changed_nyra(table: &str, from: &str, to: &str) -> String {
    let records = nyra("LOCK", "");
    assert!(records[0].contains(from), "{from}");
    refusal(table, &[records[0].replacen(from, to, 1)])
}

#[test]
fn a_recipe_asset_that_is_switched_off_stops_the_import() {
    // the flags of the asset stand before its recipes, so the first match is the asset's
    for table in ["rewindable_upgrade", "rewindable_upgrade_material"] {
        for flag in ["IsActive", "IsAcceptPassCoupon"] {
            let stored = format!(r#""{flag}":true"#);
            let error = changed_nyra(table, &stored, &format!(r#""{flag}":false"#));
            assert!(error.contains("the mapping expects"), "{table}: {error}");
            assert!(error.contains(flag), "{table}: {error}");
            // not stored any more: the native default would decide
            let error = changed_nyra(table, &format!("{stored},"), "");
            assert!(error.contains("does not store"), "{table}: {error}");
        }
    }
}

#[test]
fn a_recipe_without_its_scrolls_or_its_item_is_refused() {
    let error = changed_nyra(
        "rewindable_upgrade_material",
        r#""MaterialData":"#,
        r#""Materials":"#,
    );
    assert!(error.contains("has no array `MaterialData`"), "{error}");
    let error = changed_nyra("rewindable_upgrade_material", r#""ItemNum":620012005,"#, "");
    assert!(error.contains("`parent` member `ItemNum`"), "{error}");
}

#[test]
fn parameters_that_do_not_fit_together_are_refused() {
    let material = mapping("rewindable_upgrade_material");
    let item = mapping("item_cross_exchange_item");
    for (text, from, to, message) in [
        (
            &material,
            r#"array = "ItemDataArray.MaterialData""#,
            r#"array = "ItemDataArray""#,
            "`parent` needs arrays",
        ),
        (
            &item,
            r#"element_fields = "_value=0""#,
            r#"element_fields = "_value=0|Amount=0""#,
            "allows no other element field",
        ),
        (
            &material,
            r#"expect = "IsActive=true"#,
            r#"expect = "[].IsActive=true"#,
            "`expect` takes members of the asset",
        ),
    ] {
        assert!(text.contains(from), "{from}");
        let changed = text.replace(from, to);
        let error = read_files(&changed, &[(ASSETS, &nyra("LOCK", ""))])
            .unwrap_err()
            .to_string();
        assert!(error.contains(message), "{to}: {error}");
    }
}

const GROUPS: &str = "/Game/MMO/DataTables/ItemCrossExchangeSystem/DT_ItemCrossExchangeGroups";

/// The list of active groups with one row per (asset name, switched on).
fn group_list(rows: &[(&str, bool)]) -> Vec<String> {
    let rows: Vec<String> = rows
        .iter()
        .enumerate()
        .map(|(i, (name, active))| {
            format!(
                r#""{i}":{{"AssetData":{{"ObjectName":"ItemChangerModule'{name}'","ObjectPath":"/Game/MMO/X/{name}.0"}},"Description":"","IsActiveAsset":{active},"AssetTypeGroup":3}}"#
            )
        })
        .collect();
    let pak = GROUPS.strip_prefix("/Game/").unwrap();
    let record = format!(
        r#"{{"path":"RiseOnline/Content/{pak}.uasset","exports":[{{"Type":"DataTable","Name":"DT_ItemCrossExchangeGroups","Flags":"RF_Public","Class":"UScriptClass'DataTable'","Package":"{GROUPS}","Properties":{{"RowStruct":{{"ObjectName":"Class'RiseDataAssetList'","ObjectPath":"/Script/RiseOnline"}}}},"Rows":{{{}}}}}]}}"#,
        rows.join(",")
    );
    let other = r#"{"path":"RiseOnline/Content/MMO/DataTables/DT_Other.uasset","exports":[{"Anything":1}]}"#;
    vec![other.to_owned(), record]
}

fn cloak() -> Vec<String> {
    vec![asset(
        "ItemChangerModule",
        "MMO/X/CloakExchange",
        r#""GroupName":"Cloak Exchange","MainItemSlot":112,"ExchangePriceType":"SpinBoardPriceType::PriceGold","ExchangePrice":100000,"ExchangeableItemArray":[810438000,810437000]"#,
    )]
}

#[test]
fn a_cross_exchange_group_gives_its_price_and_its_items() {
    let groups = mapping("item_cross_exchange");
    let list = group_list(&[("CloakExchange", true)]);
    assert_eq!(
        read_files(&groups, &[(ASSETS, &cloak()), (DATATABLES, &list)]).unwrap(),
        [[
            "item_cross_exchange_asset=/Game/MMO/X/CloakExchange.CloakExchange",
            "group_name=Cloak Exchange",
            "main_item_slot=112",
            "price_type=1",
            "price=100000",
        ]]
    );
    assert_eq!(
        read("item_cross_exchange_item", ASSETS, &cloak()).unwrap(),
        [
            [
                "item_cross_exchange_asset=/Game/MMO/X/CloakExchange.CloakExchange",
                "position=0",
                "item_id=810438000",
            ],
            [
                "item_cross_exchange_asset=/Game/MMO/X/CloakExchange.CloakExchange",
                "position=1",
                "item_id=810437000",
            ],
        ]
    );
    // a struct where plain numbers are declared
    let records = vec![asset(
        "ItemChangerModule",
        "MMO/X/CloakExchange",
        r#""ExchangeableItemArray":[{"ItemNum":1}]"#,
    )];
    let error = refusal("item_cross_exchange_item", &records);
    assert!(error.contains("plain value"), "{error}");
}

#[test]
fn an_exchange_group_the_client_switches_off_or_delists_stops_the_import() {
    let groups = mapping("item_cross_exchange");
    for (rows, message) in [
        (&[("CloakExchange", false)][..], "is switched off"),
        (&[][..], "is not in the list"),
        (
            &[("CloakExchange", true), ("WingExchange", true)][..],
            "is no asset of the class",
        ),
        (
            &[("CloakExchange", true), ("CloakExchange", true)][..],
            "is listed twice",
        ),
    ] {
        let error = read_files(
            &groups,
            &[(ASSETS, &cloak()), (DATATABLES, &group_list(rows))],
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains(message), "{rows:?}: {error}");
    }
    // the list itself is gone
    let other = vec![group_list(&[])[0].clone()];
    let error = read_files(&groups, &[(ASSETS, &cloak()), (DATATABLES, &other)])
        .unwrap_err()
        .to_string();
    assert!(error.contains("no DataTable"), "{error}");
}

#[test]
fn the_recovery_asset_gives_the_item_the_flag_and_the_price() {
    let records = vec![asset(
        "RecoverItemSystemModule",
        "MMO/X/SoulBoundRecoverySystem",
        r#""GroupName":"SoulBound Recovery Items","RecoverableItemArray":[{"MainItemID":121210047,"MainItemFlag":"ItemFlag::ITEM_FLAG_SOULBOUND","RecoveredItemID":121210046,"RecoveredItemFlag":"ItemFlag::ITEM_FLAG_NONE","RecovedCostPrice":50000}]"#,
    )];
    assert_eq!(
        read("item_recovery", ASSETS, &records).unwrap(),
        [[
            "item_recovery_asset=/Game/MMO/X/SoulBoundRecoverySystem.SoulBoundRecoverySystem",
            "item_id=121210047",
            "item_flag=12",
            "recovered_item_id=121210046",
            "recovered_item_flag=0",
            "gold_cost=50000",
        ]]
    );
}

#[test]
fn an_external_booster_gives_its_price_cap_and_its_percent_cap() {
    let record = r#"{"path":"RiseOnline/Content/MMO/DataTables/UpgradeExternalBooster/DT_ItemUpgradeExternalBoosterInfoDB.uasset","exports":[{"Type":"DataTable","Name":"DT_ItemUpgradeExternalBoosterInfoDB","Flags":"RF_Public","Class":"UScriptClass'DataTable'","Package":"/Game/MMO/DataTables/UpgradeExternalBooster/DT_ItemUpgradeExternalBoosterInfoDB","Properties":{"RowStruct":{"ObjectName":"Class'ItemUpgradeExternalBooster'","ObjectPath":"/Script/RiseOnline"}},"Rows":{"EpicItemXP":{"TypeID":202,"Description":"Epic Item XP Booster","BoosterData":{"TypeID":202,"Description":"","ItemGroupType":"EItemUpgradeExternalBoosterItemClass::EpicBooster","PriceType":"SpinBoardPriceType::PriceExperience","MaxValue":1000000000,"MaxPercentage":4.0}}}}]}"#;
    assert_eq!(
        read("upgrade_external_booster", DATATABLES, &[record.to_owned()]).unwrap(),
        [[
            "row_name=EpicItemXP",
            "upgrade_external_booster_id=202",
            "description=Epic Item XP Booster",
            "item_group_type=3",
            "price_type=2",
            "maximum_price=1000000000",
            "maximum_bonus=4",
        ]]
    );
}
