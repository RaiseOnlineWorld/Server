//! Unit tests of the builder: built content answers like loaded content and applies the loader's
//! checks.

use glam::Vec3;
use ro_protocol::enums::{RoomType, ZoneAbilityType};
use ro_util::ZoneId;

use super::*;
use crate::item::Item;
use crate::{CharacterClass, LevelSelection, Nation, PlayerClass, ValueStatus};

const DORION: &str = "/Game/Maps/Dorion/L_Dorion";

fn dorion() -> ZoneDefinition {
    ZoneDefinition {
        zone_id: ZoneId(7000),
        zone_name: "Dorion".to_owned(),
        zone_packet_name: "New_Dorion".to_owned(),
        room_type: RoomType::None,
        event_room_type: None,
        dungeon_type: None,
        zone_type: ZoneAbilityType::ZoneAbilityNeutral,
        zone_flags: 0,
        tariff: 10,
        minimum_level: 1,
        maximum_level: 85,
        general_chat_id: 7000,
        trade_chat_id: 7000,
        loyalty_source: 50,
        loyalty_target: -50,
        is_pvp_coin_drop: false,
        is_add_loyalty_monthly: false,
        is_trade_other_nation: false,
        is_trade_same_nation: true,
        trade_player_merchant: 1,
        is_talk_other_nation: false,
        is_talk_same_nation: false,
        is_attack_same_nation: false,
        is_attack_other_nation: false,
        is_war_zone: false,
        is_friendly_npc: false,
        is_clan_update: false,
        is_blink_enabled: true,
        is_player_kill_zone: false,
        is_player_kill_event_zone: false,
        is_event_zone: false,
        is_block_pawn: false,
        maximum_users: 1000,
        row_status: ValueStatus::Observed,
    }
}

fn warrior(zone: i32) -> ClassStart {
    ClassStart {
        race: Race::OrcWarriorMale,
        nation: Nation::Karus,
        character_class: CharacterClass::Warrior,
        class: PlayerClass::Warlord,
        strength: 70,
        stamina: 70,
        dexterity: 60,
        intelligence: 50,
        charisma: 40,
        stat_points: 10,
        stat_status: ValueStatus::Observed,
        maximum_health: 41,
        maximum_mana: 21,
        vital_status: ValueStatus::Observed,
        zone_id: ZoneId(zone),
        location_cm: Vec3::new(-103_610.45, -2891.3936, -56.871857),
        rotation_yaw_deg: 0.0,
        random_radius_cm: 1880.2515,
    }
}

fn town(actor: &str, nation: Nation) -> StartPoint {
    StartPoint {
        level_path: DORION.to_owned(),
        actor_name: actor.to_owned(),
        location_cm: Vec3::ZERO,
        rotation_pitch_deg: 0.0,
        rotation_yaw_deg: 0.0,
        rotation_roll_deg: 0.0,
        town_nation: nation,
        random_radius_cm: 0.0,
        nation,
        minimum_level: 1,
        maximum_level: 83,
        level_number: 7000,
        gate_name: "Dorion".to_owned(),
        player_level_cap: 0,
    }
}

fn builder() -> ContentBuilder {
    ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(dorion())
        .zone_level(ZoneLevel {
            zone_id: ZoneId(7000),
            level_path: DORION.to_owned(),
            map_name: Some("Dorion".to_owned()),
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Observed,
        })
}

#[test]
fn built_content_answers_like_loaded_content() {
    let content = builder()
        .class_start(warrior(7000))
        .level(1, Exp(30))
        // Given out of order: the builder orders like the loader's ORDER BY.
        .start_point(town("ProteanCastleTown1_1", Nation::Elmorad))
        .start_point(town("B_Town", Nation::Karus))
        .start_point(town("A_Town", Nation::Karus))
        .build()
        .unwrap();
    assert_eq!(content.build.as_str(), "2026-12-04");
    assert!(
        content
            .classes
            .start(Race::OrcWarriorMale, PlayerClass::Warlord)
            .is_some()
    );
    assert_eq!(content.levels.exp_for(1), Some(Exp(30)));
    assert_eq!(
        content
            .zones
            .default_level(ZoneId(7000))
            .unwrap()
            .level_path,
        DORION
    );
    assert_eq!(
        content
            .zones
            .start_point(DORION, Nation::Karus)
            .unwrap()
            .actor_name,
        "A_Town"
    );
    assert_eq!(content.counts().start_points, 3);
}

#[test]
fn a_class_start_in_an_undefined_zone_is_refused_like_by_the_loader() {
    let err = builder().class_start(warrior(99_999)).build().unwrap_err();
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
}

fn def(item_id: i32, extension_number: i32, buy_price: i64, full_price: bool) -> ItemDef {
    let mut def = ItemDef::from_item(Item {
        item_id: ItemId(item_id),
        extension_number,
        name: String::new(),
        kind: 0,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 0,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 0,
        countable: 0,
    });
    def.buy_price = ro_util::Gold(buy_price);
    def.sells_at_full_price = full_price;
    def
}

#[test]
fn built_content_holds_items_bases_shops_drops_limits_and_chests() {
    use crate::drop::{DropRate, DropReward, Expiration};
    use crate::drop_bounds::RuneLayout;
    let member = MonsterGroupMember::unconditional(
        1,
        DropMember {
            item: ItemId(2),
            amount: 3,
            duration: 0,
            expiration: Expiration::Never,
            weight: 4,
        },
    );
    let content = builder()
        .item_def(def(110_010_041, 0, 600, false))
        .item_def(def(2, 0, 10, false))
        .item_base(ItemBase {
            item_base_id: ItemId(110_010_000),
            extension_number: 0,
        })
        .shop_row(SellingGroupId(201), ItemId(110_010_041), 0)
        .drop_link(NpcId(1001), 1001)
        .drop_slot(
            1001,
            DropSlotDef {
                reward: DropReward::Group(DropGroupId(7)),
                rate: Some(DropRate(10)),
                rune_layout: RuneLayout::None,
            },
        )
        .drop_group(DropGroupId(7), vec![member])
        .drop_limit(
            ItemId(2),
            DropLimit {
                maximum_drop: 1,
                reset_minutes: 60,
                rune_maximum_drop: 1,
                rune_reset_minutes: 60,
            },
        )
        .build()
        .unwrap();
    // The client lookup works for builder items (a base is supplied), and only for those.
    assert!(content.items.is_reachable(ItemId(110_010_041)));
    assert!(!content.items.is_reachable(ItemId(2)));
    assert!(
        content
            .shops
            .list(SellingGroupId(201))
            .unwrap()
            .offers(ItemId(110_010_041))
    );
    assert_eq!(content.drops.group(DropGroupId(7)).unwrap(), [member]);
    assert!(content.drops.table_for(NpcId(1001)).unwrap().slots[0].can_fire());
    assert!(content.drop_limits.get(ItemId(2)).is_some());
    assert_eq!(content.counts().shop_rows, 1);
}

#[test]
fn built_content_applies_the_boot_checks_of_the_loader() {
    // The sell-back invariant (600 / 5 x 600 / 100 = 720 > 600) and the item references.
    let err = builder()
        .item_def(def(110_010_041, 0, 600, false))
        .shop_row(SellingGroupId(201), ItemId(110_010_041), 0)
        .highest_sell_percent(500)
        .build()
        .unwrap_err();
    assert!(matches!(err, ContentError::ShopSellBack { .. }), "{err}");
    let err = builder()
        .shop_row(SellingGroupId(201), ItemId(9), 0)
        .build()
        .unwrap_err();
    assert!(
        matches!(err, ContentError::UnknownItem { item_id: 9, .. }),
        "{err}"
    );
    // K143: a monster's drop table is the one of its own number.
    let err = builder().drop_link(NpcId(1001), 1002).build().unwrap_err();
    assert!(
        matches!(
            err,
            ContentError::DropRow {
                problem: crate::DropRowProblem::LinkedTable(1002),
                ..
            }
        ),
        "{err}"
    );
    // A member's zone condition must name a zone.
    let mut member = MonsterGroupMember::unconditional(
        1,
        DropMember {
            item: ItemId(2),
            amount: 1,
            duration: 0,
            expiration: crate::drop::Expiration::Never,
            weight: 1,
        },
    );
    member.conditions.zone = Some(ZoneId(424_242));
    let err = builder()
        .item_def(def(2, 0, 10, false))
        .drop_group(DropGroupId(7), vec![member])
        .build()
        .unwrap_err();
    assert!(
        matches!(
            err,
            ContentError::DropRow {
                problem: crate::DropRowProblem::UnknownZone(424_242),
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn built_drop_rows_keep_the_number_bounds_of_the_loader() {
    // Task 13b review M1: the bounds the loader checks on the stored numbers hold here too.
    let slot = |reward| DropSlotDef {
        reward,
        rate: None,
        rune_layout: crate::drop_bounds::RuneLayout::None,
    };
    let refused = |b: ContentBuilder| match b.build() {
        Err(ContentError::DropRow { problem, .. }) => problem,
        other => panic!("not refused: {other:?}"),
    };
    // A direct item at or below 1,000,000 is read as a group by the client.
    let problem = refused(
        builder()
            .item_def(def(5, 0, 10, false))
            .drop_slot(1, slot(crate::DropReward::Item(ItemId(5)))),
    );
    assert_eq!(problem, crate::DropRowProblem::DirectItem(5));
    // A group number outside 1..=1,000,000.
    let problem = refused(
        builder()
            .drop_group(DropGroupId(2_000_000), Vec::new())
            .drop_slot(1, slot(crate::DropReward::Group(DropGroupId(2_000_000)))),
    );
    assert_eq!(problem, crate::DropRowProblem::GroupNumber(2_000_000));
    // A member amount outside 1..=9999.
    let member = MonsterGroupMember::unconditional(
        1,
        DropMember {
            item: ItemId(2),
            amount: 10_000,
            duration: 0,
            expiration: crate::drop::Expiration::Never,
            weight: 1,
        },
    );
    let problem = refused(
        builder()
            .item_def(def(2, 0, 10, false))
            .drop_group(DropGroupId(7), vec![member]),
    );
    assert_eq!(problem, crate::DropRowProblem::Amount(10_000));
}
