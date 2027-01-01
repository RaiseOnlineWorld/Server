#![allow(clippy::unwrap_used, reason = "tests")]

use ro_content::event::EventRows;
use ro_content::event::definition::{EventDefinitionRow, EventModuleKind};
use ro_content::test_support::ContentBuilder;
use ro_content::{Content, Item, ItemBase, ItemDef, ItemGear, ValueStatus};
use ro_db::{BrokenItem, EventRunId};
use ro_util::{ClientBuild, EventId, ItemId, ItemSerial};

use super::{
    NEW_YEAR_EVENT, POOL_CHANCE_PERCENT, POOLED_QUALITIES, draws_the_pool, pooled, roll,
    running_new_year,
};
use crate::event::message::StatusLine;
use crate::item::ItemInstance;
use crate::random_stream::FRandomStream;

const NEW_YEAR: EventId = EventId(-24);
const OTHER: EventId = EventId(-12);
const RUN: EventRunId = EventRunId(7);

/// The bracers of grade `grade` of quality `class`: `<class>0400<grade>` so that every ladder has its own numbers.
fn bracers(class: i32, grade: i32) -> ItemId {
    ItemId(200_004_000 + class * 1_000_000 + grade)
}

/// One plain piece of `item` as a player holds it.
fn held(item: ItemId) -> ItemInstance {
    ItemInstance::plain(ItemSerial(1), item, 1, 8_000)
}

fn gear(id: ItemId, name: &str, class: i32) -> ItemDef {
    let mut def = ItemDef::from_item(Item {
        item_id: id,
        extension_number: 0,
        name: name.to_owned(),
        kind: 210,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 20,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 8_000,
        countable: 0,
    });
    def.gear = ItemGear {
        quality: class,
        ..ItemGear::default()
    };
    def
}

fn definition(event: EventId, code: &str, module: &str, configuration: &str) -> EventDefinitionRow {
    EventDefinitionRow {
        event,
        code: code.to_owned(),
        name: code.to_owned(),
        module: module.to_owned(),
        room_type: None,
        zone: None,
        run_mode: "attach".to_owned(),
        minimum_level: None,
        maximum_level: None,
        minimum_battle_point: None,
        duration_minutes: None,
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: None,
        priority: 0,
        exclusive_group: None,
        rule_override: "{}".to_owned(),
        configuration: configuration.to_owned(),
        configuration_version: 1,
        is_enabled: true,
        row_status: ValueStatus::Guessed,
    }
}

/// A full ladder +1 to +8 of the qualities Common (1), Epic (3) and Legendary (36), and a Rare ladder that starts at
/// +6 (no +1); the New Year and another event.
fn content() -> Content {
    let mut builder = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap());
    let mut defs = Vec::new();
    for class in [1, 3, 36] {
        for grade in 1..=8 {
            defs.push(gear(
                bracers(class, grade),
                &format!("Warrior Leather Bracers (+{grade})"),
                class,
            ));
        }
    }
    for grade in 6..=7 {
        defs.push(gear(
            bracers(2, grade),
            &format!("Warrior Chain Bracers (+{grade})"),
            2,
        ));
    }
    for def in defs {
        let base = ItemBase {
            item_base_id: ItemId(def.item.item_id.0 / 1000 * 1000),
            extension_number: 0,
        };
        builder = builder.item_def(def).item_base(base);
    }
    builder
        .events(EventRows {
            definitions: vec![
                definition(
                    NEW_YEAR,
                    NEW_YEAR_EVENT,
                    "seasonal",
                    r#"{"basic_attack_only": [], "gathering_nodes": []}"#,
                ),
                definition(
                    OTHER,
                    "other_season",
                    "seasonal",
                    r#"{"basic_attack_only": [], "gathering_nodes": []}"#,
                ),
            ],
            ..EventRows::default()
        })
        .build()
        .unwrap()
}

fn line(event: EventId, run: EventRunId) -> StatusLine {
    StatusLine {
        event,
        name: String::new(),
        zone: None,
        ends: None,
        module: EventModuleKind::Seasonal,
        run,
        is_listed: false,
    }
}

/// Official (patch 17.0.0, F 31188): an item that breaks in an attempt to +7 or higher goes into the pool as +1; a
/// failure towards +6 or below does not.
#[test]
fn a_failure_towards_seven_or_more_pools_the_plus_one_form_and_below_seven_nothing() {
    let content = content();
    for (from, to) in [(6, 7), (7, 8)] {
        assert_eq!(
            pooled(&content, &held(bracers(1, from)), bracers(1, to), RUN),
            Some(BrokenItem {
                run: RUN,
                broken_item_id: bracers(1, from).0,
                pool_item_id: bracers(1, 1).0,
            }),
            "+{from} to +{to}"
        );
    }
    for (from, to) in [(5, 6), (1, 2)] {
        assert_eq!(
            pooled(&content, &held(bracers(1, from)), bracers(1, to), RUN),
            None,
            "+{from} to +{to}"
        );
    }
}

/// Common, Rare, Epic and Unique (and their refined forms) are pooled (K411 (23)); a Legendary item is not, and
/// neither is an item whose ladder has no +1.
#[test]
fn only_the_four_qualities_with_a_plus_one_are_pooled() {
    let content = content();
    assert!(pooled(&content, &held(bracers(3, 6)), bracers(3, 7), RUN).is_some());
    assert_eq!(
        pooled(&content, &held(bracers(36, 6)), bracers(36, 7), RUN),
        None,
        "legendary"
    );
    assert_eq!(
        pooled(&content, &held(bracers(2, 6)), bracers(2, 7), RUN),
        None,
        "a rare ladder without a +1"
    );
    let codes: Vec<u8> = POOLED_QUALITIES.iter().map(|q| u8::from(*q)).collect();
    assert_eq!(codes, [1, 2, 3, 5, 33, 35]);
}

/// K59: a test-shop item never leaves its owner, so one that breaks is not pooled for another player to draw as a
/// fresh, tradeable +1 (review items-1).
#[test]
fn a_test_shop_item_is_never_pooled() {
    let content = content();
    let mut item = held(bracers(3, 6));
    assert!(
        pooled(&content, &item, bracers(3, 7), RUN).is_some(),
        "vacuum guard: the same item without the mark is pooled"
    );
    item.is_test_shop_item = true;
    assert_eq!(pooled(&content, &item, bracers(3, 7), RUN), None);
}

/// K424 (4): neither is a time-limited item nor a bound one; a pooled item comes out of a box as a fresh, tradeable
/// one for any player, so only an item its owner could trade is pooled.
#[test]
fn a_timed_or_bound_item_is_never_pooled() {
    use ro_protocol::enums::ItemFlag;
    let content = content();
    let open = held(bracers(3, 6));
    let mut binds_later = open;
    binds_later.flag = ItemFlag::ItemFlagNotBound;
    for item in [&open, &binds_later] {
        assert!(
            pooled(&content, item, bracers(3, 7), RUN).is_some(),
            "vacuum guard: an open item is pooled ({:?})",
            item.flag
        );
    }
    let mut timed = open;
    timed.expires_at = Some(jiff::Timestamp::from_second(1_797_000_000).unwrap());
    assert_eq!(pooled(&content, &timed, bracers(3, 7), RUN), None, "timed");
    for flag in [
        ItemFlag::ItemFlagBound,
        ItemFlag::ItemFlagSoulbound,
        ItemFlag::ItemFlagSoulboundlock,
        ItemFlag::ItemFlagNotTrade,
        ItemFlag::ItemFlagNotTrademerchant,
        ItemFlag::ItemFlagNotTrademerchantbank,
    ] {
        let mut bound = open;
        bound.flag = flag;
        assert_eq!(
            pooled(&content, &bound, bracers(3, 7), RUN),
            None,
            "{flag:?}"
        );
    }
}

/// The New Year runs when its status line reached the instance; another season does not count.
#[test]
fn the_new_year_runs_only_with_the_line_of_its_own_event() {
    let content = content();
    assert_eq!(running_new_year(&[], &content), None, "vacuum guard");
    assert_eq!(
        running_new_year(&[line(OTHER, EventRunId(5))], &content),
        None
    );
    assert_eq!(
        running_new_year(&[line(OTHER, EventRunId(5)), line(NEW_YEAR, RUN)], &content),
        Some(RUN)
    );
}

/// Official: a box gives a pooled item with 10 %: the lowest ten of the hundred values a roll can take.
#[test]
fn a_box_draws_the_pool_on_ten_of_the_hundred_rolls() {
    let hits = (1..=100).filter(|roll| draws_the_pool(*roll)).count();
    assert_eq!(hits, usize::try_from(POOL_CHANCE_PERCENT).unwrap());
    assert!(draws_the_pool(1) && draws_the_pool(10));
    assert!(!draws_the_pool(11) && !draws_the_pool(100) && !draws_the_pool(0));
    let rolls: Vec<i32> = (0..1_000)
        .map(|seed| roll(&mut FRandomStream::with_seed(seed)))
        .collect();
    assert_eq!(rolls.len(), 1_000, "vacuum guard");
    assert!(rolls.iter().all(|roll| (1..=100).contains(roll)));
    assert!(rolls.contains(&1) && rolls.contains(&100));
}
