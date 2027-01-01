//! Group 14j (Dorion seed, K35, K106; Phase 1 Task 22): `content.map_replicated_actor` (extractor
//! `level_actor`, part `replicated_actor`) imported from the real level export of build 2026-12-04
//! (re-exported with `NPC_C` and `WorldSettings`), checked against the reference capture (actor and NPC
//! of every L_Dorion actor) and the world map POIs (positions), and the `InitNpcClinet` seed of
//! `content.npc_stat` written by content migration 0014 (`docs/data/tables/map_replicated_actor.md`,
//! `docs/data/tables/npc_init_seed.md`). The read-only checks share ONE import (`common/shared.rs`);
//! `RO_TEST_DB_URL` is mandatory.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use common::shared::{ImportedGroup, check};
use common::{count, real_mapping_options, texts};
use ro_import::run_import;

/// The table of the group and the imported tables its checks refer to (`map` is the key of
/// `map_poi.map_name`).
const MAPPINGS: [&str; 5] = [
    "map_replicated_actor",
    "map_anvil",
    "npc_template",
    "map",
    "map_poi",
];
/// Rows of the level export of build 2026-12-23 (map_replicated_actor.md "Rows"; P9-460): 403 NPC_C, 65
/// WorldSettings, 34 replicating chat areas and the jail's BP_JailEscape_C (12-04: 394, 65, 33, none).
const ROWS: i64 = 503;
const DORION: &str = "/Game/Maps/Dorion/L_Dorion";

/// Every placed `NPC_C` of L_Dorion and the NPC its `InitNpcClinet` reply named (reference capture
/// zone-20261204-141121-multi; NpcName joined to `npc_template.name`, Gordo = 8029 by the captured
/// `SpawnSSid`): the level's `SSid` must give the same id.
const DORION_NPCS: [(&str, i32); 48] = [
    ("AdrianWeaponMerchant", 7110),         // frame 1917 chSeq 855
    ("AdrianWeaponMerchant2", 7110),        // frame 1917 chSeq 857
    ("AgathaQuest", 7114),                  // frame 1917 chSeq 859
    ("AgathaQuest_0", 62019),               // Ayaz Ata, placed in L_Dorion by build 2026-12-23
    ("AkashathePeacemaker", 7108),          // frame 1917 chSeq 861
    ("AltheaPotionMerchant", 7111),         // frame 1917 chSeq 863
    ("AltheaPotionMerchant2", 8003),        // frame 1917 chSeq 865
    ("AltheaPotionMerchant3", 7111),        // frame 1917 chSeq 867
    ("AltheaPotionMerchant4", 7111),        // frame 1917 chSeq 869
    ("AltheaPotionMerchant5", 7111),        // frame 1917 chSeq 871
    ("AltheaPotionMerchant6", 7111),        // frame 1918 chSeq 873
    ("ArgusSentinel", 7103),                // frame 1918 chSeq 875
    ("ChiefKargBloodthirstChampion", 7202), // frame 1918 chSeq 877
    ("DragaArmorMerchant", 7209),           // frame 1918 chSeq 879
    ("DrakkaSentinel", 7203),               // frame 1918 chSeq 881
    ("DurokQuest", 7207),                   // frame 1918 chSeq 883
    ("GarrickScout", 7105),                 // frame 1918 chSeq 885
    ("GildedStorageKeeper", 8029),          // frame 1918 chSeq 887
    ("GildedStorageKeeper2", 8029),         // frame 1918 chSeq 889
    ("GildedStorageKeeper3", 8029),         // frame 1918 chSeq 891
    ("GildedStorageKeeper4", 8029),         // frame 1918 chSeq 893
    ("GildedStorageKeeper5", 8029),         // frame 1918 chSeq 895
    ("GildedStorageKeeper6", 8029),         // frame 1919 chSeq 897
    ("GildedStorageKeeper7", 8029),         // frame 1919 chSeq 899
    ("GrakGuardCaptain", 7201),             // frame 1919 chSeq 901
    ("GrishkaPotionMerchant", 7210),        // frame 1919 chSeq 903
    ("GrommScout", 7205),                   // frame 1919 chSeq 905
    ("GrothWeaponMerchant", 7208),          // frame 1919 chSeq 907
    ("GruffQuest", 7106),                   // frame 1919 chSeq 909
    ("HaldunQuest", 7113),                  // frame 1982 chSeq 911
    ("LeonQuest", 7107),                    // frame 1982 chSeq 913
    ("MarcusArmorMerchant", 7109),          // frame 1982 chSeq 915
    ("MarcusArmorMerchant2", 7109),         // frame 1982 chSeq 917
    ("NPC17", 8047),                        // frame 1982 chSeq 919
    ("NPC49", 8132),                        // frame 1982 chSeq 921
    ("RISEMASTER", 80109),                  // frame 1982 chSeq 923
    ("RISEMASTER2", 80123),                 // frame 1982 chSeq 925
    ("RolandGuardCaptain", 7101),           // frame 1982 chSeq 927
    ("RuknarSupplyMerchant", 7211),         // frame 1982 chSeq 929
    ("SirAricDownbladeChampion", 7102),     // frame 1983 chSeq 931
    ("SylasSupplyMerchant", 7112),          // frame 1983 chSeq 933
    ("SylasSupplyMerchant2", 7112), // frame 1983 chSeq 935 (and its open: ch 121 frame 1693)
    ("SylasSupplyMerchant3", 7112), // frame 1983 chSeq 936
    ("SylasSupplyMerchant4", 7112), // frame 1983 chSeq 938
    ("SylasSupplyMerchant5", 7112), // frame 1983 chSeq 940
    ("ThorenTheBlacksmith", 7104),  // frame 1983 chSeq 942
    ("ThroktheMiner", 7204),        // frame 1983 chSeq 944
    ("UrgothQuest", 7206),          // frame 1983 chSeq 946
];

/// The other placed actors the capture opens in L_Dorion: ch 45 (frame 1485) and ch 46 (frame 1486).
const DORION_OTHERS: [(&str, &str); 2] = [
    ("ChatAreaMaradon_2", "ChatAreaMaradon_C"),
    ("WorldSettings_1", "WorldSettings"),
];

async fn one(group: &ImportedGroup, sql: &str) -> String {
    let rows = texts(group.db.pool(), sql).await;
    assert_eq!(rows.len(), 1, "{sql}: {rows:?}");
    rows[0].clone()
}

// --- import -----------------------------------------------------------------------------------------

async fn the_table_imports_from_the_real_level_export_with_parity(group: &ImportedGroup) {
    assert_eq!(group.import.tables.len(), MAPPINGS.len());
    for t in &group.import.tables {
        assert_eq!(
            (t.source_rows, t.diff, t.collapsed_rows),
            (t.db_rows, 0, 0),
            "{}",
            t.table
        );
    }
    let parity = &group.parity;
    assert!(parity.complete && parity.is_parity(), "{parity}");
    assert_eq!(
        count(group.db.pool(), "content.map_replicated_actor").await,
        ROWS
    );
    let mut classes = texts(
        group.db.pool(),
        "SELECT actor_class || '=' || count(*) FROM content.map_replicated_actor \
         GROUP BY actor_class",
    )
    .await;
    classes.sort();
    assert_eq!(
        classes,
        [
            "BP_JailEscape_C=1",
            "ChatAreaMaradon_C=33",
            "ChatArea_Base_C=1",
            "NPC_C=403",
            "WorldSettings=65"
        ]
    );
}

// --- the capture inventory of L_Dorion -------------------------------------------------------------------

async fn every_class_the_capture_opens_in_dorion_has_its_rows(group: &ImportedGroup) {
    let classes = texts(
        group.db.pool(),
        &format!(
            "SELECT actor_class || '=' || count(*) FROM content.map_replicated_actor \
             WHERE level_path = '{DORION}' GROUP BY actor_class ORDER BY actor_class"
        ),
    )
    .await;
    assert_eq!(
        classes,
        ["ChatAreaMaradon_C=1", "NPC_C=48", "WorldSettings=1"]
    );
    let mut stored = texts(
        group.db.pool(),
        &format!(
            "SELECT actor_name || '=' || actor_class || '=' || coalesce(npc_id::text, '-') \
             FROM content.map_replicated_actor WHERE level_path = '{DORION}' ORDER BY actor_name"
        ),
    )
    .await;
    // byte order on both sides (the database collation orders `=` and digits differently)
    stored.sort();
    let mut expected: Vec<String> = DORION_NPCS
        .iter()
        .map(|(name, npc)| format!("{name}=NPC_C={npc}"))
        .chain(
            DORION_OTHERS
                .iter()
                .map(|(name, class)| format!("{name}={class}=-")),
        )
        .collect();
    expected.sort();
    assert_eq!(stored, expected);
}

/// Each placed NPC stands where the world map draws an NPC of the same id (`map_poi`, live-verified;
/// map_replicated_actor.md section 6): per id the same number of actors as POIs, and each actor's x and
/// y equal those of exactly one POI of its id at f32 precision (the client's precision; the attached
/// root of 2c is composed in f64). z is not compared: the POI lies 97-138 units under the root.
async fn dorion_npcs_stand_on_the_world_map_pois_of_their_id(group: &ImportedGroup) {
    let matches = texts(
        group.db.pool(),
        &format!(
            "SELECT a.actor_name || '=' || count(p.*) FROM content.map_replicated_actor a \
             LEFT JOIN content.map_poi p ON p.map_package = a.level_path AND p.layer = 0 \
             AND p.identifier = a.npc_id AND p.x::real = a.location_x::real \
             AND p.y::real = a.location_y::real \
             WHERE a.level_path = '{DORION}' AND a.actor_class = 'NPC_C' \
             GROUP BY a.actor_name HAVING count(p.*) <> 1 ORDER BY a.actor_name"
        ),
    )
    .await;
    // Ayaz Ata (62019), whom build 2026-12-23 places in L_Dorion as AgathaQuest_0, has no POI: the world map of
    // the build draws no NPC of that id
    assert_eq!(matches, ["AgathaQuest_0=0"]);
    let used_twice = one(
        group,
        &format!(
            "SELECT count(*)::text FROM (SELECT npc_id, location_x::real, location_y::real \
             FROM content.map_replicated_actor WHERE level_path = '{DORION}' AND actor_class = 'NPC_C' \
             GROUP BY 1, 2, 3 HAVING count(*) > 1) d"
        ),
    )
    .await;
    assert_eq!(used_twice, "0");
    let counts = texts(
        group.db.pool(),
        &format!(
            "SELECT a.npc_id || '=' || a.n || '/' || coalesce(p.n, 0) FROM \
             (SELECT npc_id, count(*) AS n FROM content.map_replicated_actor \
              WHERE level_path = '{DORION}' AND actor_class = 'NPC_C' GROUP BY npc_id) a \
             LEFT JOIN (SELECT identifier, count(*) AS n FROM content.map_poi \
              WHERE map_package = '{DORION}' AND layer = 0 GROUP BY identifier) p \
             ON p.identifier = a.npc_id WHERE p.n IS DISTINCT FROM a.n"
        ),
    )
    .await;
    // Ayaz Ata again: one actor, no POI
    assert_eq!(counts, ["62019=1/0"]);
    // vacuum guard: the 48 NPCs were compared (47 and Ayaz Ata of build 2026-12-23)
    let compared = one(
        group,
        &format!(
            "SELECT count(*)::text FROM content.map_replicated_actor \
             WHERE level_path = '{DORION}' AND actor_class = 'NPC_C'"
        ),
    )
    .await;
    assert_eq!(compared, "48");
}

async fn every_npc_id_is_a_template_and_only_npcs_have_one(group: &ImportedGroup) {
    let broken = one(
        group,
        "SELECT count(*)::text FROM content.map_replicated_actor a WHERE \
         (a.actor_class = 'NPC_C') <> (a.npc_id IS NOT NULL) OR (a.npc_id IS NOT NULL AND NOT EXISTS \
         (SELECT 1 FROM content.npc_template t WHERE t.npc_id = a.npc_id))",
    )
    .await;
    assert_eq!(broken, "0");
    // only WorldSettings has no transform; every other actor has all six values
    let partial = one(
        group,
        "SELECT count(*)::text FROM content.map_replicated_actor WHERE \
         (actor_class = 'WorldSettings') <> (location_x IS NULL) \
         OR num_nulls(location_x, location_y, location_z, rotation_pitch, rotation_yaw, \
         rotation_roll) NOT IN (0, 6)",
    )
    .await;
    assert_eq!(partial, "0");
}

// --- the npc_stat seeds of migrations 0014 and 0039 -------------------------------------------------------------

async fn every_seeded_value_has_its_source(group: &ImportedGroup) {
    let pool = group.db.pool();
    // The seed rows are the named ones (InitNpcClinet NpcName); the Phase 3 monster rows of content
    // migrations 0035 … 0037 (K161, K162) have no name and are checked by
    // `ro-content::phase3_npc_magic`.
    // The guard tower 100000 has a name too (content 1040, K420: the monster entry's `Tower`); it is no InitNpcClinet
    // seed and is checked by `the_guard_towers_name_is_observed` below.
    let seeded = "SELECT npc_id FROM content.npc_stat WHERE name IS NOT NULL AND npc_id <> 100000";
    assert_eq!(
        one(group, &format!("SELECT count(*)::text FROM ({seeded}) s")).await,
        // and Ayaz Ata 62019 of content 0330 (client build 2026-12-17)
        "106"
    );
    assert_eq!(
        count(pool, "content.npc_stat").await,
        // ... the 8 monsters of Sevenfold of content 0304, Balrog 21005 of content 0311 (Phase 5 Task 5b) and
        // Hexcaller 70037 of content 0175 (client build 2026-12-17), the 2 Christmas monsters of content 0177 (K268)
        // and Narungard's 23:00 Ayaz Ata 62018 of content 0552 (K331; no name), and the 230 monsters of the dungeon
        // spawners of content 0927 (P11, tools/monster-calibration/dungeon_rows.py; no name), and Death Valley's
        // monument and three portals of content 1032 (K415 (10); no name), and the guard tower 100000 of content 1040
        // (Phase 11 BATCH21-M; no name)
        31 + 72 + 2 + 102 + 38 + 54 + 8 + 1 + 1 + 2 + 1 + 1 + 230 + 4 + 1
    );
    // 0014: 31 NPCs x 7 InitNpcClinet / open values, plus maximum_mana of the 4 ids whose TCP spawn
    // was seen; 0039: 72 NPCs x 8 values, plus maximum_mana of 5 more Dorion NPCs; 0240: 2 NPCs x 8 values;
    // 0542: Ayaz Ata x 8 values; its Snowman and Chestmunch have no name
    assert_eq!(
        one(
            group,
            &format!(
                "SELECT count(*)::text FROM content.npc_stat_value_status WHERE npc_id IN ({seeded})"
            )
        )
        .await,
        // 0330: Ayaz Ata, 8 values
        "826"
    );
    let without_status = one(
        group,
        "SELECT count(*)::text FROM content.npc_stat s, \
         unnest(ARRAY['name', 'npc_type', 'selling_group', 'level', 'title', 'box_drop_type', \
         'maximum_health']) AS c(column_name) WHERE s.name IS NOT NULL AND NOT EXISTS (SELECT 1 FROM \
         content.npc_stat_value_status v WHERE v.npc_id = s.npc_id AND v.column_name = c.column_name \
         AND v.value_basis <> '') AND s.npc_id <> 100000",
    )
    .await;
    assert_eq!(without_status, "0");
    // the_guard_towers_name_is_observed: K420, content 1040.
    assert_eq!(
        one(
            group,
            "SELECT s.name || ' ' || v.value_status FROM content.npc_stat s \
             JOIN content.npc_stat_value_status v ON v.npc_id = s.npc_id AND v.column_name = 'name' \
             WHERE s.npc_id = 100000"
        )
        .await,
        "Tower observed"
    );
    let statuses = texts(
        pool,
        &format!(
            "SELECT value_status || '=' || count(*) FROM content.npc_stat_value_status \
             WHERE npc_id IN ({seeded}) GROUP BY value_status ORDER BY value_status"
        ),
    )
    .await;
    // guessed: the HP of the 22 Dorion NPCs whose open was not captured (K106), the HP and MP of 17
    // Lunaskar, 4 Death Valley and 3 Haddar Lighlands NPCs, all 8 values of the 29 Protean NPCs and
    // of 6 of other levels (npc_init_seed.md 7) and of the two event NPCs (8), and 3 of Ayaz Ata
    assert_eq!(
        statuses,
        [
            format!("guessed={}", 22 + (17 + 4 + 3) * 2 + (29 + 6 + 2) * 8 + 3),
            "observed=457".to_owned()
        ]
    );
    // every placed NPC of every level has its seed row (K187): the 403 of build 2026-12-23 (12-04: 394)
    assert_eq!(
        one(
            group,
            "SELECT count(*) || '/' || count(s.npc_id) FROM content.map_replicated_actor a \
             LEFT JOIN content.npc_stat s ON s.npc_id = a.npc_id AND s.name IS NOT NULL \
             WHERE a.actor_class = 'NPC_C'"
        )
        .await,
        "403/403"
    );
}

// --- mapping vs migration -------------------------------------------------------------------------------

/// The table equals its mapping (columns in order, types, nullability, `Rise: <original>` comments)
/// and map_replicated_actor.md section 3 (primary key, index).
async fn the_table_matches_its_mapping_and_document(group: &ImportedGroup) {
    let text = std::fs::read_to_string(
        common::repository_root().join("docs/data/mapping/map_replicated_actor.toml"),
    )
    .unwrap();
    let mapping = ro_import::mapping::parse_mapping(
        "map_replicated_actor",
        &text,
        &ro_import::extract::ExtractorRegistry::builtin(),
    )
    .unwrap();
    let expected: Vec<String> = mapping
        .columns
        .iter()
        .map(|c| {
            let ro_import::mapping::ValueSource::Key { name, .. } = &c.value else {
                panic!("{}: not a source key", c.target);
            };
            format!(
                "{} {} {} Rise: {name}",
                c.target,
                c.ty.sql_name(),
                !c.nullable
            )
        })
        .collect();
    let stored = texts(
        group.db.pool(),
        "SELECT a.attname || ' ' || format_type(a.atttypid, a.atttypmod) || ' ' || a.attnotnull \
         || ' ' || coalesce(col_description(a.attrelid, a.attnum), '-') FROM pg_attribute a \
         WHERE a.attrelid = 'content.map_replicated_actor'::regclass AND a.attnum > 0 \
         AND NOT a.attisdropped ORDER BY a.attnum",
    )
    .await;
    // vacuum guard: the ten columns of map_replicated_actor.md section 2
    assert_eq!(expected.len(), 10);
    assert_eq!(stored, expected);
    let constraints = texts(
        group.db.pool(),
        "SELECT conname || ' ' || pg_get_constraintdef(oid) FROM pg_constraint \
         WHERE conrelid = 'content.map_replicated_actor'::regclass AND contype <> 'n' ORDER BY conname",
    )
    .await;
    assert_eq!(
        constraints,
        ["map_replicated_actor_pkey PRIMARY KEY (level_path, actor_name)"]
    );
    let indexes = texts(
        group.db.pool(),
        "SELECT indexname FROM pg_indexes WHERE schemaname = 'content' \
         AND tablename = 'map_replicated_actor' ORDER BY indexname",
    )
    .await;
    assert_eq!(
        indexes,
        [
            "map_replicated_actor_level_path_idx",
            "map_replicated_actor_pkey"
        ]
    );
}

/// Phase 4 Task 26 (K197, `map_anvil.md`): the anvils of the level export v6: one, `DorionAnvil_2` of
/// L_Dorion (the name the capture's `ShowAnvilFx` gives), stored in the World Partition cell
/// 98OUC5TDS8UFDI6LFQR0XU8E9 of build 2026-12-23 (K297; build 2026-12-04 had no World Partition level and
/// no cell), and exactly the actors of the export whose class chain holds `Bp_Anvil_C`, so a new subclass
/// the part does not own fails here.
async fn the_anvils_are_the_export_s_and_the_capture_s(group: &ImportedGroup) {
    let rows = texts(
        group.db.pool(),
        "SELECT level_path || ' ' || actor_name || ' ' || location_x || ' ' || location_y || ' ' \
         || location_z || ' ' || coalesce(cell, 'no-cell') FROM content.map_anvil \
         ORDER BY level_path, actor_name",
    )
    .await;
    assert_eq!(
        rows,
        [format!(
            "{DORION} DorionAnvil_2 -89691.74 -3446.0503 -308.03873 98OUC5TDS8UFDI6LFQR0XU8E9"
        )]
    );
    let export = common::repository_root().join(format!(
        "data/builds/{}/data/levels/level-actors.jsonl",
        common::BUILD
    ));
    let mut exported = Vec::new();
    for line in std::fs::read_to_string(export).unwrap().lines() {
        let level: serde_json::Value = serde_json::from_str(line).unwrap();
        let Some(exports) = level["exports"].as_array() else {
            continue;
        };
        let path = level["path"].as_str().unwrap();
        for e in exports {
            let chain = e["classChain"].as_array().unwrap();
            if chain.iter().any(|c| c == "Bp_Anvil_C") {
                exported.push(format!("{path} {}", e["name"].as_str().unwrap()));
            }
        }
    }
    assert_eq!(
        exported,
        ["RiseOnline/Content/Maps/Dorion/L_Dorion.umap DorionAnvil_2"]
    );
}

/// `content.map_anvil` equals its mapping (columns in order, types, nullability, `Rise:` comments)
/// and `map_anvil.md` section 3.
async fn the_anvil_table_matches_its_mapping_and_document(group: &ImportedGroup) {
    let text =
        std::fs::read_to_string(common::repository_root().join("docs/data/mapping/map_anvil.toml"))
            .unwrap();
    let mapping = ro_import::mapping::parse_mapping(
        "map_anvil",
        &text,
        &ro_import::extract::ExtractorRegistry::builtin(),
    )
    .unwrap();
    let expected: Vec<String> = mapping
        .columns
        .iter()
        .map(|c| {
            let ro_import::mapping::ValueSource::Key { name, .. } = &c.value else {
                panic!("{}: not a source key", c.target);
            };
            format!(
                "{} {} {} Rise: {name}",
                c.target,
                c.ty.sql_name(),
                !c.nullable
            )
        })
        .collect();
    let stored = texts(
        group.db.pool(),
        "SELECT a.attname || ' ' || format_type(a.atttypid, a.atttypmod) || ' ' || a.attnotnull \
         || ' ' || coalesce(col_description(a.attrelid, a.attnum), '-') FROM pg_attribute a \
         WHERE a.attrelid = 'content.map_anvil'::regclass AND a.attnum > 0 \
         AND NOT a.attisdropped ORDER BY a.attnum",
    )
    .await;
    // vacuum guard: the six columns of map_anvil.md section 2
    assert_eq!(expected.len(), 6);
    assert_eq!(stored, expected);
    let constraints = texts(
        group.db.pool(),
        "SELECT conname || ' ' || pg_get_constraintdef(oid) FROM pg_constraint \
         WHERE conrelid = 'content.map_anvil'::regclass AND contype <> 'n' ORDER BY conname",
    )
    .await;
    assert_eq!(
        constraints,
        ["map_anvil_pkey PRIMARY KEY (level_path, actor_name)"]
    );
}

async fn a_second_import_of_the_same_build_changes_nothing(group: &ImportedGroup) {
    let (_dir, options) = real_mapping_options(&MAPPINGS);
    let again = run_import(group.db.pool(), &options).await.unwrap();
    assert_eq!(again.tables.len(), MAPPINGS.len());
    for table in &again.tables {
        assert_eq!(
            (table.inserted, table.updated, table.deleted),
            (0, 0, 0),
            "{}",
            table.table
        );
    }
}

#[tokio::test]
async fn read_only_checks_of_the_dorion_seed() {
    let (_dir, options) = real_mapping_options(&MAPPINGS);
    let group = ImportedGroup::import(&options).await;
    check(
        "parity",
        the_table_imports_from_the_real_level_export_with_parity(&group),
    )
    .await;
    check(
        "dorion inventory",
        every_class_the_capture_opens_in_dorion_has_its_rows(&group),
    )
    .await;
    check(
        "world map positions",
        dorion_npcs_stand_on_the_world_map_pois_of_their_id(&group),
    )
    .await;
    check(
        "npc ids and transforms",
        every_npc_id_is_a_template_and_only_npcs_have_one(&group),
    )
    .await;
    check("seed sources", every_seeded_value_has_its_source(&group)).await;
    check(
        "anvils",
        the_anvils_are_the_export_s_and_the_capture_s(&group),
    )
    .await;
    check(
        "anvil mapping vs migration",
        the_anvil_table_matches_its_mapping_and_document(&group),
    )
    .await;
    check(
        "mapping vs migration",
        the_table_matches_its_mapping_and_document(&group),
    )
    .await;
    // last: it writes the import bookkeeping (no content changes)
    check(
        "re-import",
        a_second_import_of_the_same_build_changes_nothing(&group),
    )
    .await;
}
