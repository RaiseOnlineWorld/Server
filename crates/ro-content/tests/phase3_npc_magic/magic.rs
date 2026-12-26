//! Skills, effect rows, charge triggers and skill points.

use super::*;

#[tokio::test]
async fn magic_rows_resolve_their_type_row() {
    let db = empty().await;
    let pool = db.pool();
    // A damage spell of type 3 whose second effect is a type-4 slow.
    magic(
        pool,
        30_000_001,
        &[
            ("first_effect_type", "3"),
            ("second_effect_type", "4"),
            ("mana_cost", "185"),
            ("required_item_id", "379006000"),
            ("skill_page_id", "1095"),
            ("required_skill_points", "30"),
            ("special_type", "101"),
            ("target_type", "7"),
        ],
    )
    .await;
    insert(
        pool,
        "magic_type_3",
        &[
            ("magic_id", "30000001"),
            ("direct_type", "1"),
            ("first_damage", "-500"),
            ("damage_over_time", "-1000"),
            ("radius", "1000"),
            ("duration_seconds", "10"),
        ],
    )
    .await;
    insert(
        pool,
        "magic_type_4",
        &[
            ("magic_id", "30000001"),
            ("buff_type", "40"),
            ("duration_seconds", "5"),
            ("movement_speed_percent", "50"),
            ("radius", "0"),
        ],
    )
    .await;
    exec(
        pool,
        "INSERT INTO content.magic_type_3_server_setting VALUES (30000001, 80, NULL); \
         INSERT INTO content.magic_type_4_server_setting VALUES (30000001, true); \
         INSERT INTO content.magic_server_setting VALUES (30000001, 15, NULL);",
    )
    .await;
    // A weapon skill of type 1.
    magic(pool, 30_156_912, &[("first_effect_type", "1")]).await;
    insert(
        pool,
        "magic_type_1",
        &[
            ("magic_id", "30156912"),
            ("attack_type", "1"),
            ("hit_rate", "100"),
            ("hit", "290"),
            ("hit_against_warriors", "150"),
            ("hit_against_kurians", "160"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let spell = c.magic.get(MagicId(30_000_001)).unwrap();
    let Some(MagicEffect::Vital(vital)) = &spell.first else {
        panic!("{:?}", spell.first)
    };
    assert_eq!(vital.direct_type, 1);
    assert_eq!(vital.first_damage, -500);
    assert_eq!(vital.damage_over_time, -1000);
    assert_eq!(vital.radius_cm, 1000);
    assert_eq!(vital.duration_seconds, 10);
    assert_eq!(vital.setting.player_damage_percent, Some(80));
    assert_eq!(vital.setting.monster_damage_percent, None);
    let Some(MagicEffect::Buff(slow)) = &spell.second else {
        panic!("{:?}", spell.second)
    };
    assert_eq!(slow.buff_type, 40);
    assert_eq!(slow.movement_speed_percent, 50);
    assert_eq!(slow.is_passive_ability, Some(true));
    assert_eq!(spell.base.mana_cost, 185);
    assert_eq!(spell.base.required_item, Some(ItemId(379_006_000)));
    assert_eq!(spell.base.setting.ice_lightning_status_rate, Some(15));
    assert_eq!(spell.base.class, Some(ro_content::PlayerClass::Magician));
    assert_eq!(
        c.skill_tree.points_needed(MagicId(30_000_001)),
        Some((SkillPointCategory::SkillPointCat1, 30))
    );
    let strike = c.magic.get(MagicId(30_156_912)).unwrap();
    let Some(MagicEffect::Melee(melee)) = &strike.first else {
        panic!("{:?}", strike.first)
    };
    assert_eq!(
        (melee.attack_type, melee.hit_rate, melee.hit_percent),
        (1, 100, 290)
    );
    assert_eq!(melee.hit_against.warriors, 150);
    assert_eq!(melee.hit_against.kurians, 160);
    assert_eq!(strike.second, None);
    assert!(!strike.lacks_second_row());
}

#[tokio::test]
async fn magic_units_are_typed_and_cast_time_stays_raw() {
    let db = empty().await;
    let pool = db.pool();
    for (id, range, cast, cooldown) in [
        (1, "0", "0", "4.3"),
        (2, "25", "15", "3600"),
        (3, "10000", "20", "0"),
        (4, "300000", "40", "1.5"),
    ] {
        magic(
            pool,
            id,
            &[
                ("cast_range", range),
                ("cast_time", cast),
                ("cooldown_seconds", cooldown),
                ("success_rate", "47"),
            ],
        )
        .await;
    }
    let c = load_content(pool).await.unwrap();
    let base = |id: i32| &c.magic.get(MagicId(id)).unwrap().base;
    assert_eq!(base(1).cast_range, CastRange::SelfOrWeapon);
    assert_eq!(base(2).cast_range, CastRange::Metres(25.0));
    assert_eq!(base(3).cast_range, CastRange::Any);
    assert_eq!(base(4).cast_range, CastRange::Any);
    assert_eq!(base(1).cast_time, RawCastTime(0.0));
    assert!(base(1).cast_time.is_instant());
    assert_eq!(base(2).cast_time, RawCastTime(15.0));
    assert_eq!(base(1).cooldown, Duration::from_secs_f32(4.3));
    assert_eq!(base(2).cooldown, Duration::from_secs(3600));
    assert_eq!(base(4).cooldown, Duration::from_millis(1500));
    assert_eq!(base(2).success_rate.0, 47);
    assert_eq!(base(1).required_item, None);
}

#[tokio::test]
async fn type4_row_is_found_by_magic_id_alone() {
    // magic.md 4.3: 74 type-3-only lightning spells own a type-4 stun row they do not name.
    let db = empty().await;
    let pool = db.pool();
    magic(pool, 30_000_002, &[("first_effect_type", "3")]).await;
    insert(
        pool,
        "magic_type_3",
        &[("magic_id", "30000002"), ("direct_type", "1")],
    )
    .await;
    insert(
        pool,
        "magic_type_4",
        &[
            ("magic_id", "30000002"),
            ("buff_type", "47"),
            ("duration_seconds", "3"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let def = c.magic.get(MagicId(30_000_002)).unwrap();
    assert!(matches!(def.first, Some(MagicEffect::Vital(_))));
    assert_eq!(def.second, None);
    let stun = c.magic.type4_row_of(MagicId(30_000_002)).unwrap();
    assert_eq!((stun.buff_type, stun.duration_seconds), (47, 3));
    assert!(c.magic.type4_row_of(MagicId(1)).is_none());
}

/// K244 (2), content 0134: the stuns of the dungeon dragon and Thunderbreath have no type-4 row in the build
/// and take their twin's, `Hatred` its type-3 row; a row of their own wins, and without the twin's row there
/// is none.
#[tokio::test]
async fn a_skill_without_its_effect_row_takes_its_twins() {
    let db = empty().await;
    let pool = db.pool();
    const OWN: &str = "29951082";
    for id in [29_951_068, 29_951_075, 29_951_082, 29_951_076] {
        let types = [("first_effect_type", "3"), ("second_effect_type", "4")];
        magic(pool, id, &types).await;
    }
    for (id, seconds) in [("29951068", "3"), ("29951067", "3"), (OWN, "1")] {
        let row = [
            ("magic_id", id),
            ("buff_type", "47"),
            ("duration_seconds", seconds),
        ];
        insert(pool, "magic_type_4", &row).await;
    }
    let c = load_content(pool).await.unwrap();
    let seconds = |id: i32| match &c.magic.get(MagicId(id)).unwrap().second {
        Some(MagicEffect::Buff(row)) => {
            assert_eq!((row.magic_id, row.buff_type), (MagicId(id), 47));
            Some(row.duration_seconds)
        }
        _ => None,
    };
    assert_eq!(seconds(29_951_075), Some(3), "Slam, from 29951068");
    assert_eq!(seconds(29_951_082), Some(1), "its own row");
    assert_eq!(seconds(29_951_076), None, "29951066 is not there");
    drop(c);
    for id in [30_249_182, 30_319_179] {
        magic(pool, id, &[("first_effect_type", "3")]).await;
    }
    let row = [
        ("magic_id", "30319179"),
        ("direct_type", "1"),
        ("first_damage", "-1015"),
    ];
    insert(pool, "magic_type_3", &row).await;
    let c = load_content(pool).await.unwrap();
    let hatred = c.magic.get(MagicId(30_249_182)).unwrap();
    let Some(MagicEffect::Vital(row)) = &hatred.first else {
        panic!("{:?}", hatred.first)
    };
    assert_eq!((row.magic_id.0, row.first_damage), (30_249_182, -1015));
}

/// Content migration 0134 as a database applies it (`ro_db::migrate_all` embeds the same file).
const CONTENT_0134: &str =
    include_str!("../../../../migrations/content/0134_magic_effect_row_copy.sql");

/// A row of `content.magic_server_setting`: skill, status rate, operator flag, success rate.
type SettingRow = (i32, Option<i32>, Option<bool>, Option<i32>);

/// A database whose operator set something for `Thunder Shock` before content 0134 (review of batch 4-C,
/// M-4): the migration runs, keeps the operator's values and adds the chance beside them.
#[tokio::test]
async fn content_0134_keeps_the_rows_of_an_operator() {
    let db = empty().await;
    let pool = db.pool();
    // The tables as they stood before 0134.
    exec(
        pool,
        "DROP TABLE content.magic_effect_row_copy; \
         ALTER TABLE content.magic_server_setting DROP COLUMN success_rate_percent; \
         DELETE FROM content.magic_server_setting; \
         INSERT INTO content.magic_server_setting VALUES (30162008, 15, true), (30000001, 7, NULL);",
    )
    .await;
    exec(pool, CONTENT_0134).await;
    let rows: Vec<SettingRow> = sqlx::query_as(
        "SELECT magic_id, ice_lightning_status_rate, is_operator_skill, success_rate_percent \
         FROM content.magic_server_setting ORDER BY magic_id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            (30_000_001, Some(7), None, None),
            (30_162_008, Some(15), Some(true), Some(5)),
            (30_319_608, None, None, Some(5)),
        ]
    );
    load_content(pool).await.unwrap();
}

/// K244 (1), content 0134: `Thunder Shock` stuns with 5 %, whatever the build holds; another skill keeps the
/// value of the build.
#[tokio::test]
async fn a_chance_of_the_server_stands_in_for_the_imported_one() {
    let db = empty().await;
    let pool = db.pool();
    for id in [30_162_008, 30_319_608, 30_000_001] {
        let columns = [("first_effect_type", "3"), ("success_rate", "100")];
        magic(pool, id, &columns).await;
    }
    let c = load_content(pool).await.unwrap();
    let rate = |id: i32| c.magic.get(MagicId(id)).unwrap().base.success_rate.0;
    assert_eq!(rate(30_162_008), 5);
    assert_eq!(rate(30_319_608), 5);
    assert_eq!(rate(30_000_001), 100);
}

#[tokio::test]
async fn skill_without_its_effect_row_loads_and_is_marked() {
    // magst §2.2 steps a, c: 44 skills lack their first row, 15 their second; type 25 has no table.
    let db = empty().await;
    let pool = db.pool();
    magic(pool, 10, &[("first_effect_type", "1")]).await;
    magic(
        pool,
        11,
        &[("first_effect_type", "3"), ("second_effect_type", "25")],
    )
    .await;
    insert(
        pool,
        "magic_type_3",
        &[("magic_id", "11"), ("direct_type", "1")],
    )
    .await;
    magic(pool, 12, &[]).await;
    let c = load_content(pool).await.unwrap();
    assert!(c.magic.get(MagicId(10)).unwrap().lacks_first_row());
    assert!(c.magic.get(MagicId(11)).unwrap().lacks_second_row());
    assert!(
        !c.magic.get(MagicId(12)).unwrap().lacks_first_row(),
        "type 0 names nothing"
    );
    let missing = c.magic.missing_effect_rows();
    assert_eq!(missing.len(), 2);
    assert_eq!(
        (missing[0].magic_id, missing[0].slot, missing[0].type_number),
        (MagicId(10), EffectSlot::First, 1)
    );
    assert_eq!(
        (missing[1].magic_id, missing[1].slot, missing[1].type_number),
        (MagicId(11), EffectSlot::Second, 25)
    );
}

#[tokio::test]
async fn magic_triggers_and_skill_pages_load() {
    let db = empty().await;
    let pool = db.pool();
    magic(pool, 30_000_010, &[]).await;
    magic(pool, 30_000_011, &[]).await;
    exec(
        pool,
        "INSERT INTO content.magic_trigger VALUES (30000010, 1, 5, 2.0, 1, 2, 3000, 4, 30000011, 15.0); \
         INSERT INTO content.skill_tree_page VALUES (1095, 1, 'Heal'); \
         INSERT INTO content.skill_tree_page_skill VALUES (1095, 0, 30000011), (1095, 1, 30000010);",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let t = c.magic_triggers.get(MagicTriggerId(30_000_010)).unwrap();
    assert_eq!(t.required_charge_count, 5);
    assert_eq!(t.charge_cooldown, Duration::from_secs(2));
    assert!(t.resets_on_death);
    assert_eq!(t.trigger_success_rate, 3000);
    assert_eq!(t.executed_magic, Some(MagicId(30_000_011)));
    assert_eq!(t.charge_lifetime, Duration::from_secs(15));
    assert_eq!(
        c.skill_tree.page(1095),
        [MagicId(30_000_011), MagicId(30_000_010)]
    );
    assert!(c.skill_tree.page(1).is_empty());
}

/// A set's proc that names a pool casts one of its skills, drawn by the shares in the stored order
/// (`docs/phase-9/re-p7-t38-followup2-trigger-pools.md`).
#[tokio::test]
async fn trigger_pools_load_in_position_order() {
    let db = empty().await;
    let pool = db.pool();
    exec(
        pool,
        "INSERT INTO content.trigger_skill_pool VALUES (4, 'Pool 4'); \
         INSERT INTO content.trigger_skill_pool_skill VALUES (4, 1, 30028726, 5000), (4, 0, 30028714, 5000);",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.counts().trigger_pools, 1);
    let pools = &c.trigger_pools;
    assert_eq!(pools.total(ro_content::TriggerPoolId(4)), Some(10_000));
    assert_eq!(
        [5_000, 5_001].map(|roll| pools.pick(ro_content::TriggerPoolId(4), roll)),
        [Some(MagicId(30_028_714)), Some(MagicId(30_028_726))]
    );
}

#[tokio::test]
async fn a_negative_pool_share_stops_the_boot() {
    let db = empty().await;
    let pool = db.pool();
    exec(
        pool,
        "INSERT INTO content.trigger_skill_pool VALUES (4, 'Pool 4'); \
         INSERT INTO content.trigger_skill_pool_skill VALUES (4, 0, 30028714, -1);",
    )
    .await;
    let err = load_content(pool).await.unwrap_err();
    assert!(
        matches!(
            err,
            ContentError::InvalidValue {
                table: "trigger_skill_pool_skill",
                column: "trigger_rate",
                ..
            }
        ),
        "{err}"
    );
}

#[tokio::test]
async fn skill_points_beyond_their_type_stop_the_boot() {
    // A class skill whose required points do not fit the points counter must not read as "needs no
    // points" (review m-3).
    let db = empty().await;
    let pool = db.pool();
    magic(
        pool,
        30_000_020,
        &[
            ("skill_page_id", "1095"),
            ("required_skill_points", "70000"),
        ],
    )
    .await;
    let err = load_content(pool).await.unwrap_err();
    assert!(
        matches!(
            err,
            ContentError::InvalidValue {
                table: "magic",
                column: "required_skill_points",
                ..
            }
        ),
        "{err}"
    );
}

#[tokio::test]
async fn an_ai_row_with_a_missing_or_impossible_value_stops_the_boot() {
    // A NULL in a distance trigger, or a negative setting distance, is a refusal, never a default
    // (review m-2).
    let db = empty().await;
    let pool = db.pool();
    template(pool, 40021, &[]).await;
    ai_rows(
        pool,
        40021,
        &BEAST,
        &[(IDLE, WITHIN, 0, "'Player'", 5, "NULL", "3", "NULL")],
    )
    .await;
    let err = load_content(pool).await.unwrap_err();
    assert!(
        matches!(
            err,
            ContentError::InvalidValue {
                table: "npc_ai_trigger",
                column: "distance",
                ..
            }
        ),
        "{err}"
    );
    drop(db);
    let db = empty().await;
    let pool = db.pool();
    template(pool, 40021, &[]).await;
    let mut negative = BEAST.to_vec();
    negative.push(("flee_distance", "-1"));
    negative.retain(|(c, v)| *c != "flee_distance" || *v == "-1");
    ai_rows(pool, 40021, &negative, &[]).await;
    let err = load_content(pool).await.unwrap_err();
    assert!(
        matches!(
            err,
            ContentError::InvalidValue {
                table: "npc_ai_setting",
                column: "flee_distance",
                ..
            }
        ),
        "{err}"
    );
}
