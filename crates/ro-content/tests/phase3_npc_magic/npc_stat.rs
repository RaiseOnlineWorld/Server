//! NPC stats (`content.npc_stat` and its statuses).

use ro_protocol::enums::EQuestTaskUpValueTypes;

use super::*;

#[tokio::test]
async fn npc_stat_values_carry_their_status() {
    let db = empty().await;
    let pool = db.pool();
    npc_stat(
        pool,
        40021,
        &[
            ("level", "12", "observed"),
            ("maximum_health", "1500", "observed"),
            ("maximum_mana", "300", "guessed"),
            ("damage", "55", "verified"),
            ("defense", "30", "guessed"),
            ("hit_rate", "120", "guessed"),
            ("evade_rate", "80", "guessed"),
            ("fire_resistance", "5", "guessed"),
            ("dagger_resistance", "7", "guessed"),
            ("magic_1_id", "30156912", "guessed"),
            ("attack_delay", "1.5", "guessed"),
            ("experience", "33.5", "observed"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let s = c.npc_stats.get(NpcId(40021)).unwrap();
    assert_eq!(s.level.unwrap().value, 12);
    assert_eq!(s.level.unwrap().status, ValueStatus::Observed);
    assert_eq!(s.maximum_mana.unwrap().status, ValueStatus::Guessed);
    assert_eq!(s.damage.unwrap().status, ValueStatus::Verified);
    assert_eq!(s.hit_rate.unwrap().value, 120.0);
    assert_eq!(s.evade_rate.unwrap().value, 80.0);
    assert_eq!(s.resistances.fire.unwrap().value, 5);
    assert_eq!(s.weapon_resistances.dagger.unwrap().value, 7);
    assert_eq!(s.magic[0].unwrap().value, MagicId(30_156_912));
    assert_eq!(s.magic[1], None);
    assert_eq!(s.attack_delay.unwrap().value.0, 1.5);
    assert_eq!(s.experience.unwrap().value, 33.5);
    assert_eq!(s.attack, None, "NULL stays None");
    assert!(s.is_combat_ready());
    // The 31 Dorion NPC seeds of content migration 0014, the 72 town NPC seeds of 0039, the 2 event NPCs of
    // 0240, the 8 Sevenfold monsters of 0304, Balrog of 0311, Ayaz Ata of 0330, Narungard's Ayaz Ata 62018 of 0552
    // (K331), the 230 dungeon monsters of 0927 (P11, tools/monster-calibration/dungeon_rows.py), Death Valley's
    // monument and three portals of 1032 (K415 (10)), the guard tower 100000 of 1040 (BATCH21-M) and this row (`empty` removes the monster rows of its lists,
    // Hexcaller of 0175 and the Christmas monsters of 0177 among them).
    assert_eq!(
        c.counts().npc_stats,
        31 + 72 + 2 + 8 + 1 + 1 + 1 + 230 + 4 + 1 + 1
    );
    drop(db);

    // A value without its status row stops the boot: a missing guessed row must never read as
    // observed (R-PROTO-10).
    let db = empty().await;
    let pool = db.pool();
    npc_stat(pool, 40021, &[("level", "12", "observed")]).await;
    exec(
        pool,
        "UPDATE content.npc_stat SET damage = 55 WHERE npc_id = 40021",
    )
    .await;
    let err = load_content(pool).await.unwrap_err();
    assert!(
        matches!(
            err,
            ContentError::InvalidValue {
                table: "npc_stat_value_status",
                ..
            }
        ),
        "{err}"
    );
    assert!(err.to_string().contains("damage"), "{err}");
}

#[tokio::test]
async fn unresolved_npc_columns_are_not_loaded() {
    // The guessed-meaning columns carry values without any status row; the load does not read them,
    // so it neither asks for their status nor exposes them. The destructuring names every field: a
    // new field fails to compile until this test says why it may be loaded.
    let db = empty().await;
    let pool = db.pool();
    npc_stat(pool, 7, &[("level", "3", "guessed")]).await;
    exec(
        pool,
        "UPDATE content.npc_stat SET picture_id = 9, size = 1.5, npc_group = 2, act_type = 4, \
         bulk = 0.7, direct_attack = 1, magic_attack = 2, group_special = 3, summoned = 1, \
         weapon_1 = 110010041, weapon_2 = 110010042, stand_time = 3 \
         WHERE npc_id = 7",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let NpcStat {
        npc_id,
        name: _,
        npc_type: _,
        family_type: _,
        rank: _,
        title: _,
        selling_group: _,
        level,
        experience: _,
        loyalty: _,
        maximum_health: _,
        maximum_mana: _,
        attack: _,
        defense: _,
        hit_rate: _,
        evade_rate: _,
        damage: _,
        attack_delay: _,
        speeds: _,
        magic: _,
        resistances: _,
        weapon_resistances: _,
        search_range_cm: _,
        attack_range_cm: _,
        tracing_range_cm: _,
        money: _,
        box_mode: _,
        maximum_gold_drop_level: _,
        maximum_experience_drop_level: _,
        action_point: _,
        box_drop_type: _,
        // Resolved by the server's kill body (`docs/phase-5/re-quests.md` Q4), Phase 5 Task 2.
        quest_task_up_type,
    } = c.npc_stats.get(NpcId(7)).unwrap().clone();
    assert_eq!(npc_id, NpcId(7));
    assert_eq!(level.unwrap().value, 3);
    assert_eq!(quest_task_up_type, None);
}

/// Phase 5 Task 2: whom a kill counts for. No row of the build has a value; NULL is the default.
#[tokio::test]
async fn the_task_up_type_loads_and_a_number_outside_its_enum_is_refused() {
    let db = empty().await;
    let pool = db.pool();
    npc_stat(pool, 7, &[("quest_task_up_type", "1", "guessed")]).await;
    npc_stat(pool, 8, &[("level", "3", "guessed")]).await;
    let c = load_content(pool).await.unwrap();
    let up = |npc: i32| c.npc_stats.get(NpcId(npc)).unwrap().quest_task_up();
    assert_eq!(up(7), EQuestTaskUpValueTypes::EveryDamagedUser);
    assert_eq!(up(8), EQuestTaskUpValueTypes::DefaultTaskUp);

    exec(
        pool,
        "UPDATE content.npc_stat SET quest_task_up_type = 5 WHERE npc_id = 7",
    )
    .await;
    let err = load_content(pool).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "content.npc_stat.quest_task_up_type: invalid value 5"
    );
}

#[tokio::test]
async fn monster_attack_term_is_the_damage_column() {
    // fpl §9.2 (InitMonsterInfo): m_sDamage → m_sTotalHit; m_sAttack is not copied.
    let db = empty().await;
    let pool = db.pool();
    npc_stat(
        pool,
        52009,
        &[
            ("level", "9", "guessed"),
            ("maximum_health", "400", "guessed"),
            ("attack", "999", "guessed"),
            ("damage", "37", "guessed"),
            ("defense", "12", "guessed"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let s = c.npc_stats.get(NpcId(52009)).unwrap();
    assert_eq!(s.attack_term().unwrap().value, 37);
    assert_eq!(s.attack.unwrap().value, 999, "loaded, read by no formula");
}

#[tokio::test]
async fn box_mode_title_family_and_level_columns_load() {
    let db = empty().await;
    let pool = db.pool();
    for (npc, item, title, family, gold_level, exp_level) in [
        (1, "-1", "0", "180", "0", "56"),
        (2, "0", "3", "11", "30", "-1"),
        (3, "5", "7", "252", "85", "0"),
    ] {
        npc_stat(
            pool,
            npc,
            &[
                ("item", item, "verified"),
                ("title", title, "verified"),
                ("family_type", family, "verified"),
                ("maximum_gold_drop_level", gold_level, "guessed"),
                ("maximum_experience_drop_level", exp_level, "guessed"),
            ],
        )
        .await;
    }
    let c = load_content(pool).await.unwrap();
    let get = |n: i32| c.npc_stats.get(NpcId(n)).unwrap();
    assert_eq!(get(1).box_mode.unwrap().value, BoxMode::NoDrops);
    assert_eq!(get(2).box_mode.unwrap().value, BoxMode::Shared);
    assert_eq!(get(3).box_mode.unwrap().value, BoxMode::PerPlayer);
    assert_eq!(get(2).title.unwrap().value, 3);
    assert_eq!(get(1).family_type.unwrap().value, 180);
    assert_eq!(
        get(1).maximum_gold_drop_level.unwrap().value,
        DropLevelLimit::Unlimited
    );
    assert_eq!(
        get(1).maximum_experience_drop_level.unwrap().value,
        DropLevelLimit::UpTo(56)
    );
    assert_eq!(
        get(2).maximum_experience_drop_level.unwrap().value,
        DropLevelLimit::Unlimited
    );
    assert_eq!(
        get(3).maximum_gold_drop_level.unwrap().value,
        DropLevelLimit::UpTo(85)
    );
}

#[tokio::test]
async fn money_is_truncated_toward_zero() {
    // InitMonsterInfo: +0xF28 ← trunc_i32(m_iMoney) (fpl §9.2, verified for money).
    let db = empty().await;
    let pool = db.pool();
    for (npc, money) in [(1, "12.9"), (2, "0.99"), (3, "250")] {
        npc_stat(pool, npc, &[("money", money, "guessed")]).await;
    }
    let c = load_content(pool).await.unwrap();
    let amount = |n: i32| c.npc_stats.get(NpcId(n)).unwrap().money_amount();
    assert_eq!(amount(1), Some(12));
    assert_eq!(amount(2), Some(0));
    assert_eq!(amount(3), Some(250));
    assert_eq!(
        c.npc_stats.get(NpcId(1)).unwrap().money.unwrap().value,
        12.9
    );
}
