//! The clan content (Phase 6 Tasks 12b and 13; `docs/data/tables/clan_building_type.md`,
//! `clan_cape.md`): the rows migration content/0260 writes for the 15 buildings against their sources,
//! the official tables in `docs/research/web/tables` and the client's `DT_ClanBuildingInfo`, and the
//! capes the import reads from the client. The read-only checks share ONE import (`common/shared.rs`;
//! `RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use common::shared::{ImportedGroup, check};
use common::{BUILD, count, real_mapping_options, repository_root, texts};
use ro_db::test_support::TestDb;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::parse_mapping;
use serde::Deserialize;
use serde_json::Value;

/// The tables the import fills and their rows.
// the item rows of build 2026-12-23 (its ITEMEXT dumps; 29 more than 12-04, P9-460)
const IMPORTED: [(&str, i64); 2] = [("item", 27711), ("clan_cape", 84)];
/// The tables the migration fills and their rows.
const SEEDED: [(&str, i64); 5] = [
    ("clan_building_type", 15),
    ("clan_building_requirement", 210),
    ("clan_building_level", 346),
    ("clan_building_material", 2528),
    ("clan_building_effect", 209),
];

/// What the page calls each building, by its number in the client (`BuildType`).
const BUILDINGS: [(&str, i32); 15] = [
    ("Main Hall", 1),
    ("Library - Sanctuary", 2),
    ("Treasury - Gold Mine", 3),
    ("Armory", 4),
    ("Magic Tower - Shaman Hut", 5),
    ("Mercenary Camp", 6),
    ("Hunter's Camp", 7),
    ("Scout Camp", 8),
    ("Altar of Agility", 9),
    ("Altar of Courage", 10),
    ("Altar of Magic", 11),
    ("Monastery - Totem", 12),
    ("Warehouse", 13),
    ("Tavern", 14),
    ("Marketplace", 15),
];

fn building(name: &str) -> i32 {
    BUILDINGS
        .iter()
        .find(|(known, _)| *known == name)
        .unwrap_or_else(|| panic!("{name}"))
        .1
}

fn version(server: &str) -> i32 {
    match server {
        "Aarvad" => 1,
        "Galantis" => 2,
        other => panic!("{other}"),
    }
}

/// The records of an official table without its header; fields may be quoted.
fn csv(name: &str) -> Vec<Vec<String>> {
    let path = repository_root()
        .join("docs/research/web/tables")
        .join(name);
    let text = fs::read_to_string(path).unwrap();
    text.lines()
        .skip(1)
        .map(|line| {
            let mut fields = vec![String::new()];
            let mut quoted = false;
            for c in line.chars() {
                match c {
                    '"' => quoted = !quoted,
                    ',' if !quoted => fields.push(String::new()),
                    c => fields.last_mut().unwrap().push(c),
                }
            }
            fields
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Material {
    material: String,
    item_id: i32,
    item_name: String,
    status: String,
    basis: String,
}

fn materials() -> Vec<Material> {
    let path = repository_root().join("data/clan-buildings/materials.json");
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// The rows of `table`, each as its columns joined by a space.
async fn stored(group: &ImportedGroup, table: &str, columns: &str) -> BTreeSet<String> {
    texts(
        group.db.pool(),
        &format!("SELECT concat_ws(' ', {columns}) FROM content.{table}"),
    )
    .await
    .into_iter()
    .collect()
}

async fn the_import_is_complete_and_leaves_the_seeded_rows(group: &ImportedGroup) {
    assert!(
        group.parity.complete && group.parity.is_parity(),
        "{}",
        group.parity
    );
    for (table, rows) in IMPORTED.iter().chain(&SEEDED) {
        let table = format!("content.{table}");
        assert_eq!(count(group.db.pool(), &table).await, *rows, "{table}");
    }
}

async fn the_levels_are_the_official_table(group: &ImportedGroup) {
    let rows = csv("01-clan-buildings.csv");
    assert_eq!(rows.len(), 346, "vacuum guard");
    // building, level, server, effect, member slots, grade, prerequisites, gold, battle points,
    // blueprints, seconds, source
    let official: BTreeSet<String> = rows
        .iter()
        .map(|r| {
            assert_eq!(r.len(), 12, "{r:?}");
            let (version, building) = (version(&r[2]), building(&r[0]));
            let (level, gold, points, blueprints, seconds) = (&r[1], &r[7], &r[8], &r[9], &r[10]);
            format!("{version} {building} {level} {gold} {points} {blueprints} {seconds}")
        })
        .collect();
    assert_eq!(official.len(), 346);
    // Content 1006 (WP-2.8): the Galantis Tavern level 1 takes 0.2 minutes = 12 s; the official tables print "0,2 (1 sn)"
    // and the research CSV keeps that print, so its 1 s is read as the 12 s the migration stores.
    let printed = "2 14 1 1200000 0 0 1";
    assert!(official.contains(printed), "vacuum guard: the printed 1 s");
    let official: BTreeSet<String> = official
        .into_iter()
        .map(|row| {
            if row == printed {
                "2 14 1 1200000 0 0 12".to_owned()
            } else {
                row
            }
        })
        .collect();
    assert_eq!(
        stored(
            group,
            "clan_building_level",
            "cost_version, building_id, level, gold, battle_points, blueprints, upgrade_seconds"
        )
        .await,
        official
    );
}

async fn every_building_level_has_a_cost(group: &ImportedGroup) {
    let missing = texts(
        group.db.pool(),
        "SELECT v || ' ' || t.building_id || ' ' || l FROM content.clan_building_type t \
         CROSS JOIN generate_series(1, 2) v CROSS JOIN LATERAL generate_series(1, t.maximum_level) l \
         LEFT JOIN content.clan_building_level c \
           ON (c.cost_version, c.building_id, c.level) = (v, t.building_id, l) \
         LEFT JOIN content.clan_building_material m \
           ON (m.cost_version, m.building_id, m.level) = (v, t.building_id, l) AND NOT m.is_repair \
         WHERE c.gold IS NULL OR m.item_id IS NULL",
    )
    .await;
    assert!(missing.is_empty(), "{missing:?}");
    assert_eq!(
        texts(
            group.db.pool(),
            "SELECT maximum_level::text FROM content.clan_building_type ORDER BY building_id"
        )
        .await,
        [12, 12, 12, 12, 12, 5, 12, 12, 12, 12, 12, 12, 12, 12, 12].map(|n: i32| n.to_string())
    );
}

async fn every_material_name_has_one_item(group: &ImportedGroup) {
    let materials = materials();
    let rows = csv("01-clan-building-materials.csv");
    assert_eq!(rows.len(), 2528, "vacuum guard");
    let named: BTreeSet<&str> = rows.iter().map(|r| r[4].as_str()).collect();
    let known: BTreeSet<&str> = materials.iter().map(|m| m.material.as_str()).collect();
    assert_eq!((named.len(), materials.len()), (39, 39));
    assert_eq!(named, known);
    let items: BTreeMap<String, i32> = materials
        .iter()
        .map(|m| (m.material.clone(), m.item_id))
        .collect();
    // building, level, server, purpose, material, pieces, source
    let official: BTreeSet<String> = rows
        .iter()
        .map(|r| {
            let repair = match r[3].as_str() {
                "upgrade" => "f",
                "repair" => "t",
                other => panic!("{other}"),
            };
            let (version, building) = (version(&r[2]), building(&r[0]));
            let (level, item, pieces) = (&r[1], items[&r[4]], &r[5]);
            format!("{version} {building} {level} {repair} {item} {pieces}")
        })
        .collect();
    assert_eq!(official.len(), 2528);
    assert_eq!(
        stored(
            group,
            "clan_building_material",
            "cost_version, building_id, level, is_repair, item_id, amount"
        )
        .await,
        official
    );
    // Each item exists under the name the file gives it; a name that is not the item's is marked.
    let names: BTreeMap<String, String> = texts(
        group.db.pool(),
        "SELECT item_id || ' ' || btrim(name) FROM content.item \
         WHERE item_id IN (SELECT item_id FROM content.clan_building_material)",
    )
    .await
    .iter()
    .map(|row| {
        let (id, name) = row.split_once(' ').unwrap();
        (id.to_owned(), name.to_owned())
    })
    .collect();
    let mut guessed = Vec::new();
    for m in &materials {
        assert_eq!(names[&m.item_id.to_string()], m.item_name, "{}", m.material);
        assert!(!m.basis.is_empty());
        match m.status.as_str() {
            "guessed" => guessed.push(m.material.as_str()),
            "verified" => assert!(m.material.eq_ignore_ascii_case(&m.item_name)),
            other => panic!("{other}"),
        }
    }
    assert_eq!(
        guessed,
        [
            "Cotton Yarn",
            "Fabric",
            "Onyx Stone",
            "Soulsage",
            "Tanned Bear Leather"
        ]
    );
    // The blueprint of the level table.
    assert_eq!(
        texts(
            group.db.pool(),
            "SELECT item_id::text FROM content.item WHERE name = 'Blueprint'"
        )
        .await,
        ["607010000"]
    );
}

/// A check of the copy: Galantis costs 20 times the gold, twice the battle points, 4 times the materials
/// and blueprints and twice the time. The page's one exception, the time of Tavern level 1 printed "0,2 (1 sn)", is
/// the 12 s of content 1006 (WP-2.8): twice Aarvad's 6 s, so no row is left out.
async fn galantis_is_twenty_times_the_gold_of_aarvad(group: &ImportedGroup) {
    let compared = "FROM content.clan_building_level a JOIN content.clan_building_level g \
         USING (building_id, level) WHERE a.cost_version = 1 AND g.cost_version = 2";
    assert_eq!(
        texts(
            group.db.pool(),
            &format!("SELECT count(*)::text {compared}")
        )
        .await,
        ["173"]
    );
    let wrong = texts(
        group.db.pool(),
        &format!(
            "SELECT concat_ws(' ', building_id, level, a.upgrade_seconds, g.upgrade_seconds) {compared} \
             AND (g.gold, g.battle_points, g.blueprints, g.upgrade_seconds) \
                 <> (a.gold * 20, a.battle_points * 2, a.blueprints * 4, a.upgrade_seconds * 2)"
        ),
    )
    .await;
    assert_eq!(wrong, Vec::<String>::new());
    let materials = texts(
        group.db.pool(),
        "SELECT count(*) || ' ' || count(*) FILTER (WHERE g.amount = a.amount * 4) \
         FROM content.clan_building_material a JOIN content.clan_building_material g \
         USING (building_id, level, is_repair, item_id) \
         WHERE a.cost_version = 1 AND g.cost_version = 2",
    )
    .await;
    assert_eq!(materials, ["1264 1264"]);
}

/// The client's row of level n lists what level n + 1 needs; the official page says the same.
async fn the_requirements_are_the_clients(group: &ImportedGroup) {
    let path = repository_root()
        .join("data/builds")
        .join(BUILD)
        .join("data/database/pak_mmo_datatables.jsonl");
    let text = fs::read_to_string(path).unwrap();
    let line = text
        .lines()
        .find(|line| line.contains("/Building/DT_ClanBuildingInfo.uasset\""))
        .unwrap();
    let table: Value = serde_json::from_str(line).unwrap();
    let maximum = |building: i64| if building == 6 { 5 } else { 12 };
    let mut client = BTreeSet::new();
    let mut names = BTreeSet::new();
    for row in table["exports"][0]["Rows"].as_object().unwrap().values() {
        let building = row["BuildType"].as_i64().unwrap();
        let level = row["BuildLevel"].as_i64().unwrap() + 1;
        if building == 0 {
            continue;
        }
        names.insert(format!(
            "{building} {} / {}",
            row["BuildNameProtean"].as_str().unwrap(),
            row["BuildNameLunaskar"].as_str().unwrap()
        ));
        if level > maximum(building) {
            continue;
        }
        let list = |key: &str| row[key].as_array().unwrap().clone();
        let (needed, levels) = (list("BuildingID_Control"), list("BuildingLevel_Control"));
        assert_eq!(needed.len(), levels.len());
        for (needed, needed_level) in needed.iter().zip(&levels) {
            client.insert(format!("{building} {level} {needed} {needed_level}"));
        }
    }
    assert_eq!(client.len(), 210, "vacuum guard");
    assert_eq!(
        stored(
            group,
            "clan_building_requirement",
            "building_id, level, required_building_id, required_level"
        )
        .await,
        client
    );
    assert_eq!(
        stored(
            group,
            "clan_building_type",
            "building_id, name_protean || ' / ' || name_lunaskar"
        )
        .await,
        names
    );
}

async fn the_hall_gives_members_and_the_grade(group: &ImportedGroup) {
    let of = async |building: i32, kind: i32| {
        texts(
            group.db.pool(),
            &format!(
                "SELECT value::text FROM content.clan_building_effect \
                 WHERE building_id = {building} AND effect_kind = {kind} ORDER BY level"
            ),
        )
        .await
        .join(" ")
    };
    // 24 places more at level 12: 54 members with the 30 of every clan.
    assert_eq!(of(1, 1000).await, "1 2 3 4 6 8 10 12 15 18 21 24");
    assert_eq!(of(1, 1001).await, "1 1 2 2 3 3 3 4 4 5 5 6");
    // The two effects a recorded clan socket names, and one of the three resistances.
    assert_eq!(of(10, 2).await, "1 2 3 4 6 8 10 12 15 18 21 24");
    assert_eq!(of(13, 47).await, "4 6 8 10 12 14 16 18 20 22 24 26");
    assert_eq!(of(5, 13).await, "2 4 6 8 10 12 14 16 18 20 22 24");
    assert_eq!(of(6, 21).await, "1 2 3 4 5");
    let kinds = stored(group, "clan_building_effect", "building_id, effect_kind").await;
    // One kind for each building, two of the Main Hall, three of the Magic Tower.
    assert_eq!(kinds.len(), 18);
}

async fn the_capes_are_the_clients(group: &ImportedGroup) {
    let rows = |condition: &str| {
        format!(
            "SELECT concat_ws(' ', cape_id, required_grade, grade_index, grade_color_index, price, pay_type, name) \
             FROM content.clan_cape WHERE {condition} ORDER BY cape_id"
        )
    };
    assert_eq!(
        texts(group.db.pool(), &rows("price > 0")).await,
        [
            "1 1 9 0 100 1 Default",
            "2 2 8 0 200 3 Default",
            "3 3 7 0 300 4 Default",
            "4 4 6 0 400 4 Default",
            "5 5 1 0 555 4 Default",
            "6 5 5 99 660 4 Style-4",
            "7 5 4 99 750 4 Style-3",
            "8 5 3 99 885 4 Style-2",
            "9 5 2 99 979 4 Style-1",
        ]
    );
    // The second half repeats the first for the other nation, without prices.
    assert_eq!(
        texts(
            group.db.pool(),
            "SELECT count(*)::text FROM content.clan_cape a JOIN content.clan_cape b \
             ON b.cape_id = a.cape_id + 149 \
             AND (a.required_grade, a.grade_index, a.grade_color_index, a.name, a.pay_type) \
                 = (b.required_grade, b.grade_index, b.grade_color_index, b.name, b.pay_type) \
             WHERE a.cape_id <= 42 AND b.price = 0"
        )
        .await,
        ["42"]
    );
    assert_eq!(
        texts(
            group.db.pool(),
            "SELECT count(*)::text FROM content.clan_cape WHERE pay_type = 0"
        )
        .await,
        ["66"]
    );
}

#[tokio::test]
async fn checks_of_the_buildings_and_the_capes() {
    let names: Vec<&str> = IMPORTED.iter().chain(&SEEDED).map(|(t, _)| *t).collect();
    let (_dir, options) = real_mapping_options(&names);
    let group = ImportedGroup::import(&options).await;
    check(
        "parity",
        the_import_is_complete_and_leaves_the_seeded_rows(&group),
    )
    .await;
    check("levels", the_levels_are_the_official_table(&group)).await;
    check("costs", every_building_level_has_a_cost(&group)).await;
    check("materials", every_material_name_has_one_item(&group)).await;
    check(
        "versions",
        galantis_is_twenty_times_the_gold_of_aarvad(&group),
    )
    .await;
    check("requirements", the_requirements_are_the_clients(&group)).await;
    check("effects", the_hall_gives_members_and_the_grade(&group)).await;
    check("capes", the_capes_are_the_clients(&group)).await;
}

#[tokio::test]
async fn every_table_and_column_is_as_its_mapping_says() {
    let db = TestDb::tx().await;
    let mut columns = 0;
    for (name, _) in IMPORTED.iter().skip(1).chain(&SEEDED) {
        let path = repository_root().join(format!("docs/data/mapping/{name}.toml"));
        let text = fs::read_to_string(path).unwrap();
        let mapping = parse_mapping(name, &text, &ExtractorRegistry::builtin())
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let designed: Vec<String> = mapping
            .columns
            .iter()
            .map(|c| {
                assert!(!c.nullable, "{name}.{}", c.target);
                format!("{} {}", c.target, c.ty.sql_name())
            })
            .collect();
        let stored = texts(
            db.pool(),
            &format!(
                "SELECT attname || ' ' || format_type(atttypid, atttypmod) \
                 || CASE WHEN attnotnull THEN '' ELSE ' null' END FROM pg_attribute \
                 WHERE attrelid = 'content.{name}'::regclass AND attnum > 0 AND NOT attisdropped \
                 ORDER BY attnum"
            ),
        )
        .await;
        assert_eq!(stored, designed, "{name}");
        columns += designed.len();
    }
    assert_eq!(columns, 7 + 4 + 4 + 7 + 6 + 4, "vacuum guard");
}
