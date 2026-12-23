//! AI profiles and the monster lines of the spawn report.

use super::*;

#[tokio::test]
async fn ai_profile_flattens_the_configs_of_a_template() {
    let db = empty().await;
    let pool = db.pool();
    template(
        pool,
        40021,
        &[
            ("melee_skill_wait_delay_minimum", "1"),
            ("melee_skill_wait_delay_maximum", "20"),
            ("range_skill_delay_minimum", "2"),
            ("range_skill_delay_maximum", "30"),
        ],
    )
    .await;
    ai_rows(
        pool,
        40021,
        &BEAST,
        &[
            (IDLE, WITHIN, 0, "'Player'", 5, "500", "3", "NULL"),
            (IDLE, MESSAGE, 0, "NULL", 5, "NULL", "NULL", "3"),
            (MELEE, BEYOND, 0, "'Player'", 0, "5000", "0", "NULL"),
            (RANGED, BEYOND, 0, "'Player'", 0, "4800", "0", "NULL"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let p: &AiProfile = c.ai.get(NpcId(40021)).unwrap();
    let aggro = p.aggro.as_ref().unwrap();
    assert_eq!(aggro.distance_cm, 500.0);
    assert_eq!(aggro.actor_tag, "Player");
    assert_eq!(aggro.scan_type, EnumScanType::Dusman);
    assert_eq!(aggro.to, EnumBehaviorType::AttackMelee);
    assert_eq!(p.on_damage, DamageReaction::Attack);
    let give_up = p.give_up.unwrap();
    assert_eq!(
        (give_up.distance_cm, give_up.to),
        (5000.0, EnumBehaviorType::Idle)
    );
    assert_eq!(p.ranged_give_up.unwrap().distance_cm, 4800.0);
    assert!(!p.switches_to_ranged());
    assert_eq!(p.melee_distance_cm, 500.0);
    assert_eq!(p.ranged_distance_cm, 1000.0);
    assert_eq!(p.flee_distance_cm, 1000.0);
    assert_eq!(p.leash_cm, Some(7000));
    assert_eq!(p.wander.kind, EnumIdleType::RandomLocation);
    assert_eq!(p.wander.radius_cm, 1500.0);
    assert_eq!(p.group.kind, TagTrigerGroup::NoGroup);
    assert_eq!(p.group.radius_cm, 2000.0);
    assert_eq!(p.consideration_radius_cm, 3500.0);
    assert_eq!(p.speeds.idle, Some(RawAiSpeed(300.0)));
    assert_eq!(p.speeds.attack_melee, Some(RawAiSpeed(700.0)));
    assert_eq!(p.speeds.flee, Some(RawAiSpeed(650.0)));
    assert!(p.turns.is_empty());
    assert_eq!(c.counts().ai_profiles, 1);
}

#[tokio::test]
async fn ai_profile_reads_aggro_from_the_idle_trigger_not_from_agree_modes() {
    // npcst §2 clarification: the agree modes are scripted boss turns, not the aggression switch.
    let db = empty().await;
    let pool = db.pool();
    template(pool, 20116, &[]).await;
    template(pool, 20117, &[]).await;
    ai_rows(
        pool,
        20116,
        &BEAST,
        &[
            // The empty trigger back to Idle of 9 rows is no aggro.
            (IDLE, WITHIN, 0, "'None'", 0, "0", "0", "NULL"),
            (MELEE, BEYOND, 0, "'Player'", 0, "5000", "0", "NULL"),
        ],
    )
    .await;
    // AgreeTringerInfo 2 = HPTringer, AIAgreeModeAtack 1 = CenterRegionSkill (by value).
    insert(
        pool,
        "npc_agree_mode",
        &[
            ("row_name", "'20116'"),
            ("npc_id", "20116"),
            ("turn_index", "0"),
            ("mode_index", "0"),
            ("trigger_info", "2"),
            ("mode", "1"),
            ("magic_id", "0"),
            ("maximum_trigger_count", "1"),
            ("health_threshold", "0.5"),
        ],
    )
    .await;
    insert(
        pool,
        "npc_agree_spawn",
        &[
            ("row_name", "'20116'"),
            ("npc_id", "20116"),
            ("turn_index", "0"),
            ("mode_index", "0"),
            ("spawn_index", "0"),
            ("spawn_npc_id", "20117"),
            ("spawn_monster_count", "3"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let p = c.ai.get(NpcId(20116)).unwrap();
    assert_eq!(
        p.aggro, None,
        "passive: no Idle trigger to an attack behaviour"
    );
    assert_eq!(p.turns.len(), 1);
    assert_eq!(p.turns[0].maximum_trigger_count, 1);
    assert_eq!(p.turns[0].magic, None);
    assert_eq!(p.turns[0].spawns.len(), 1);
    assert_eq!(p.turns[0].spawns[0].npc, NpcId(20117));
    assert_eq!(p.turns[0].spawns[0].count, 3);
}

/// Phase 4 Task 38c: every number column of a turn reaches the cast it belongs to.
#[tokio::test]
async fn a_turn_that_casts_reads_its_columns() {
    let db = empty().await;
    let pool = db.pool();
    template(pool, 20105, &[]).await;
    ai_rows(pool, 20105, &BEAST, &[]).await;
    // HPTringer and RandomRegionSkill, by value (Bloodspiller's second row with a reach added).
    insert(
        pool,
        "npc_agree_mode",
        &[
            ("row_name", "'20105'"),
            ("npc_id", "20105"),
            ("turn_index", "2"),
            ("mode_index", "1"),
            ("trigger_info", "2"),
            ("mode", "2"),
            ("magic_id", "29951146"),
            ("maximum_trigger_count", "100"),
            ("health_threshold", "0.5"),
            ("minimum_health_threshold", "0.25"),
            ("health_trigger_minimum_wait_seconds", "20"),
            ("health_trigger_maximum_wait_seconds", "50"),
            ("range_agree_distance", "2500"),
            ("region_skill_count", "7"),
            ("trigger_radius", "3000"),
            ("trigger_animation_path", "'/Game/M.M'"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let p = c.ai.get(NpcId(20105)).unwrap();
    assert_eq!(p.casts.len(), 1);
    let cast = p.casts[0];
    assert_eq!(
        (cast.stage, cast.mode_index, cast.magic.0),
        (2, 1, 29_951_146)
    );
    assert_eq!(
        cast.aim,
        ro_content::TurnAim::RandomAreas {
            count: 7,
            within_cm: 3000
        }
    );
    assert_eq!((cast.wait_min.as_secs(), cast.wait_max.as_secs()), (20, 50));
    assert_eq!(p.animation_of(&cast).as_deref(), Some("/Game/M.M"));
    assert!(!cast.marked);
    let window = cast.window.unwrap();
    assert_eq!((window.low, window.high), (0.25, 0.5));
    assert_eq!((cast.max_count, cast.reach_cm), (100, Some(2500.0)));
    let one = |column: &'static str, value: &'static str| async move {
        exec(
            pool,
            &format!("UPDATE content.npc_agree_mode SET {column} = {value}"),
        )
        .await;
        let c = load_content(pool).await.unwrap();
        c.ai.get(NpcId(20105)).unwrap().turns[0].cast()
    };
    use ro_content::HeldTurn;
    let plain = one("health_trigger_wait_seconds", "40").await.unwrap();
    assert_eq!(plain, cast, "not read");
    assert!(
        one("trigger_niagara_path", "'/Game/A.A'")
            .await
            .unwrap()
            .marked
    );
    assert_eq!(
        one("is_debuff_agree_mode", "true").await,
        Err(HeldTurn::DebuffMode)
    );
}

#[tokio::test]
async fn ai_profile_carries_the_flee_reaction() {
    // The Chicken 55006: passive, flees when hit (npcst §1.3).
    let db = empty().await;
    let pool = db.pool();
    template(pool, 55006, &[]).await;
    ai_rows(
        pool,
        55006,
        &BEAST,
        &[(IDLE, MESSAGE, 0, "NULL", 2, "NULL", "NULL", "3")],
    )
    .await;
    template(pool, 55007, &[]).await;
    ai_rows(
        pool,
        55007,
        &BEAST,
        &[(IDLE, MESSAGE, 0, "NULL", 0, "NULL", "NULL", "3")],
    )
    .await;
    template(pool, 55008, &[]).await;
    ai_rows(pool, 55008, &BEAST, &[]).await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(
        c.ai.get(NpcId(55006)).unwrap().on_damage,
        DamageReaction::Flee
    );
    assert_eq!(c.ai.get(NpcId(55006)).unwrap().aggro, None);
    assert_eq!(
        c.ai.get(NpcId(55007)).unwrap().on_damage,
        DamageReaction::None
    );
    assert_eq!(
        c.ai.get(NpcId(55008)).unwrap().on_damage,
        DamageReaction::None
    );
}

#[tokio::test]
async fn ai_profile_keeps_open_units_raw() {
    let db = empty().await;
    let pool = db.pool();
    template(
        pool,
        52009,
        &[
            ("melee_skill_wait_delay_minimum", "1"),
            ("melee_skill_wait_delay_maximum", "20"),
            ("range_skill_delay_minimum", "1.5"),
            ("range_skill_delay_maximum", "25"),
        ],
    )
    .await;
    ai_rows(pool, 52009, &BEAST, &[]).await;
    let c = load_content(pool).await.unwrap();
    let p = c.ai.get(NpcId(52009)).unwrap();
    assert_eq!(p.wander.delay, RawAiDelay(5.0));
    assert_eq!(p.speeds.attack_ranged, Some(RawAiSpeed(600.0)));
    let wait = p.skill_wait.unwrap();
    assert_eq!(wait.melee_min, RawAiDelay(1.0));
    assert_eq!(wait.melee_max, RawAiDelay(20.0));
    assert_eq!(wait.ranged_min, RawAiDelay(1.5));
    assert_eq!(wait.ranged_max, RawAiDelay(25.0));
}

#[tokio::test]
async fn ai_profile_carries_the_melee_attack_montage_count() {
    // G-P3-70: the s2c 0x26 index of a basic swing is drawn below the length of the AttackMelee
    // configuration's montage list (`npc_ai_behavior.animation_count`); the lists of the other
    // configurations do not count.
    let db = empty().await;
    let pool = db.pool();
    for npc in [52009, 55006] {
        template(pool, npc, &[]).await;
        ai_rows(pool, npc, &BEAST, &[]).await;
    }
    exec(
        pool,
        &format!(
            "UPDATE content.npc_ai_behavior SET animation_count = CASE behavior_configuration \
             WHEN '{MELEE}' THEN 3 WHEN '{RANGED}' THEN 1 ELSE 2 END WHERE npc_id = 52009; \
             UPDATE content.npc_ai_behavior SET animation_count = 1 WHERE npc_id = 55006 \
             AND behavior_configuration IN ('{RANGED}', '{IDLE}');"
        ),
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(
        c.ai.get(NpcId(52009)).unwrap().melee_attack_montage_count,
        3
    );
    // A town NPC or a ranged-only monster: no melee montage at all.
    assert_eq!(
        c.ai.get(NpcId(55006)).unwrap().melee_attack_montage_count,
        0
    );
}

#[tokio::test]
async fn a_melee_montage_count_outside_a_byte_stops_the_boot() {
    // A negative length (or one above 255) is no montage list: a refusal, never a default. (-1 is
    // content 0038's placeholder, refused with its own message below.)
    for count in [-2, 256] {
        let db = empty().await;
        let pool = db.pool();
        template(pool, 52009, &[]).await;
        ai_rows(pool, 52009, &BEAST, &[]).await;
        exec(
            pool,
            &format!(
                "UPDATE content.npc_ai_behavior SET animation_count = {count} \
                 WHERE npc_id = 52009 AND behavior_configuration = '{MELEE}'"
            ),
        )
        .await;
        let err = load_content(pool).await.unwrap_err();
        assert!(
            matches!(
                err,
                ContentError::InvalidValue {
                    table: "npc_ai_behavior",
                    column: "animation_count",
                    ..
                }
            ),
            "{count}: {err}"
        );
    }
}

/// Content migration 0038 as a database applies it (`ro_db::migrate_all` embeds the same file).
const CONTENT_0038: &str =
    include_str!("../../../../migrations/content/0038_npc_ai_behavior_animation_count.sql");

#[tokio::test]
async fn a_database_imported_before_content_0038_stops_the_boot_until_it_is_imported_again() {
    // Content 0038 adds `npc_ai_behavior.animation_count` to a table that an earlier import may have
    // filled. Those rows must not read as an empty montage list (0 = no s2c 0x26, G-P3-70, without a
    // word): they take the placeholder -1, and the loader refuses the boot and names the re-import.
    let db = empty().await;
    let pool = db.pool();
    template(pool, 52009, &[]).await;
    // The table as it stood before 0038, filled by an import of that time.
    exec(
        pool,
        "ALTER TABLE content.npc_ai_behavior DROP COLUMN animation_count",
    )
    .await;
    ai_rows(pool, 52009, &BEAST, &[]).await;
    exec(pool, CONTENT_0038).await;
    let counts: Vec<i16> = sqlx::query_scalar(
        "SELECT animation_count FROM content.npc_ai_behavior WHERE npc_id = 52009 \
         ORDER BY behavior_configuration",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    // vacuum guard: the ten configurations of the row were there before the migration
    assert_eq!(counts, vec![-1; 10]);
    // The default is dropped again: an import always names the column.
    let default: Option<String> = sqlx::query_scalar(
        "SELECT column_default::text FROM information_schema.columns \
         WHERE table_schema = 'content' AND table_name = 'npc_ai_behavior' \
         AND column_name = 'animation_count'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(default, None);
    let err = load_content(pool).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "content.npc_ai_behavior.animation_count: row 52009 was imported before content \
         migration 0038 added the column; import the content again"
    );
}

#[tokio::test]
async fn a_profile_without_an_attack_melee_configuration_stops_the_boot() {
    // Every MonsterInfoDb row has the AttackMelee configuration (1104 of 1104, group 14f check
    // "montage counts"). A row without it has no montage list to bound the s2c 0x26 index: a
    // refusal, never a default of 0.
    let db = empty().await;
    let pool = db.pool();
    template(pool, 52009, &[]).await;
    ai_rows(pool, 52009, &BEAST, &[]).await;
    exec(
        pool,
        &format!(
            "DELETE FROM content.npc_ai_behavior \
             WHERE npc_id = 52009 AND behavior_configuration = '{MELEE}'"
        ),
    )
    .await;
    let err = load_content(pool).await.unwrap_err();
    assert!(
        matches!(
            err,
            ContentError::InvalidValue {
                table: "npc_ai_behavior",
                column: "behavior_configuration",
                ..
            }
        ),
        "{err}"
    );
    assert_eq!(
        err.to_string(),
        "content.npc_ai_behavior.behavior_configuration: invalid value \
         \"52009: no AttackSetting.Melee.AttackMeleeBehaviorConfig row\""
    );
}

#[tokio::test]
async fn spawnable_report_lists_flee_turn_family_ranged_boss_and_box_life_rows() {
    let db = empty().await;
    let pool = db.pool();
    group(pool, LEVEL_GROUP, true, true).await;
    point(pool, "Slot", LEVEL_GROUP, "BP_SpawnerSlot_C", &[]).await;
    point(pool, "Boss", LEVEL_GROUP, "bossSpawner_C", &[]).await;
    for (number, npc) in (0_i16..).zip([1, 2, 3, 4, 5, 6, 7]) {
        template(
            pool,
            npc,
            &[("box_life", if npc == 6 { "180" } else { "0" })],
        )
        .await;
        combat_ready(pool, npc).await;
        entry(pool, "Slot", number, npc, Some((20.0, 0.0, 60.0))).await;
    }
    template(pool, 20116, &[]).await;
    combat_ready(pool, 20116).await;
    entry(pool, "Boss", 0, 20116, Some((18000.0, 21600.0, 60.0))).await;
    // 1 flees, 2 has a turn, 3 is a Family row, 4 switches to AttackRanged, 5 aggros beyond its
    // give-up distance, 6 has a box life, 7 has no profile.
    ai_rows(
        pool,
        1,
        &BEAST,
        &[(IDLE, MESSAGE, 0, "NULL", 2, "NULL", "NULL", "3")],
    )
    .await;
    ai_rows(pool, 2, &BEAST, &[]).await;
    insert(
        pool,
        "npc_agree_mode",
        &[
            ("row_name", "'2'"),
            ("npc_id", "2"),
            ("trigger_info", "2"),
            ("mode", "1"),
        ],
    )
    .await;
    let mut family = BEAST.to_vec();
    family.push(("idle_group_type", "1"));
    ai_rows(pool, 3, &family, &[]).await;
    ai_rows(
        pool,
        4,
        &BEAST,
        &[(MELEE, BEYOND, 0, "'Player'", 6, "1100", "0", "NULL")],
    )
    .await;
    ai_rows(
        pool,
        5,
        &BEAST,
        &[
            (IDLE, WITHIN, 0, "'PawnAtack'", 5, "10000", "3", "NULL"),
            (MELEE, BEYOND, 0, "'Player'", 0, "5000", "0", "NULL"),
        ],
    )
    .await;
    ai_rows(pool, 6, &BEAST, &[]).await;
    ai_rows(pool, 20116, &BEAST, &[]).await;
    let c = load_content(pool).await.unwrap();
    let report = c.spawnable_report();
    let level = report.level(DORION).unwrap();
    let m = &level.monsters;
    assert_eq!(m.monsters.len(), 8);
    assert_eq!(m.flee, [NpcId(1)]);
    assert_eq!(m.turns, [NpcId(2)]);
    assert_eq!(m.family, [NpcId(3)]);
    assert_eq!(m.ranged_switch, [NpcId(4)]);
    assert_eq!(m.aggro_beyond_give_up, [NpcId(5)]);
    assert_eq!(m.box_life, [NpcId(6)]);
    assert_eq!(m.without_profile, [NpcId(7)]);
    assert!(level.lines.iter().any(|l| matches!(
        l,
        SpawnReportLine::BossPoint { point, spawnable: true, .. } if point.slot_object_name == "Boss"
    )));
}
