//! The loader: the boot checks and the loaded values of `load_content` on hand-written rows (pooled
//! databases; a test that must store a row a table's check refuses drops that check first).

use super::*;

#[tokio::test]
async fn drop_table_is_found_by_the_monster_number() {
    let db = content_db(&[KNIFE, POTION]).await;
    let pool = db.pool();
    monster(pool, MONSTER, MONSTER).await;
    monster(pool, 1002, 1002).await;
    slot(pool, MONSTER, 1, "item_id", KNIFE, Some(2500)).await;
    slot(pool, 1002, 1, "item_id", POTION, Some(100)).await;
    slot(pool, 1002, 2, "item_id", KNIFE, None).await;
    // slots of number 1003, whose monster has no monster_drop_table row
    slot(pool, 1003, 1, "item_id", KNIFE, Some(1)).await;
    let c = load_content(pool).await.unwrap();
    let own = c.drops.table_for(NpcId(MONSTER)).unwrap();
    assert_eq!(own.slots.len(), 1);
    assert_eq!(own.slots[0].reward, DropReward::Item(ItemId(KNIFE)));
    let other = c.drops.table_for(NpcId(1002)).unwrap();
    assert_eq!(other.slots.len(), 2);
    assert_eq!(other.slots[0].reward, DropReward::Item(ItemId(POTION)));
    // a table number is not a monster: the row says which monster has a table
    assert!(c.drops.table_for(NpcId(1003)).is_none());
    assert_eq!(c.drops.monster_count(), 2);
}

#[tokio::test]
async fn link_to_another_table_number_stops_the_boot() {
    // K143 (F-U1): the client finds KMONSTERITEMTABLE by m_sSid alone; a link is refused at boot,
    // naming the row.
    let db = content_db(&[KNIFE]).await;
    let pool = db.pool();
    monster(pool, 1002, 1002).await;
    slot(pool, 1002, 1, "item_id", KNIFE, Some(2500)).await;
    load_content(pool).await.unwrap();
    monster(pool, MONSTER, 1002).await;
    let err = load_content(pool).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "content.monster_drop_table: npc 1001: links to drop table 1002; the client finds a monster's drop table by the monster number (K143)"
    );
    assert_eq!(
        drop_row(Err(err)),
        (
            DropRowKey::Monster(MONSTER),
            DropRowProblem::LinkedTable(1002)
        )
    );
}

#[tokio::test]
async fn group_number_above_one_million_stops_the_boot() {
    let db = content_db(&[KNIFE]).await;
    let pool = db.pool();
    without_check(
        pool,
        "monster_drop_group",
        "monster_drop_group_drop_group_id_check",
    )
    .await;
    without_check(
        pool,
        "monster_drop_slot",
        "monster_drop_slot_drop_group_id_check",
    )
    .await;
    group(pool, 1_000_000).await;
    member(pool, 1_000_000, 1, KNIFE, &[]).await;
    monster(pool, MONSTER, MONSTER).await;
    slot(pool, MONSTER, 1, "drop_group_id", 1_000_000, Some(1)).await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(
        c.drops.table_for(NpcId(MONSTER)).unwrap().slots[0].reward,
        DropReward::Group(DropGroupId(1_000_000))
    );
    // a group header above the bound
    group(pool, 1_000_001).await;
    assert_eq!(
        drop_row(load_content(pool).await),
        (
            DropRowKey::Group(1_000_001),
            DropRowProblem::GroupNumber(1_000_001)
        )
    );
    // a slot naming it (slots are read first)
    slot(pool, MONSTER, 2, "drop_group_id", 1_000_001, Some(1)).await;
    assert_eq!(
        drop_row(load_content(pool).await),
        (slot_key(MONSTER, 2), DropRowProblem::GroupNumber(1_000_001))
    );
}

#[tokio::test]
async fn direct_item_at_or_below_one_million_stops_the_boot() {
    let db = content_db(&[1_000_000, 1_000_001]).await;
    let pool = db.pool();
    without_check(pool, "monster_drop_slot", "monster_drop_slot_item_id_check").await;
    monster(pool, MONSTER, MONSTER).await;
    slot(pool, MONSTER, 1, "item_id", 1_000_001, Some(1)).await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(
        c.drops.table_for(NpcId(MONSTER)).unwrap().slots[0].reward,
        DropReward::Item(ItemId(1_000_001))
    );
    slot(pool, MONSTER, 2, "item_id", 1_000_000, Some(1)).await;
    assert_eq!(
        drop_row(load_content(pool).await),
        (slot_key(MONSTER, 2), DropRowProblem::DirectItem(1_000_000))
    );
}

#[tokio::test]
async fn thirteenth_slot_stops_the_boot() {
    let db = content_db(&[KNIFE]).await;
    let pool = db.pool();
    without_check(
        pool,
        "monster_drop_slot",
        "monster_drop_slot_slot_number_check",
    )
    .await;
    monster(pool, MONSTER, MONSTER).await;
    for number in 1..=12 {
        slot(pool, MONSTER, number, "item_id", KNIFE, None).await;
    }
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.drops.table_for(NpcId(MONSTER)).unwrap().slots.len(), 12);
    slot(pool, MONSTER, 13, "item_id", KNIFE, None).await;
    let err = load_content(pool).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "content.monster_drop_slot: drop table 1001 slot 13: slot position 13 is outside 1..=12 (the client's row holds 12 slots)"
    );
    assert_eq!(
        drop_row(Err(err)),
        (slot_key(MONSTER, 13), DropRowProblem::SlotPosition(13))
    );
}

#[tokio::test]
async fn drop_rate_is_a_chance_of_ten_thousand() {
    // fpl 5.3: roll = trunc(frac x 10000.0f) + 1, the slot fires when roll <= chance.
    let db = content_db(&[KNIFE]).await;
    let pool = db.pool();
    monster(pool, MONSTER, MONSTER).await;
    for (number, rate) in [(1, 1), (2, 2500), (3, 10_000)] {
        slot(pool, MONSTER, number, "item_id", KNIFE, Some(rate)).await;
    }
    let c = load_content(pool).await.unwrap();
    let rates: Vec<DropRate> = c
        .drops
        .table_for(NpcId(MONSTER))
        .unwrap()
        .slots
        .iter()
        .map(|s| s.rate.unwrap())
        .collect();
    assert_eq!(rates, [DropRate(1), DropRate(2500), DropRate(10_000)]);
    assert!(rates[0].fires_on(1) && !rates[0].fires_on(2));
    assert!(rates[1].fires_on(2500) && !rates[1].fires_on(2501));
    assert!(rates[2].always_fires() && rates[2].fires_on(10_000));
    assert_eq!(c.drops.coverage().slots_above_scale, 0);
    // Without the table's check: a stored chance above 10,000 always fires and is a report line. A
    // stored 0 is the client's "off" (skipped without a draw), like NULL.
    without_check(
        pool,
        "monster_drop_slot",
        "monster_drop_slot_drop_rate_check",
    )
    .await;
    slot(pool, MONSTER, 4, "item_id", KNIFE, Some(10_001)).await;
    slot(pool, MONSTER, 5, "item_id", KNIFE, Some(0)).await;
    let c = load_content(pool).await.unwrap();
    let slots = &c.drops.table_for(NpcId(MONSTER)).unwrap().slots;
    assert_eq!(slots[3].rate, Some(DropRate(10_001)));
    assert!(slots[3].rate.unwrap().always_fires());
    assert_eq!(slots[4].rate, None);
    assert_eq!(c.drops.coverage().slots_above_scale, 1);
}

#[tokio::test]
async fn drop_rate_beyond_u16_stops_the_boot() {
    let db = content_db(&[KNIFE]).await;
    let pool = db.pool();
    without_check(
        pool,
        "monster_drop_slot",
        "monster_drop_slot_drop_rate_check",
    )
    .await;
    monster(pool, MONSTER, MONSTER).await;
    slot(pool, MONSTER, 1, "item_id", KNIFE, Some(65_535)).await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(
        c.drops.table_for(NpcId(MONSTER)).unwrap().slots[0].rate,
        Some(DropRate(u16::MAX))
    );
    for bad in [65_536, -1] {
        exec(
            pool,
            &format!("UPDATE content.monster_drop_slot SET drop_rate = {bad};"),
        )
        .await;
        assert_eq!(
            drop_row(load_content(pool).await),
            (slot_key(MONSTER, 1), DropRowProblem::Rate(bad)),
            "{bad}"
        );
    }
}

#[tokio::test]
async fn stored_rune_codes_load_as_the_client_layouts() {
    // fpl 5.4; the full table is the unit test `rune_layout_codes_follow_the_client_table`.
    let db = content_db(&[KNIFE, POTION]).await;
    let pool = db.pool();
    group(pool, GROUP).await;
    member(pool, GROUP, 1, POTION, &[("rune_type", v(12))]).await;
    monster(pool, MONSTER, MONSTER).await;
    insert(
        pool,
        "monster_drop_slot",
        &[
            ("drop_table_id", v(MONSTER)),
            ("slot_number", v(1)),
            ("item_id", v(KNIFE)),
            ("rune_type", v(53)),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let u = Some(ERuinType::Unlock);
    let l = Some(ERuinType::Lock);
    assert_eq!(
        c.drops.table_for(NpcId(MONSTER)).unwrap().slots[0].rune_layout,
        RuneLayout::Fixed([u, u, u, l])
    );
    assert_eq!(
        c.drops.group(DropGroupId(GROUP)).unwrap()[0].rune_layout,
        RuneLayout::Fixed([l, u, u, u])
    );
    // An unlisted code gives no slot, as in the client (the table's check refuses it).
    without_check(
        pool,
        "monster_drop_slot",
        "monster_drop_slot_rune_type_check",
    )
    .await;
    exec(pool, "UPDATE content.monster_drop_slot SET rune_type = 4;").await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(
        c.drops.table_for(NpcId(MONSTER)).unwrap().slots[0].rune_layout,
        RuneLayout::None
    );
}

#[tokio::test]
async fn member_amount_outside_1_to_9999_stops_the_boot() {
    let db = content_db(&[POTION]).await;
    let pool = db.pool();
    without_check(
        pool,
        "monster_drop_group_item",
        "monster_drop_group_item_amount_check",
    )
    .await;
    group(pool, GROUP).await;
    member(pool, GROUP, 1, POTION, &[("amount", v(9999))]).await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(
        c.drops.group(DropGroupId(GROUP)).unwrap()[0].member.amount,
        9999
    );
    for bad in [10_000, 0, -1] {
        exec(
            pool,
            &format!("UPDATE content.monster_drop_group_item SET amount = {bad};"),
        )
        .await;
        assert_eq!(
            drop_row(load_content(pool).await),
            (member_key(GROUP, 1), DropRowProblem::Amount(bad)),
            "{bad}"
        );
    }
}

#[tokio::test]
async fn group_member_conditions_are_loaded() {
    let db = content_db(&[KNIFE, POTION]).await;
    let pool = db.pool();
    group(pool, GROUP).await;
    // member 1: the column defaults
    member(pool, GROUP, 1, KNIFE, &[]).await;
    // member 2: every condition set
    member(
        pool,
        GROUP,
        2,
        POTION,
        &[
            ("zone_id", v(DORION)),
            ("nation", v(1)),
            ("level_minimum", v(10)),
            ("level_maximum", v(60)),
            ("minimum_party_size", v(2)),
            ("minimum_gear_score", v(1500)),
            ("minimum_action_points", v(7)),
            ("item_flag", v(5)),
            ("rune_type", v(31)),
            ("is_active", v(false)),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let members = c.drops.group(DropGroupId(GROUP)).unwrap();
    assert_eq!(members[0].member_number, 1);
    assert_eq!(members[0].conditions, MemberConditions::NONE);
    assert_eq!(members[0].item_flag, ItemFlag::ItemFlagNone);
    assert_eq!(members[0].rune_layout, RuneLayout::None);
    assert!(members[0].is_active);
    assert_eq!(members[1].member_number, 2);
    assert_eq!(
        members[1].conditions,
        MemberConditions {
            zone: Some(ZoneId(DORION)),
            nation: Nation::Karus,
            level_minimum: 10,
            level_maximum: 60,
            minimum_party_size: 2,
            minimum_gear_score: 1500,
            minimum_action_points: 7,
        }
    );
    assert_eq!(members[1].item_flag, ItemFlag::ItemFlagBound);
    assert_eq!(
        members[1].rune_layout,
        RuneLayout::RandomCount {
            maximum: 4,
            state: ERuinType::Lock
        }
    );
    assert!(!members[1].is_active);
    assert_eq!(members[1].member.item, ItemId(POTION));
}

#[tokio::test]
async fn member_condition_outside_its_column_stops_the_boot() {
    // No foreign key on zone_id (0 = any zone) and no check on the enum columns (N-19): the loader
    // refuses them, naming the member.
    let db = content_db(&[POTION]).await;
    let pool = db.pool();
    group(pool, GROUP).await;
    member(pool, GROUP, 1, POTION, &[]).await;
    load_content(pool).await.unwrap();
    for (column, value, problem) in [
        ("zone_id", 424_242, DropRowProblem::UnknownZone(424_242)),
        (
            "nation",
            9,
            DropRowProblem::Value {
                column: "nation",
                value: 9,
            },
        ),
        (
            "item_flag",
            99,
            DropRowProblem::Value {
                column: "item_flag",
                value: 99,
            },
        ),
    ] {
        exec(
            pool,
            &format!("UPDATE content.monster_drop_group_item SET {column} = {value};"),
        )
        .await;
        assert_eq!(
            drop_row(load_content(pool).await),
            (member_key(GROUP, 1), problem),
            "{column}"
        );
        exec(
            pool,
            &format!("UPDATE content.monster_drop_group_item SET {column} = DEFAULT;"),
        )
        .await;
    }
    load_content(pool).await.unwrap();
}

#[tokio::test]
async fn group_report_names_weights_below_ten_thousand_and_cut_members() {
    let db = content_db(&[KNIFE, POTION]).await;
    let pool = db.pool();
    for id in [1, 2, 3] {
        group(pool, id).await;
    }
    member(pool, 1, 1, KNIFE, &[("weight", v(2500))]).await;
    member(pool, 1, 2, POTION, &[("weight", v(2500))]).await;
    member(pool, 2, 1, KNIFE, &[("weight", v(6000))]).await;
    member(pool, 2, 2, POTION, &[("weight", v(5000))]).await;
    member(pool, 2, 3, POTION, &[("weight", v(1))]).await;
    exec(
        pool,
        &format!(
            "INSERT INTO content.monster_drop_group_item \
             (drop_group_id, member_number, item_id, amount, duration, expiration_time, weight) \
             SELECT 3, n, {KNIFE}, 1, 0, 0, 1 FROM generate_series(1, 252) AS n;"
        ),
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let report = c.drops.group_report();
    assert_eq!(report.groups.len(), 3);
    assert_eq!(
        *report.group(DropGroupId(1)).unwrap(),
        GroupFill {
            group: DropGroupId(1),
            members: 2,
            weight_sum: 5000,
            empty_cells: 5000,
            beyond_member_limit: 0,
            cut_by_cells: 0,
            waiting_process_flags: 0,
        }
    );
    let cut = report.group(DropGroupId(2)).unwrap();
    assert_eq!(
        (cut.weight_sum, cut.empty_cells, cut.cut_by_cells),
        (11_001, 0, 1)
    );
    let long = report.group(DropGroupId(3)).unwrap();
    assert_eq!(
        (long.members, long.empty_cells, long.beyond_member_limit),
        (252, 10_000 - 251, 1)
    );
    let summary = report.summary();
    assert_eq!(
        (
            summary.groups_with_empty_cells,
            summary.members_beyond_member_limit,
            summary.members_cut_by_cells
        ),
        (2, 1, 1)
    );
}

#[tokio::test]
async fn drop_limit_zero_means_no_cap() {
    // fpl 5.3: `if lim.ItemMaxDrop != 0` / `if lim.ItemRuinMaxDrop != 0`.
    let db = content_db(&[KNIFE, POTION]).await;
    let pool = db.pool();
    for (item, maximum, rune_maximum) in [(KNIFE, 0, 0), (POTION, 3, 1)] {
        insert(
            pool,
            "item_drop_limit",
            &[
                ("item_id", v(item)),
                ("item_maximum_drop", v(maximum)),
                ("reset_minutes", v(1440)),
                ("item_rune_maximum_drop", v(rune_maximum)),
                ("reset_rune_minutes", v(60)),
            ],
        )
        .await;
    }
    let c = load_content(pool).await.unwrap();
    let open = c.drop_limits.get(ItemId(KNIFE)).unwrap();
    assert_eq!((open.item_cap(), open.rune_cap()), (None, None));
    let capped = c.drop_limits.get(ItemId(POTION)).unwrap();
    assert_eq!((capped.item_cap(), capped.rune_cap()), (Some(3), Some(1)));
}
