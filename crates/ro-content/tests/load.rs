//! `load_content` against a migrated test database: with the real snapshot of build 2026-12-17 imported (the
//! build the repository serves, K272 (2))
//! (groups 14a, 14b, 14f, 14g: the tables the loader reads; zone_definition and zone_map are seed rows
//! of the migration), and with hand-written rows for the reload and the integrity check.
//! `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use ro_content::{
    AppearanceList, CharacterClass, ContentError, ContentHandle, Nation, PlayerClass, Race,
    ValueStatus, load_content,
};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use ro_util::{ClientBuild, Exp, ItemId, NpcId, ZoneId};
use sqlx::AssertSqlSafe;

const BUILD: &str = "2026-12-23";
const DORION: &str = "/Game/Maps/Dorion/L_Dorion";

/// The mappings of the tables the loader reads: 14a, 14b (`item`), 14f, 14g, 14j (`map_replicated_actor`;
/// the `npc_stat` seed is in content migration 0014), 14g (`mount`, Task 36),
/// `pet` (Phase 4 Task 13).
const MAPPINGS: [&str; 15] = [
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
    "map_replicated_actor",
    "mount",
    "pet",
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A migrated database with [`MAPPINGS`] imported from the real snapshot.
async fn imported() -> TestDb {
    let (options, _mappings) = import_options();
    // K130: a clone of the template that holds this import (imported once per binary build).
    ro_import::test_support::imported(&options).await
}

/// The import of [`MAPPINGS`], and the folder it reads them from.
fn import_options() -> (ImportOptions, tempfile::TempDir) {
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
    (options, mapping_dir)
}

async fn exec(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// A `content.class_coefficient` row of class 106 (all factors 1) and a `content.class_start` row of
/// race 8 that starts in `zone`. The row makes the Karus warrior creatable, so the loader checks that
/// pair's start items; the K284 seed's items (content 0179) are not in this content without an import,
/// so the pair's seeded item rows are removed.
fn warrior_start_sql(zone: i32) -> String {
    format!(
        "INSERT INTO content.class_coefficient VALUES (106, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1); \
         INSERT INTO content.class_start VALUES (8, 1, 0, 106, 70, 70, 60, 50, 40, 10, 'observed', 41, 21, \
         'observed', {zone}, -103610.45, -2891.3936, -56.871857, 0, 1880.2515); \
         DELETE FROM content.character_new_item WHERE nation = 1 AND character_class = 0;"
    )
}

#[tokio::test]
async fn dorion_zone_has_a_default_level_and_start_points_for_both_nations() {
    let db = imported().await;
    let c = load_content(db.pool()).await.unwrap();
    assert_eq!(c.build.as_str(), BUILD);
    let dorion = c.zones.definition(ZoneId(7000)).unwrap();
    assert_eq!(dorion.zone_name, "Dorion");
    assert_eq!(dorion.zone_packet_name, "New_Dorion");
    let level = c.zones.default_level(ZoneId(7000)).unwrap();
    assert_eq!(level.level_path, DORION);
    assert_eq!(level.row_status, ValueStatus::Observed);
    // The two town points with LevelNumber 7000 (creation rules `startLocation`).
    for (nation, actor) in [
        (Nation::Karus, "LunaskarCastleTown1_0"),
        (Nation::Elmorad, "ProteanCastleTown1_1"),
    ] {
        let point = c.zones.start_point(DORION, nation).unwrap();
        assert_eq!(point.actor_name, actor);
        assert_eq!(point.level_number, 7000);
    }
}

/// P11-054, P11-039 / P11-063 (content 0940): the official recordings of 2026-12-25 and 2026-12-26 (client 17.0.1)
/// name the levels of Land of Despair and of the Snowball War room in NMT_Welcome, and carry the s2c 0x35 of Land of
/// Despair and of Protean's channel 3 (`docs/phase-11/re-p11-b-official-zone-levels.md`).
#[tokio::test]
async fn the_official_recordings_set_the_room_levels_and_two_zones_rules() {
    let db = imported().await;
    let c = load_content(db.pool()).await.unwrap();
    for (zone, level) in [
        (15000, "/Game/Maps/L_SoloDungeon"),
        (18501, "/Game/Maps/Deathmatch/MAP/L_SnowBall"),
    ] {
        let found = c.zones.default_level(ZoneId(zone)).unwrap();
        assert_eq!(found.level_path, level, "{zone}");
        assert_eq!(found.row_status, ValueStatus::Observed, "{zone}");
    }

    // Land of Despair's 0x35 of 2026-12-26: the six fields the class default had otherwise
    let despair = c.zones.definition(ZoneId(15000)).unwrap();
    assert_eq!((despair.minimum_level, despair.maximum_level), (1, 85));
    assert_eq!((despair.general_chat_id, despair.trade_chat_id), (0, 0));
    assert_eq!(
        (
            despair.is_trade_same_nation,
            despair.trade_player_merchant,
            despair.is_talk_same_nation,
            despair.is_war_zone,
            despair.is_player_kill_zone,
            despair.is_blink_enabled,
        ),
        (false, 0, true, true, true, false)
    );
    assert_eq!(despair.row_status, ValueStatus::Observed);

    // Protean's channel 3 (zone 1002) of 2026-12-25: up to level 85, no attack on the other nation, no PK zone
    let protean = c.zones.definition(ZoneId(1000)).unwrap();
    assert_eq!(protean.maximum_level, 85);
    assert_eq!(
        (
            protean.is_attack_other_nation,
            protean.is_player_kill_zone,
            protean.is_add_loyalty_monthly,
            protean.is_blink_enabled,
        ),
        (false, false, true, true)
    );
    assert_eq!((protean.loyalty_source, protean.loyalty_target), (50, -50));
    assert_eq!(protean.row_status, ValueStatus::Observed);
}

#[tokio::test]
async fn class_start_row_matches_the_document_sample() {
    // tables/class_start.md section 6: race 8 -> nation 1, character_class 0, class 106,
    // 70/70/60/50/40, 10 points, HP 41, SP 21, zone 7000, x -103610.45.
    let db = imported().await;
    let c = load_content(db.pool()).await.unwrap();
    let start = c
        .classes
        .start(Race::OrcWarriorMale, PlayerClass::Warlord)
        .unwrap();
    assert_eq!(start.nation, Nation::Karus);
    assert_eq!(start.character_class, CharacterClass::Warrior);
    assert_eq!(
        (
            start.strength,
            start.stamina,
            start.dexterity,
            start.intelligence,
            start.charisma
        ),
        (70, 70, 60, 50, 40)
    );
    assert_eq!(start.stat_points, 10);
    assert_eq!((start.maximum_health, start.maximum_mana), (41, 21));
    assert_eq!(start.stat_status, ValueStatus::Observed);
    assert_eq!(start.vital_status, ValueStatus::Observed);
    assert_eq!(start.zone_id, ZoneId(7000));
    // f32 inside the server (spec 6.4): the stored double rounded to the nearest f32.
    assert_eq!(start.location_cm.x, -103_610.45_f32);
    assert!(
        c.classes
            .start(Race::OrcWarriorMale, PlayerClass::BountyHunter)
            .is_none()
    );
    assert!(c.classes.coefficient(PlayerClass::Warlord).is_some());
    assert!(c.levels.exp_for(1).is_some_and(|exp| exp > Exp(0)));
}

#[tokio::test]
async fn every_loaded_table_holds_the_rows_of_the_snapshot() {
    let db = imported().await;
    let c = load_content(db.pool()).await.unwrap();
    let counts = c.counts();
    // Rows per table: the table documents (field "Rows") and the seed rows of migration 0006.
    assert_eq!(counts.class_starts, 16);
    assert_eq!(counts.class_coefficients, 30);
    assert_eq!(counts.levels, 100);
    // and Dragon's Lair 15500 of K316 (content 0550), and the Snowball War's 18501 of K349 (content 0553)
    assert_eq!(counts.zone_definitions, 32);
    // the 34 seed rows and the renewed Lunaskar and Haddar levels of content 0171 (client build 2026-12-17)
    assert_eq!(counts.zone_levels, 36);
    // the PlayerTown_C actors of every level and the unsuffixed rows of monster-info.jsonl
    assert_eq!(counts.start_points, 190);
    assert_eq!(counts.npc_templates, 1099);
    // 14j: the 31 Dorion NPCs seeded by content migration 0014 and the 72 town NPCs of the other
    // levels of 0039 (npc_init_seed.md), the two event NPCs of 0240, Ayaz Ata of 0330, and the placed actors of
    // every level (map_replicated_actor.md)
    assert_eq!(counts.npc_init_seeds, 31 + 72 + 2 + 1);
    assert_eq!(counts.level_actors, 503);
    assert_eq!(counts.items, 27711);
    assert_eq!(counts.appearance_options, 632);
    assert_eq!(counts.tattoo_options, 162);
    assert_eq!(counts.morph_limits, 224);
    // the 48 rows of mount.md and 810450450 of build 2026-12-17
    assert_eq!(counts.mounts, 49);
    // The sample row of docs/data/tables/mount.md section 6.
    assert_eq!(c.mounts.speed(ItemId(800_450_010)), Some(900.0));
    assert_eq!(counts.pets, 45);
    // The sample row of docs/data/tables/pet.md section 6; its NPC id is the one of an official pet.
    let kitty = c.pets.get(ItemId(508_149_190)).unwrap();
    assert_eq!(
        (kitty.npc_id, kitty.loot_radius_cm),
        (NpcId(100_211), 2300.0)
    );
    // Lookups over the loaded rows.
    let any_item = sqlx::query_scalar::<_, i32>("SELECT min(item_id) FROM content.item")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert!(c.items.item(ItemId(any_item)).is_some());
    let any_npc = sqlx::query_scalar::<_, i32>("SELECT min(npc_id) FROM content.npc_template")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert!(c.npcs.template(NpcId(any_npc)).is_some());
    let skins = c
        .appearance
        .options(Race::OrcWarriorMale, AppearanceList::SkinColor);
    assert!(!skins.is_empty());
    assert!(skins.iter().all(|o| o.color.is_some()));
    assert!(
        skins
            .iter()
            .enumerate()
            .all(|(i, o)| usize::try_from(o.position).ok() == Some(i))
    );
    assert!(
        c.appearance
            .options(Race::HumanWarriorMale, AppearanceList::SkinColor)
            .is_empty()
    );
    assert!(!c.appearance.tattoos(Race::OrcWarriorMale).is_empty());
    assert_eq!(
        c.appearance.morph_limits("DT_MorphSliderGroupDB_00").len(),
        112
    );
}

#[tokio::test]
async fn snapshot_after_replace_sees_the_new_content_and_old_arcs_stay_valid() {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        &format!(
            "INSERT INTO content.build_info VALUES (1, '{BUILD}'); {}",
            ro_content::test_support::NO_IMPORTED_NAMES
        ),
    )
    .await;
    let handle = ContentHandle::new(load_content(db.pool()).await.unwrap());
    let old: Arc<_> = handle.snapshot();
    assert_eq!(old.levels.exp_for(1), None);

    exec(
        db.pool(),
        "INSERT INTO content.level_exp VALUES (1, 30), (2, 90);",
    )
    .await;
    handle
        .replace(load_content(db.pool()).await.unwrap())
        .unwrap();

    let new = handle.snapshot();
    assert_eq!(new.levels.exp_for(1), Some(Exp(30)));
    assert_eq!(new.levels.exp_for(2), Some(Exp(90)));
    assert_eq!(new.levels.exp_for(3), None);
    // The arc taken before the replace still holds the content it was taken from.
    assert_eq!(old.levels.exp_for(1), None);
    assert_eq!(old.counts().levels, 0);
    assert!(!Arc::ptr_eq(&old, &new));
}

/// Phase 8 Task 22c: an edit is loaded inside its own transaction before it is committed. Everybody else
/// still reads the old value, and a rollback leaves nothing.
#[tokio::test]
async fn an_uncommitted_edit_is_loaded_in_its_own_transaction_only() {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        &format!(
            "INSERT INTO content.build_info VALUES (1, '{BUILD}'); {}",
            ro_content::test_support::NO_IMPORTED_NAMES
        ),
    )
    .await;
    exec(db.pool(), "INSERT INTO content.level_exp VALUES (1, 30);").await;
    let mut tx = db.pool().begin().await.unwrap();
    let refused = ro_content::load_content_in(&mut tx).await.unwrap_err();
    assert!(
        matches!(&refused, ContentError::Isolation(level) if level == "read committed"),
        "{refused}"
    );
    tx.rollback().await.unwrap();

    let mut tx = db.pool().begin().await.unwrap();
    for sql in [
        "SET TRANSACTION ISOLATION LEVEL REPEATABLE READ",
        "UPDATE content.level_exp SET maximum_experience = 45",
    ] {
        sqlx::query(sql).execute(&mut *tx).await.unwrap();
    }
    let edited = ro_content::load_content_in(&mut tx).await.unwrap();
    assert_eq!(edited.levels.exp_for(1), Some(Exp(45)));
    let others = load_content(db.pool()).await.unwrap();
    assert_eq!(others.levels.exp_for(1), Some(Exp(30)));
    // The transaction is still the caller's: it can write on, and take everything back.
    sqlx::query("UPDATE content.level_exp SET maximum_experience = 60")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let after = load_content(db.pool()).await.unwrap();
    assert_eq!(after.levels.exp_for(1), Some(Exp(30)));
}

/// Phase 8 Task 22c, K52: an import writes the tables and leaves the GMs' edits alone, so the edited value
/// still lies over the imported one afterwards.
#[tokio::test]
async fn an_edit_survives_the_next_import() {
    const KNIFE: i32 = 110_010_041;
    let db = imported().await;
    let damage = |c: &ro_content::Content| c.items.get(ItemId(KNIFE)).unwrap().damage;
    let original = damage(&load_content(db.pool()).await.unwrap());
    let edited = original + 7;
    exec(
        db.pool(),
        &format!(
            "INSERT INTO content.imported_value_override \
             (table_name, row_key, column_name, value, is_enabled, changed_by_account_id, updated_at) \
             VALUES ('item', '{{\"item_id\": {KNIFE}}}', 'damage', '{edited}', true, 1, now()); \
             UPDATE content.item SET damage = {original} + 1 WHERE item_id = {KNIFE};"
        ),
    )
    .await;
    let (options, _mappings) = import_options();
    ro_import::run_import(db.pool(), &options).await.unwrap();

    let c = load_content(db.pool()).await.unwrap();
    assert_eq!(damage(&c), edited);
    assert_eq!(c.edits.set_aside, []);
    let [applied] = c.edits.applied.as_slice() else {
        panic!("{:?}", c.edits.applied);
    };
    assert_eq!(
        applied.imported,
        ro_content::overrides::CellValue::Integer(i64::from(original)),
        "the import did write the row"
    );
}

#[tokio::test]
async fn nothing_imported_is_refused() {
    let db = TestDb::pooled().await;
    let err = load_content(db.pool()).await.unwrap_err();
    assert!(matches!(err, ContentError::NotImported), "{err}");
}

#[tokio::test]
async fn class_start_in_a_zone_without_definition_is_refused() {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        &format!(
            "INSERT INTO content.build_info VALUES (1, '{BUILD}'); {} {}",
            ro_content::test_support::NO_IMPORTED_NAMES,
            warrior_start_sql(99_999)
        ),
    )
    .await;
    let err = load_content(db.pool()).await.unwrap_err();
    assert!(
        matches!(
            err,
            ContentError::UnknownStartZone {
                race: 8,
                zone_id: 99_999
            }
        ),
        "{err}"
    );
    // The same row in zone 7000 (a seed row of zone_definition) loads.
    exec(
        db.pool(),
        "UPDATE content.class_start SET zone_id = 7000 WHERE race = 8;",
    )
    .await;
    let c = load_content(db.pool()).await.unwrap();
    assert!(
        c.classes
            .start(Race::OrcWarriorMale, PlayerClass::Warlord)
            .is_some()
    );
}

#[tokio::test]
async fn a_status_text_outside_the_three_statuses_is_refused() {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        &format!(
            "INSERT INTO content.build_info VALUES (1, '{BUILD}'); {} {} \
             UPDATE content.class_start SET vital_status = 'probably' WHERE race = 8;",
            ro_content::test_support::NO_IMPORTED_NAMES,
            warrior_start_sql(7000)
        ),
    )
    .await;
    let err = load_content(db.pool()).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "content.class_start.vital_status: invalid value \"probably\""
    );
}

/// The `InitNpcClinet` values of the Dorion NPCs (content migration 0014, npc_init_seed.md section 2):
/// values of the reference capture, and the weakest status of each seed.
#[tokio::test]
async fn dorion_npc_init_seeds_hold_the_capture_values() {
    let db = imported().await;
    let c = load_content(db.pool()).await.unwrap();
    // Althea: InitNpcClinet frame 1917 chSeq 863 (NpcType 21, SellingGrup 253, NpcLevel 70); MaxHp
    // 100000 on the NPC_C opens ch 148 and 341.
    let althea = c.npcs.init_seed(NpcId(7111)).unwrap();
    assert_eq!(althea.name, "[Potion Merchant] Althea");
    assert_eq!(
        (
            althea.npc_type,
            althea.selling_group,
            althea.level,
            althea.title,
            althea.box_drop_type
        ),
        (21, 253, 70, 0, 0)
    );
    assert_eq!(althea.maximum_health, 100_000);
    // maxMana 2000 of her TCP 0x03/0x05 entries (actors 263, 264)
    assert_eq!(althea.maximum_mana, Some(2000));
    assert_eq!(althea.status, ValueStatus::Observed);
    // Gordo: frame 1918 chSeq 887 (NpcType 31, SellingGrup 201); id 8029, not 9029.
    let gordo = c.npcs.init_seed(NpcId(8029)).unwrap();
    assert_eq!((gordo.npc_type, gordo.selling_group), (31, 201));
    // Adrian: his open was captured after 0014 was written (content 0039), 100000 for the guessed 10000
    let adrian = c.npcs.init_seed(NpcId(7109)).unwrap();
    assert_eq!(
        (adrian.maximum_health, adrian.maximum_mana, adrian.status),
        (100_000, Some(2000), ValueStatus::Observed)
    );
    // Roland: frame 1982 chSeq 927, no NpcType or SellingGrup written (0); his open was not captured,
    // so his HP is the guessed 10000 (K106).
    let roland = c.npcs.init_seed(NpcId(7101)).unwrap();
    assert_eq!(
        (roland.npc_type, roland.selling_group, roland.level),
        (0, 0, 70)
    );
    assert_eq!(roland.maximum_health, 10_000);
    // no TCP entry of his was captured: no maximum MP, still a seed
    assert_eq!(roland.maximum_mana, None);
    assert_eq!(roland.status, ValueStatus::Guessed);
    // vacuum guard and statuses over every seed: observed are the ids with a captured open, 9 of
    // Dorion, 10 of Lunaskar, 1 of Death Valley and 2 of Haddar Lighlands
    let seeds: Vec<_> = sqlx::query_scalar::<_, i32>("SELECT npc_id FROM content.npc_stat")
        .fetch_all(db.pool())
        .await
        .unwrap()
        .into_iter()
        .filter_map(|id| c.npcs.init_seed(NpcId(id)))
        .collect();
    // the 31 of Dorion (0014), the 72 of the other levels (0039), the two event NPCs of Dorion (0240, guessed)
    // and Ayaz Ata 62019 (content 0330, the New Year values of 0542), which the checks below leave out; the Snowmen
    // 62002 and Chestmunch 62006 have no name, so no init seed
    assert_eq!(seeds.len(), 31 + 72 + 2 + 1);
    const NEW_YEAR: [i32; 3] = [62_019, 62_002, 62_006];
    let seeds: Vec<_> = seeds
        .into_iter()
        .filter(|s| !NEW_YEAR.contains(&s.npc_id.0))
        .collect();
    assert_eq!(seeds.len(), 31 + 72 + 2);
    assert_eq!(
        seeds
            .iter()
            .filter(|s| s.status == ValueStatus::Observed)
            .count(),
        9 + 10 + 1 + 2
    );
    assert!(
        seeds
            .iter()
            .all(|s| s.level == 70 && c.npcs.template(s.npc_id).is_some())
    );
}

/// The seeds of the other levels (content migration 0039, npc_init_seed.md section 7): the
/// values of the official `InitNpcClinet` replies, and the guessed ones of Protean.
#[tokio::test]
async fn the_town_npc_seeds_hold_the_captured_and_the_guessed_values() {
    use ValueStatus::{Guessed, Observed};
    let db = imported().await;
    let c = load_content(db.pool()).await.unwrap();
    for (npc, name, npc_type, group, health, status) in [
        // Lunaskar: capture phase3-official-20261212-173003, frames 5064-5066 (replies), 4953 and
        // 4958 (opens of LuferPotion and LuferWeapon)
        (8045, "[Weapon Merchant] Bargo", 22, 201, 100_000, Observed),
        (
            8049,
            "[Potion Merchant] Shera",
            21,
            253,
            50_000_000,
            Observed,
        ),
        // the official name differs from the template's "[Quest] Zaos"
        (81008, "Zaos", 0, 0, 100_000, Guessed),
        // Death Valley: capture full-proxy-20261206-190608, frame 15186
        (9029, "[Storage Keeper] Gordo", 31, 201, 100_000, Guessed),
        (60502, "[Quest] Gurang", 0, 0, 100_000, Observed),
        // Haddar Lighlands: capture phase3-official-20261212-173003, frames 29726 and 86289
        (8321, "[Quest] Bogar", 0, 0, 100_000, Observed),
        // Narun Tower and Protean: no capture
        (80110, "[Quest] Nia", 0, 0, 100_000, Guessed),
        (8027, "[Weapon Merchant] Jonas", 22, 201, 100_000, Guessed),
        (
            8031,
            "[Potion Merchant] Sybel",
            21,
            253,
            50_000_000,
            Guessed,
        ),
        (80001, "[Quest] Alexia", 0, 0, 100_000, Guessed),
    ] {
        let seed = c.npcs.init_seed(NpcId(npc)).unwrap();
        assert_eq!(
            (
                seed.name.as_str(),
                seed.npc_type,
                seed.selling_group,
                seed.maximum_health,
                seed.status
            ),
            (name, npc_type, group, health, status),
            "{npc}"
        );
        assert_eq!(
            (
                seed.level,
                seed.title,
                seed.box_drop_type,
                seed.maximum_mana
            ),
            (70, 0, 0, Some(2000)),
            "{npc}"
        );
    }
}

/// The placed actors of L_Dorion the server opens at join (map_replicated_actor.md section 6), imported
/// from the level export: 48 `NPC_C` (`AgathaQuest_0`, Ayaz Ata 62019, is new in build 2026-12-17; the other
/// 47 are those of build 2026-12-04), the chat area and the world settings, with the NPC ids of the
/// captured opens.
#[tokio::test]
async fn dorion_level_actors_are_the_capture_inventory() {
    let db = imported().await;
    let c = load_content(db.pool()).await.unwrap();
    let actors = c.npcs.level_actors(DORION);
    let of_class = |class: &str| actors.iter().filter(|a| a.actor_class == class).count();
    assert_eq!(actors.len(), 50);
    assert_eq!(of_class("NPC_C"), 48);
    assert_eq!(of_class("ChatAreaMaradon_C"), 1);
    assert_eq!(of_class("WorldSettings"), 1);
    let by_name = |name: &str| actors.iter().find(|a| a.actor_name == name).unwrap();
    // SpawnSSid of the captured NPC_C opens (ch 121/145/148/310/311/338/341)
    for (name, npc) in [
        ("SylasSupplyMerchant2", 7112),
        ("GildedStorageKeeper2", 8029),
        ("AltheaPotionMerchant3", 7111),
        ("GildedStorageKeeper3", 8029),
        ("SylasSupplyMerchant3", 7112),
        ("AgathaQuest", 7114),
        ("AltheaPotionMerchant4", 7111),
    ] {
        assert_eq!(by_name(name).npc_id, Some(NpcId(npc)), "{name}");
    }
    // the actor name does not tell the NPC: InitNpcClinet NpcName of these actors
    assert_eq!(by_name("AdrianWeaponMerchant").npc_id, Some(NpcId(7110)));
    assert_eq!(by_name("AltheaPotionMerchant2").npc_id, Some(NpcId(8003)));
    assert_eq!(by_name("RISEMASTER2").npc_id, Some(NpcId(80123)));
    // every placed NPC has an init seed and a placement from the level
    for actor in actors.iter().filter(|a| a.actor_class == "NPC_C") {
        let npc = actor.npc_id.unwrap();
        assert!(c.npcs.init_seed(npc).is_some(), "{}", actor.actor_name);
        assert!(actor.placement.is_some(), "{}", actor.actor_name);
    }
    // Agatha (7114): her root component in the level export (the world map POI has the same x, y)
    let agatha = by_name("AgathaQuest").placement.unwrap();
    assert_eq!(
        agatha.location_cm,
        glam::Vec3::new(-110_929.18, -3_495.852_5, -189.942_43)
    );
    // stored yaw 195.38895, normalised to (-180, 180] (map_replicated_actor.md section 2)
    assert_eq!(agatha.rotation.yaw_deg, -164.611_05);
    // the attached root (map_replicated_actor.md 2c): world x, y equal its POI at f32 precision
    let attached = by_name("GildedStorageKeeper4").placement.unwrap();
    assert_eq!(
        (attached.location_cm.x, attached.location_cm.y),
        (-87_957.13, -11_862.603)
    );
    assert!(by_name("WorldSettings_1").placement.is_none());
    let chat = by_name("ChatAreaMaradon_2").placement.unwrap();
    assert_eq!(
        chat.location_cm,
        glam::Vec3::new(-137_677.4, -25_359.863, 1_659.992_2)
    );
}

/// Every one of the seven init values of a seed needs its status row (R-PROTO-10): without the row of
/// Roland's guessed maximum_health the seed would read as observed, so the load is refused.
#[tokio::test]
async fn a_seed_without_the_status_row_of_one_init_value_is_refused() {
    let db = imported().await;
    // vacuum guard: the content loads with every status row present
    assert!(load_content(db.pool()).await.is_ok());
    exec(
        db.pool(),
        "DELETE FROM content.npc_stat_value_status WHERE npc_id = 7101 AND column_name = 'maximum_health'",
    )
    .await;
    match load_content(db.pool()).await {
        Err(ContentError::InvalidValue {
            table: "npc_stat_value_status",
            column: "column_name",
            value,
        }) => assert_eq!(
            value.to_string(),
            "\"npc 7101 has no status row for maximum_health\""
        ),
        other => panic!("expected the missing status row to be refused, got {other:?}"),
    }
}

/// A filled `maximum_mana` (TCP 0x03/0x05) needs its status row too (R-PROTO-10): Althea's observed
/// 2000 without its row is refused; an NPC whose `maximum_mana` is NULL needs none (Roland loads).
#[tokio::test]
async fn a_filled_maximum_mana_without_its_status_row_is_refused() {
    let db = imported().await;
    // vacuum guard: the content loads with every status row present
    assert!(load_content(db.pool()).await.is_ok());
    exec(
        db.pool(),
        "DELETE FROM content.npc_stat_value_status WHERE npc_id = 7111 AND column_name = 'maximum_mana'",
    )
    .await;
    match load_content(db.pool()).await {
        Err(ContentError::InvalidValue {
            table: "npc_stat_value_status",
            column: "column_name",
            value,
        }) => assert_eq!(
            value.to_string(),
            "\"npc 7111 has no status row for maximum_mana\""
        ),
        other => panic!("expected the missing status row to be refused, got {other:?}"),
    }
}

/// G-Q-49: the status row of a NULL `maximum_mana` describes no value of the seed, so it does not lower
/// the seed's status: Adrian without his maximum MP, its row turned to guessed, stays observed.
#[tokio::test]
async fn the_status_of_a_null_maximum_mana_is_not_folded_into_the_seed() {
    let db = imported().await;
    // vacuum guard: Adrian holds an observed maximum MP with its row
    let c = load_content(db.pool()).await.unwrap();
    let adrian = c.npcs.init_seed(NpcId(7109)).unwrap();
    assert_eq!(
        (adrian.maximum_mana, adrian.status),
        (Some(2000), ValueStatus::Observed)
    );
    exec(
        db.pool(),
        "UPDATE content.npc_stat SET maximum_mana = NULL WHERE npc_id = 7109",
    )
    .await;
    exec(
        db.pool(),
        "UPDATE content.npc_stat_value_status SET value_status = 'guessed' \
         WHERE npc_id = 7109 AND column_name = 'maximum_mana'",
    )
    .await;
    let c = load_content(db.pool()).await.unwrap();
    let adrian = c.npcs.init_seed(NpcId(7109)).unwrap();
    assert_eq!(
        (adrian.maximum_mana, adrian.status),
        (None, ValueStatus::Observed)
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

/// The rows of migration content/0260, both price lists (F 31129): `hall_twelve_allows_54_members`,
/// `grade_follows_the_hall`, `hall_needs_library_and_treasury` and
/// `galantis_is_twenty_times_the_gold_of_aarvad`, with the Tavern's first Galantis time corrected by content/1006.
/// That every level has a price is a rule of the loader.
#[tokio::test]
async fn both_price_lists_of_the_clan_buildings_are_loaded() {
    use ro_content::ClanCostVersion::{Aarvad, Galantis};
    use ro_content::clan_building::ClanEffect;

    const HALL: i32 = 1;
    const TAVERN: i32 = 14;
    let db = imported().await;
    let table = load_content(db.pool()).await.unwrap().clan_buildings;
    assert_eq!((table.types().count(), table.len()), (15, 346));
    let hall = |effect| -> Vec<i32> {
        let levels = 1..=12;
        levels
            .map(|level| table.effect(HALL, level, effect).unwrap())
            .collect()
    };
    let places = [1, 2, 3, 4, 6, 8, 10, 12, 15, 18, 21, 24];
    assert_eq!(hall(ClanEffect::MemberPlaces), places, "30 and 24 are 54");
    let grades = [1, 1, 2, 2, 3, 3, 3, 4, 4, 5, 5, 6];
    assert_eq!(hall(ClanEffect::Grade), grades);
    assert!(table.needs(HALL, 2).is_empty());
    assert_eq!(table.needs(HALL, 3), [(2, 2), (3, 2)]);
    let first = table.price(Aarvad, HALL, 1).unwrap();
    assert_eq!((first.gold, first.battle_points), (40_000, 20_000));
    assert_eq!((first.upgrade_seconds, first.materials.len()), (6, 4));
    assert!(first.repair.is_empty(), "the hall is never damaged");
    let mut other_time = Vec::new();
    for (building, kind) in table.types() {
        for level in 1..=kind.maximum_level {
            let a = table.price(Aarvad, building, level).unwrap();
            let g = table.price(Galantis, building, level).unwrap();
            let what = format!("building {building} level {level}");
            assert_eq!(g.gold, 20 * a.gold, "{what}");
            assert_eq!(g.battle_points, 2 * a.battle_points, "{what}");
            assert_eq!(g.blueprints, 4 * a.blueprints, "{what}");
            if g.upgrade_seconds != 2 * a.upgrade_seconds {
                other_time.push((building, level, g.upgrade_seconds));
            }
        }
    }
    // The page prints Tavern 1 on Galantis as "0,2 (1 sn)"; content/1006 stores the 12 s of the rule (WP-2.8).
    assert_eq!(other_time, [], "every Galantis time is twice Aarvad's");
    let tavern = table.price(Galantis, TAVERN, 1).unwrap();
    assert_eq!(tavern.upgrade_seconds, 12, "0.2 minutes");
}
