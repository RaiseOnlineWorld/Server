//! Class reduce, bonus limits and the area skill rule.

use super::*;

#[tokio::test]
async fn class_reduce_shield_rate_loads() {
    let db = empty().await;
    let pool = db.pool();
    exec(
        pool,
        "INSERT INTO content.class_reduce VALUES (0, 'Warrior', 100), (1, 'Rogue', 50), \
         (2, 'Mage', 100), (3, 'Priest', 100)",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(
        c.class_reduce
            .shield_defense_rate_percent(CharacterClass::Rogue),
        Some(50)
    );
    assert_eq!(
        c.class_reduce
            .shield_defense_rate_percent(CharacterClass::Priest),
        Some(100)
    );
    assert_eq!(c.counts().class_reduce, 4);
}

#[tokio::test]
async fn bonus_limits_load() {
    let db = empty().await;
    let pool = db.pool();
    exec(
        pool,
        "INSERT INTO content.bonus_max_limit VALUES (55, 'Weapon kind', 30), (56, 'Resistance', 200)",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.bonus_limits.limit(55), Some(30));
    assert_eq!(c.bonus_limits.limit(56), Some(200));
    assert_eq!(c.bonus_limits.limit(57), None);
}

#[tokio::test]
async fn area_skill_rule_loads_with_its_region() {
    // map_region_skill_rule.md §6: the Castle Defence War area blocks four Rogue and four Mage skills.
    let db = empty().await;
    let pool = db.pool();
    const CDW: &str = "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar";
    for id in [30_326_358, 30_325_374, 30_320_522] {
        magic(pool, id, &[]).await;
    }
    insert(
        pool,
        "map_region",
        &[
            ("level_path", &format!("'{CDW}'")),
            ("actor_name", "'BP_SpecialSkillArea_C_1'"),
            ("actor_class", "'BP_SpecialSkillArea_C'"),
            ("location_x", "-21170"),
            ("location_y", "17530"),
            ("location_z", "2120"),
            ("scale_x", "500"),
            ("scale_y", "517.42706"),
            ("scale_z", "100"),
        ],
    )
    .await;
    for (index, x) in [(0, "0"), (1, "100")] {
        insert(
            pool,
            "map_region_point",
            &[
                ("level_path", &format!("'{CDW}'")),
                ("actor_name", "'BP_SpecialSkillArea_C_1'"),
                ("curve", "'Position'"),
                ("point_index", index.to_string().as_str()),
                ("value_x", x),
            ],
        )
        .await;
    }
    exec(
        pool,
        &format!(
            "INSERT INTO content.map_region_skill_rule VALUES \
             ('{CDW}', 'BP_SpecialSkillArea_C_1', 'BlockedSkillList', 'RogueSkillList', 0, 30326358), \
             ('{CDW}', 'BP_SpecialSkillArea_C_1', 'BlockedSkillList', 'RogueSkillList', 1, 30325374), \
             ('{CDW}', 'BP_SpecialSkillArea_C_1', 'BlockedSkillList', 'MageSkillList', 0, 30320522)"
        ),
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let areas = c.skill_areas.areas_in(CDW);
    assert_eq!(areas.len(), 1);
    let area = &areas[0];
    assert_eq!(area.region().location_cm.x, -21170.0);
    assert_eq!(area.region().scale.y, 517.42706);
    assert_eq!(area.region().outline_cm.len(), 2);
    assert_eq!(area.region().outline_cm[1].x, 100.0);
    assert_eq!(
        area.skills(SkillRuleList::Blocked, CharacterClass::Rogue),
        [MagicId(30_326_358), MagicId(30_325_374)]
    );
    assert!(area.is_blocked(CharacterClass::Mage, MagicId(30_320_522)));
    assert!(!area.is_blocked(CharacterClass::Warrior, MagicId(30_320_522)));
    assert!(
        area.skills(SkillRuleList::Enabled, CharacterClass::Mage)
            .is_empty()
    );
    assert_eq!(c.counts().skill_area_rules, 3);
    assert!(c.skill_areas.areas_in(DORION).is_empty());
}

/// Task 26 (the death loss of K142): the awake levels load beside `content.level_exp`, and the level
/// maximum is the client's `InitMaxExpValue` (`formulas-progression-loot.md` §1.4): the awake row at
/// the highest level with an awake level, the level row otherwise.
#[tokio::test]
async fn awake_levels_load_into_the_level_maximum() {
    let db = empty().await;
    let pool = db.pool();
    exec(
        pool,
        "INSERT INTO content.level_exp VALUES (82, 5532899200), (85, 7987211031); \
         INSERT INTO content.awake_level VALUES \
         (1, 'Awake_I', 'Awake Level 1', 85, 8865804244, true, false)",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let cap = c.mechanics.count(CountKey::LevelCap);
    assert_eq!(cap, 85);
    let max = |level, awake| c.levels.maximum_experience(level, awake, cap);
    assert_eq!(max(82, 0), Some(Exp(5_532_899_200)));
    assert_eq!(max(85, 0), Some(Exp(7_987_211_031)));
    assert_eq!(max(85, 1), Some(Exp(8_865_804_244)));
    // An awake level without a row keeps the level's maximum; below the cap the awake level is not
    // read.
    assert_eq!(max(85, 2), Some(Exp(7_987_211_031)));
    assert_eq!(max(82, 1), Some(Exp(5_532_899_200)));
}

/// Phase 4 Task 27: the awake levels load with their required items and their bonus lists, each in
/// its order; the highest level is the highest active row and an inactive row gives no bonus.
#[tokio::test]
async fn awake_rows_load_with_requirements_and_bonuses() {
    use ro_content::AwakeBonusList;
    use ro_protocol::enums::ERuinType;
    let db = empty().await;
    let pool = db.pool();
    exec(
        pool,
        "INSERT INTO content.awake_level VALUES \
         (1, 'Awake_I', 'Awake Level 1', 85, 8865804244, true, false), \
         (2, 'Awake_II', 'Awake Level 2', 85, 9841042710, true, false), \
         (3, 'Awake_III', 'Awake Level 3', 85, 10923557408, false, false); \
         INSERT INTO content.awake_level_required_item VALUES \
         (1, 0, 900000000, 50000000, 1), (1, 1, 900004000, 250, 1), \
         (1, 2, 389044000, 1, 1), (1, 3, 900010000, 1, 1); \
         INSERT INTO content.awake_level_bonus VALUES \
         (1, 'CharacterAwakeData.BonusData', 0, 10, 10), \
         (1, 'CharacterAwakeData.BonusData', 1, 2, 5), \
         (1, 'CharacterAwakeData.PriestBonusData', 1, 6, 1), \
         (1, 'CharacterAwakeData.PriestBonusData', 0, 5, 1), \
         (3, 'CharacterAwakeData.BonusData', 0, 2, 9)",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.awake.len(), 3, "vacuum guard: every row loaded");
    assert_eq!(c.awake.max_active_level(), 2);
    let row = c.awake.row(1).unwrap();
    assert_eq!(row.main_character_level, 85);
    assert_eq!(
        row.required
            .iter()
            .map(|r| (r.item.0, r.amount))
            .collect::<Vec<_>>(),
        [
            (900_000_000, 50_000_000),
            (900_004_000, 250),
            (389_044_000, 1),
            (900_010_000, 1)
        ]
    );
    let kinds = |list| {
        row.bonuses(list)
            .iter()
            .map(|b| (b.kind, b.value))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kinds(AwakeBonusList::Every),
        [(ERuinType::Flameresistance, 10), (ERuinType::Acbonus, 5)]
    );
    assert_eq!(
        kinds(AwakeBonusList::Priest),
        [(ERuinType::Strstat, 1), (ERuinType::Healthstat, 1)],
        "in the order of position"
    );
    assert!(kinds(AwakeBonusList::Warrior).is_empty());
    assert!(c.awake.bonus_row(1).is_some());
    assert!(c.awake.bonus_row(2).is_none(), "no BonusData");
    assert!(c.awake.bonus_row(3).is_none(), "inactive");
}
