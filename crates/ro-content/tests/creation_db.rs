//! Character creation against a migrated test database: the start-template tables of migration content
//! 0013 (K101) as their mappings say, their seed rows and constraints, the loader's start-template checks,
//! and the level-1 values of every creatable race with the real content of build 2026-12-17 imported
//! (groups 14a, 14b, 14f, 14g; the build the repository serves, K272 (2)). `RO_TEST_DB_URL` is mandatory
//! (db category, never skipped).
//! Read-only tests use a rolled-back transaction (`TestDb::tx`); tests that import, load the content
//! (`SET TRANSACTION`) or expect a refused statement and go on use a leased database (`TestDb::pooled`, K100).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::fs;
use std::path::PathBuf;

use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::creation::{
    CreateRequest, NO_TATTOO, derived_max_health, derived_max_mana, initial_character, validate,
};
use ro_content::{AppearanceList, ContentError, StartTemplateProblem, ValueStatus, load_content};
use ro_db::test_support::TestDb;
use ro_db::{Appearance, MORPH_ARRAY_LEN, PgPool};
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Column, ValueSource, parse_mapping};
use ro_import::registry::RegistrySteps;
use ro_util::{AccountId, ClientBuild};
use sqlx::AssertSqlSafe;

const BUILD: &str = "2026-12-17";

/// The start-template tables of migration content 0013.
const TABLES: [&str; 3] = [
    "character_new_value",
    "character_new_item",
    "character_new_skillbar",
];

/// The mappings of the tables the loader reads (as `tests/load.rs`).
const MAPPINGS: [&str; 13] = [
    "premium_type",
    "premium_exp",
    "level_exp",
    "class_coefficient",
    "class_start",
    "item",
    "item_base",
    "npc_template",
    "map_start_point",
    "race_appearance_option",
    "race_tattoo_option",
    "morph_slider_limit",
    "morph_random_limit",
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn exec(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

async fn texts(pool: &PgPool, sql: &str) -> Vec<String> {
    sqlx::query_scalar(AssertSqlSafe(sql.to_owned()))
        .fetch_all(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
}

/// The SQLSTATE of the statement's error; `None` if it succeeded.
async fn refusal(pool: &PgPool, sql: &str) -> Option<String> {
    match sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
    {
        Ok(_) => None,
        Err(sqlx::Error::Database(e)) => e.code().map(|c| c.into_owned()),
        Err(other) => panic!("{sql}: {other}"),
    }
}

const CHECK: &str = "23514";

/// The comment N-24 asks for: `server: new`, then unit and enum.
fn expected_comment(column: &Column) -> String {
    let ValueSource::NotImported { original } = &column.value else {
        panic!("{}: {:?}", column.target, column.value);
    };
    let mut parts = vec![
        original
            .as_ref()
            .map_or_else(|| "server: new".to_owned(), |o| format!("Rise: {o}")),
    ];
    if let Some(unit) = column.unit {
        parts.push(format!("unit: {}", unit.comment_word()));
    }
    if let Some(name) = &column.enum_name {
        parts.push(format!("enum: {name}"));
    }
    parts.join("; ")
}

#[tokio::test]
async fn start_template_tables_are_as_their_mappings_say() {
    let db = TestDb::tx().await;
    let mut columns = 0;
    for name in TABLES {
        let text =
            fs::read_to_string(repository_root().join(format!("docs/data/mapping/{name}.toml")))
                .unwrap();
        let mapping = parse_mapping(name, &text, &ExtractorRegistry::builtin()).unwrap();
        let table = mapping.target.to_string();
        let stored = texts(
            db.pool(),
            &format!(
                "SELECT attname || ' ' || format_type(atttypid, atttypmod) || ' ' || CASE WHEN attnotnull THEN 'not null' ELSE 'null' END \
                 || ' | ' || coalesce(col_description(attrelid, attnum), '') \
                 FROM pg_attribute WHERE attrelid = '{table}'::regclass AND attnum > 0 AND NOT attisdropped ORDER BY attnum"
            ),
        )
        .await;
        let designed: Vec<String> = mapping
            .columns
            .iter()
            .map(|c| {
                let null = if c.nullable { "null" } else { "not null" };
                format!(
                    "{} {} {null} | {}",
                    c.target,
                    c.ty.sql_name(),
                    expected_comment(c)
                )
            })
            .collect();
        assert_eq!(stored, designed, "{table}");
        columns += designed.len();
    }
    // vacuum guard: 10 + 9 + 5 columns (character_new_*.md section 2)
    assert_eq!(columns, 24);
}

/// The K284 gift (content 0179, guessed): per request class (0 warrior, 1 rogue, 2 mage, 3 priest) the
/// inventory slot, item and weapon kind (`EItemClass`) of each start item, the same for both nations.
const GIFT: [&[(i32, i32, i32)]; 4] = [
    // Training Sword (+1) ITEM_CLASS_SWORD, Small Shield (+1) ITEM_CLASS_SHIELD
    &[(0, 120_110_041, 21), (1, 170_110_501, 60)],
    // Training Bow (+1) ITEM_CLASS_BOW, two Basic Knife (+1) ITEM_CLASS_DAGGER
    &[
        (0, 160_100_041, 70),
        (1, 110_010_041, 11),
        (2, 110_010_041, 11),
    ],
    // Wooden Rod (+1) ITEM_CLASS_STAFF of lightning, of fire, of ice
    &[
        (0, 180_310_041, 110),
        (1, 180_310_501, 110),
        (2, 180_310_511, 110),
    ],
    // Cyclops Mace (+1) ITEM_CLASS_MACE2, Small Shield (+1) ITEM_CLASS_SHIELD
    &[(0, 140_450_041, 181), (1, 170_110_501, 60)],
];
/// K284: the gold of every new character.
const GIFT_GOLD: i64 = 10_000;
/// `ELogTimingProcessSourceType::Inventory`: K284 gives the items, it does not put them on.
const INVENTORY: i16 = 2;

#[tokio::test]
async fn the_seed_is_the_k284_gift_of_every_nation_and_class() {
    let db = TestDb::tx().await;
    let rows = texts(
        db.pool(),
        "SELECT concat_ws(' ', nation, character_class, gold, bank_money, loyalty, loyalty_monthly, \
         action_points, premium_type, premium_hours, coalesce(clan_id::text, 'none')) \
         FROM content.character_new_value ORDER BY nation, character_class",
    )
    .await;
    let expected: Vec<String> = [1, 2]
        .iter()
        .flat_map(|n| (0..4).map(move |c| format!("{n} {c} {GIFT_GOLD} 0 0 0 0 0 0 none")))
        .collect();
    assert_eq!(rows, expected);
    let items = texts(
        db.pool(),
        "SELECT concat_ws(' ', nation, character_class, container, slot_number, item_id, amount, \
         coalesce(duration::text, 'full'), item_flag, coalesce(expiration_hours::text, 'never')) \
         FROM content.character_new_item ORDER BY nation, character_class, container, slot_number",
    )
    .await;
    let expected: Vec<String> = [1, 2]
        .iter()
        .flat_map(|n| {
            GIFT.iter().zip(0..).flat_map(move |(items, c)| {
                items.iter().map(move |(slot, item, _)| {
                    format!("{n} {c} {INVENTORY} {slot} {item} 1 full 0 never")
                })
            })
        })
        .collect();
    // vacuum guard: 2 nations x (2 + 3 + 3 + 2) items
    assert_eq!(expected.len(), 20);
    assert_eq!(items, expected);
    let n = texts(
        db.pool(),
        "SELECT count(*)::text FROM content.character_new_skillbar",
    )
    .await;
    assert_eq!(n, ["0"], "character_new_skillbar: K284 gives no shortcut");
}

#[tokio::test]
async fn every_check_refuses_its_bad_value_and_accepts_its_bound() {
    let db = TestDb::pooled().await;
    let value = |set: &str| {
        format!(
            "UPDATE content.character_new_value SET {set} WHERE nation = 1 AND character_class = 0"
        )
    };
    let item = |values: &str| {
        format!(
            "INSERT INTO content.character_new_item (nation, character_class, container, slot_number, item_id, amount, duration, expiration_hours) VALUES ({values})"
        )
    };
    let bar = |bar: i32, slot: i32| {
        format!("INSERT INTO content.character_new_skillbar VALUES (1, 0, {bar}, {slot}, 1)")
    };
    let cases = [
        (value("gold = -1"), value("gold = 0")),
        (value("bank_money = -1"), value("bank_money = 0")),
        (value("loyalty = -1"), value("loyalty = 0")),
        (value("loyalty_monthly = -1"), value("loyalty_monthly = 0")),
        (value("action_points = -1"), value("action_points = 0")),
        (value("premium_hours = -1"), value("premium_hours = 0")),
        // Slots 10 to 13: the K284 seed holds slots 0 to 2 of the inventory.
        (
            item("1, 0, 2, -1, 1, 1, NULL, NULL"),
            item("1, 0, 2, 10, 1, 1, NULL, NULL"),
        ),
        (
            item("1, 0, 2, 11, 1, 0, NULL, NULL"),
            item("1, 0, 2, 11, 1, 1, NULL, NULL"),
        ),
        (
            item("1, 0, 2, 12, 1, 1, -1, NULL"),
            item("1, 0, 2, 12, 1, 1, 0, NULL"),
        ),
        (
            item("1, 0, 2, 13, 1, 1, NULL, 0"),
            item("1, 0, 2, 13, 1, 1, NULL, 1"),
        ),
        (bar(8, 0), bar(7, 0)),
        (bar(0, 10), bar(0, 9)),
    ];
    let mut checked = 0;
    for (bad, good) in &cases {
        assert_eq!(
            refusal(db.pool(), bad).await.as_deref(),
            Some(CHECK),
            "{bad}"
        );
        assert_eq!(refusal(db.pool(), good).await, None, "{good}");
        checked += 1;
    }
    assert_eq!(checked, 12, "vacuum guard: every CHECK of section 3");
}

/// A migrated database with [`MAPPINGS`] imported from the real snapshot.
async fn imported() -> TestDb {
    let mapping_dir = tempfile::tempdir().unwrap();
    for name in MAPPINGS {
        let file = format!("{name}.toml");
        fs::copy(
            repository_root().join("docs/data/mapping").join(&file),
            mapping_dir.path().join(&file),
        )
        .unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    let options = ImportOptions {
        builds_dir: repository_root().join("data/builds"),
        build: ClientBuild::new(BUILD).unwrap(),
        mapping_dir: mapping_dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository_root(),
    };
    // K130: a clone of the template that holds this import (imported once per binary build).
    ro_import::test_support::imported(&options).await
}

fn appearance() -> Appearance {
    Appearance {
        skin_color_index: 0,
        eye_index: 0,
        hair_index: 0,
        hair_color: 0,
        eye_color: 0,
        lip_edge_color: 0,
        lip_center_color: 0,
        eye_shadow_color: 0,
        eyelash_color: 0,
        head_tattoo_image_index: NO_TATTOO,
        tattoo_color: 0,
        mask_scalar: 16,
        fade_distance: 1,
        morph_array: vec![0; MORPH_ARRAY_LEN],
    }
}

#[tokio::test]
async fn every_creatable_race_gets_its_level1_values_from_the_real_content() {
    let db = imported().await;
    let c = load_content(db.pool()).await.unwrap();
    assert_eq!(c.counts().character_new_values, 8);
    let mut created = 0;
    for s in c.classes.starts() {
        // The formula reproduces every stored HP and MP (class_start.md §1c).
        let k = c.classes.coefficient(s.class).unwrap();
        assert_eq!(
            derived_max_health(k, 1, s.stamina),
            s.maximum_health,
            "{:?}",
            s.race
        );
        assert_eq!(
            derived_max_mana(k, 1, s.stamina, s.intelligence),
            s.maximum_mana,
            "{:?}",
            s.race
        );
        assert!(
            !c.appearance
                .options(s.race, AppearanceList::SkinColor)
                .is_empty()
        );
        let req = CreateRequest {
            name: "Dabrin".to_owned(),
            nation: s.nation,
            race: s.race,
            character_class: s.character_class,
            appearance: appearance(),
        };
        let new = initial_character(AccountId(1), &req, &c, &mut StdRng::seed_from_u64(1)).unwrap();
        assert_eq!((new.health, new.mana), (s.maximum_health, s.maximum_mana));
        assert_eq!(new.stat_points, 10, "K98 O-1");
        assert_eq!(new.zone_id, 7000);
        assert_eq!(new.start.gold, GIFT_GOLD, "the K284 seed");
        assert_eq!(
            new.guessed_fields.contains(&"health"),
            s.vital_status == ValueStatus::Guessed
        );
        created += 1;
    }
    assert_eq!(created, 16, "vacuum guard: the 16 races of class_start");
    // K105 with the real limits: `Abdomen_Depth` (position 0) is -0.8..0.6 over both sets, bytes -8..=6
    // (prototype rules `appearance.MorfArray.perKey[0].byteRangeSigned`).
    let start = c.classes.starts().next().unwrap();
    let mut req = CreateRequest {
        name: "Dabrin".to_owned(),
        nation: start.nation,
        race: start.race,
        character_class: start.character_class,
        appearance: appearance(),
    };
    for (byte, accepted) in [(-9_i8, false), (-8, true), (6, true), (7, false)] {
        req.appearance.morph_array[0] = byte.to_ne_bytes()[0];
        assert_eq!(validate(&req, &c).is_ok(), accepted, "{byte}");
    }
}

/// A stored item as the K284 test compares it: container, slot, item, amount, duration, flag, never
/// expires, from the test shop.
type StoredGiftItem = (i16, i32, i32, i32, i32, i16, bool, bool);

/// Request class (0..=3) as `GIFT` indexes it, and its `ClassType` (`content.item.class`).
fn gift_class(character_class: ro_content::CharacterClass) -> (usize, i32) {
    use ro_content::CharacterClass as C;
    match character_class {
        C::Warrior => (0, 1),
        C::Rogue => (1, 2),
        C::Mage => (2, 3),
        C::Priest => (3, 4),
        other => panic!("{other:?} is no creatable class"),
    }
}

#[tokio::test]
async fn every_new_character_gets_the_k284_gift_once_as_valid_items() {
    use ro_db::{AccountRepo, CharacterRepo, PasswordHash, PgAccountRepo, PgCharacterRepo};
    let db = imported().await;
    let c = load_content(db.pool()).await.unwrap();
    let accounts = PgAccountRepo::new(db.pool().clone());
    let characters = PgCharacterRepo::new(db.pool().clone());
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    // One RNG for all characters: item serials are unique over the database (K58).
    let mut random = StdRng::seed_from_u64(7);
    let mut created = 0;
    let mut staff_elements = Vec::new();
    for (n, s) in c.classes.starts().enumerate() {
        let (index, class_type) = gift_class(s.character_class);
        let gift = GIFT[index];
        // The items are what K284 names and a level-1 character of the class can use: kind, class,
        // race, required level, and each required stat within the start stat plus its free points.
        for (_, item_id, kind) in gift {
            let def = c.items.get(ro_util::ItemId(*item_id)).unwrap();
            let item = &def.item;
            assert_eq!(item.kind, *kind, "{item_id}");
            assert!([0, class_type].contains(&item.class_code), "{item_id}");
            assert_eq!(item.race_code, 0, "{item_id}");
            assert!(item.required_level <= 1, "{item_id}");
            for (required, stat) in [
                (def.required_strength, s.strength),
                (def.required_stamina, s.stamina),
                (def.required_dexterity, s.dexterity),
                (def.required_intelligence, s.intelligence),
                (def.required_charisma, s.charisma),
            ] {
                assert!(
                    required <= stat + s.stat_points,
                    "{item_id}: {required} > {stat}"
                );
            }
            if *kind == 110 {
                let e = def.elemental;
                staff_elements.push((e.lightning_damage > 0, e.fire_damage > 0, e.ice_damage > 0));
            }
        }
        let login = format!("Gift{}", char::from(b'A' + u8::try_from(n).unwrap()));
        let account = accounts.create(&login, &hash).await.unwrap();
        let req = CreateRequest {
            name: login.clone(),
            nation: s.nation,
            race: s.race,
            character_class: s.character_class,
            appearance: appearance(),
        };
        let new = initial_character(account.id, &req, &c, &mut random).unwrap();
        assert_eq!(new.start.gold, GIFT_GOLD, "{:?}", s.race);
        let row = characters.create(&new).await.unwrap();
        assert_eq!(row.gold, GIFT_GOLD);
        // Two logins: each sees exactly the gift, nothing is added by a load.
        let mut loads = Vec::new();
        for _ in 0..2 {
            let entry = characters.load_entry(row.id).await.unwrap().unwrap();
            assert_eq!(entry.row.gold, GIFT_GOLD);
            let items: Vec<StoredGiftItem> = entry
                .items
                .iter()
                .map(|i| {
                    (
                        i.container,
                        i.slot_number,
                        i.item_id,
                        i.amount,
                        i.duration,
                        i.item_flag,
                        i.expires_at.is_none(),
                        i.is_test_shop_item,
                    )
                })
                .collect();
            let expected: Vec<StoredGiftItem> = gift
                .iter()
                .map(|(slot, item_id, _)| {
                    let def = c.items.get(ro_util::ItemId(*item_id)).unwrap();
                    // a single item, its full durability, no flag, never expires, not from the test shop
                    assert_eq!(def.item.countable, 0, "{item_id}");
                    assert!(def.item.duration > 0, "{item_id}");
                    (
                        INVENTORY,
                        *slot,
                        *item_id,
                        1,
                        def.item.duration,
                        0,
                        true,
                        false,
                    )
                })
                .collect();
            assert_eq!(items, expected, "{:?}", s.race);
            let serials: std::collections::BTreeSet<i64> =
                entry.items.iter().map(|i| i.serial).collect();
            assert_eq!(serials.len(), gift.len(), "a serial per item");
            assert!(serials.iter().all(|serial| *serial > 0));
            loads.push(entry.items);
        }
        assert_eq!(loads[0], loads[1], "the second login gives nothing more");
        let stored = texts(
            db.pool(),
            &format!(
                "SELECT count(*)::text FROM game.inventory_slot WHERE character_id = {}",
                row.id.0
            ),
        )
        .await;
        assert_eq!(stored, [gift.len().to_string()]);
        created += 1;
    }
    assert_eq!(created, 16, "vacuum guard: the 16 races of class_start");
    // Each mage race's three staffs: one of lightning, one of fire, one of ice.
    assert_eq!(staff_elements.len(), 4 * 3);
    for three in staff_elements.chunks(3) {
        assert_eq!(
            three,
            [
                (true, false, false),
                (false, true, false),
                (false, false, true)
            ]
        );
    }
}

// G-P2-21 (user, 2026-12-10, guessed): with the real snapshot, every value the creator's random and
// preset buttons can produce is accepted: the lowest and highest byte each table rolls and its preset
// byte, at the row's position.
#[tokio::test]
async fn every_value_of_the_creators_random_and_preset_buttons_is_accepted() {
    let db = imported().await;
    let c = load_content(db.pool()).await.unwrap();
    let start = c.classes.starts().next().unwrap();
    let mut req = CreateRequest {
        name: "Dabrin".to_owned(),
        nation: start.nation,
        race: start.race,
        character_class: start.character_class,
        appearance: appearance(),
    };
    #[allow(
        clippy::cast_possible_truncation,
        reason = "FTrunc of the client; the creator values are a few units"
    )]
    let byte = |value: f32| -> i8 {
        // FTrunc(value * 10) as the client stores it; the creator values are a few units
        i8::try_from((f64::from(value) * 10.0).trunc() as i64).unwrap()
    };
    let mut rows = 0;
    for table in [
        "DT_Male_RandomMorphSliderBaseDB",
        "DT_Female_RandomMorphSliderBaseDB",
        "DT_StrongFemale_RandomMorphSliderBaseDB",
        "DT_MaleMorf",
    ] {
        for v in c.appearance.creator_values(table) {
            let position = usize::from(u8::from(v.morph_index));
            for value in [v.minimum_value, v.maximum_value, v.default_value] {
                req.appearance.morph_array = vec![0; MORPH_ARRAY_LEN];
                req.appearance.morph_array[position] = byte(value).to_ne_bytes()[0];
                assert!(
                    validate(&req, &c).is_ok(),
                    "{table} {} {value}",
                    v.morph_key
                );
            }
            rows += 1;
        }
    }
    // vacuum guard: the 424 rows of morph_random_limit.md
    assert_eq!(rows, 424);
    // `Body_Tone`: slider bounds -3..=3, the male random button rolls -1.0..1.0 (bytes -10..=10);
    // beyond every table it is still refused.
    let body_tone = c
        .appearance
        .creator_values("DT_Male_RandomMorphSliderBaseDB")
        .iter()
        .find(|v| v.morph_key == "Body_Tone")
        .unwrap();
    let position = usize::from(u8::from(body_tone.morph_index));
    for (value, accepted) in [(10_i8, true), (-10, true), (11, false), (-11, false)] {
        req.appearance.morph_array = vec![0; MORPH_ARRAY_LEN];
        req.appearance.morph_array[position] = value.to_ne_bytes()[0];
        assert_eq!(validate(&req, &c).is_ok(), accepted, "Body_Tone {value}");
    }
}

fn template_problem(err: ContentError) -> (&'static str, i32, i32, StartTemplateProblem) {
    match err {
        ContentError::StartTemplate {
            table,
            nation,
            character_class,
            problem,
        } => (table, nation, character_class, problem),
        other => panic!("{other}"),
    }
}

/// Inserts a row into `content.<table>` whose key column `key` is `value` and whose other NOT NULL
/// columns are 0, false or empty text.
async fn insert_content_row(pool: &PgPool, table: &str, key: &str, value: i64) {
    exec(
        pool,
        &format!(
            "DO $$ DECLARE c text; v text; BEGIN \
             SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                    string_agg(CASE WHEN column_name = '{key}' THEN '{value}' WHEN data_type = 'text' THEN '''''' \
                    WHEN data_type = 'boolean' THEN 'false' ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
             FROM information_schema.columns WHERE table_schema = 'content' AND table_name = '{table}' AND is_nullable = 'NO'; \
             EXECUTE format('INSERT INTO content.{table} (%s) VALUES (%s)', c, v); END $$"
        ),
    )
    .await;
}

#[tokio::test]
async fn the_loader_refuses_a_start_template_that_breaks_its_rules() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    // A Karus warrior (race 8, class 106) in zone 7000 (a seed row of zone_definition).
    exec(
        pool,
        &format!(
            "INSERT INTO content.build_info VALUES (1, '{BUILD}'); \
             INSERT INTO content.class_coefficient VALUES (106, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1); \
             INSERT INTO content.class_start VALUES (8, 1, 0, 106, 70, 70, 60, 50, 40, 10, 'observed', 41, 21, \
             'observed', 7000, -103610.45, -2891.3936, -56.871857, 0, 1880.2515); {}",
            ro_content::test_support::NO_IMPORTED_NAMES
        ),
    )
    .await;
    // The K284 seed's rows of the creatable pair are checked; content.item is empty here.
    assert_eq!(
        template_problem(load_content(pool).await.unwrap_err()),
        (
            "character_new_item",
            1,
            0,
            StartTemplateProblem::UnknownItem(ro_util::ItemId(120_110_041))
        )
    );
    // Without them it loads: the seed's rows of the 7 pairs that cannot be created are not checked.
    exec(
        pool,
        "DELETE FROM content.character_new_item WHERE nation = 1 AND character_class = 0",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.counts().character_new_items, 18);
    assert!(
        c.start_templates
            .template(
                ro_content::Nation::Karus,
                ro_content::CharacterClass::Warrior
            )
            .is_some()
    );

    // A magic that content.magic does not hold.
    exec(
        pool,
        "INSERT INTO content.character_new_skillbar VALUES (1, 0, 0, 0, 101001)",
    )
    .await;
    assert_eq!(
        template_problem(load_content(pool).await.unwrap_err()),
        (
            "character_new_skillbar",
            1,
            0,
            StartTemplateProblem::UnknownMagic(101_001)
        )
    );
    insert_content_row(pool, "magic", "magic_id", 101_001).await;
    // The loader reads `target_type` as a `SkillMoral` (Task 14), which has no member 0.
    exec(
        pool,
        "UPDATE content.magic SET target_type = 1 WHERE magic_id = 101001",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.counts().character_new_shortcuts, 1);

    // A premium (K101: refused until account premium exists).
    exec(
        pool,
        "UPDATE content.character_new_value SET premium_type = 1, premium_hours = 24 \
         WHERE nation = 1 AND character_class = 0",
    )
    .await;
    assert_eq!(
        template_problem(load_content(pool).await.unwrap_err()),
        (
            "character_new_value",
            1,
            0,
            StartTemplateProblem::PremiumNotAvailable
        )
    );
    exec(
        pool,
        "UPDATE content.character_new_value SET premium_type = 0, premium_hours = 0",
    )
    .await;

    // An item that content.item does not hold.
    exec(
        pool,
        "INSERT INTO content.character_new_item (nation, character_class, container, slot_number, item_id, amount) \
         VALUES (1, 0, 3, 39, 281001006, 1)",
    )
    .await;
    assert_eq!(
        template_problem(load_content(pool).await.unwrap_err()),
        (
            "character_new_item",
            1,
            0,
            StartTemplateProblem::UnknownItem(ro_util::ItemId(281_001_006))
        )
    );
    // With the item it loads: any item in an equipment slot is accepted (K101).
    insert_content_row(pool, "item", "item_id", 281_001_006).await;
    exec(
        pool,
        "UPDATE content.item SET duration = 100 WHERE item_id = 281001006",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let template = c
        .start_templates
        .template(
            ro_content::Nation::Karus,
            ro_content::CharacterClass::Warrior,
        )
        .unwrap();
    assert_eq!(template.items.len(), 1);

    // The creatable pair without its value row.
    exec(
        pool,
        "DELETE FROM content.character_new_value WHERE nation = 1 AND character_class = 0",
    )
    .await;
    assert_eq!(
        template_problem(load_content(pool).await.unwrap_err()),
        (
            "character_new_value",
            1,
            0,
            StartTemplateProblem::MissingValueRow
        )
    );
}

/// K130: this binary's import as a clone of its snapshot template. The CI runs this test first, on
/// its own (`scripts/ci.ps1` / `ci.sh`, categories `heavy` and `all`), so the template is built
/// before the other tests start and no test thread waits for another test's build.
#[tokio::test]
async fn the_snapshot_template_is_built() {
    let db = imported().await;
    let build: String =
        sqlx::query_scalar("SELECT client_build FROM content.build_info WHERE id = 1")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(build, BUILD);
}
