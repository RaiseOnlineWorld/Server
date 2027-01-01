//! K412 (3): the New Year pool of broken items through the instance (`ro_game::broken_pool`). Official (patch
//! 17.0.0, F 31188, K411 (23)): during the New Year event an item that breaks on its way to +7 or higher goes into a
//! server-wide pool as +1; the Christmas present box gives one of the pool's items with 10 %, else a Christmas
//! stocking. The persistence handle has no writer and the pool desk is the test's: a test answers each job and each
//! pool read itself (that the database takes a row's mark once, and a second draw of it is refused, is `ro-db`'s
//! `tests/event_broken_item`, on Postgres and in memory).

use std::sync::Arc;

use ro_content::event::EventRows;
use ro_content::event::definition::{EventDefinitionRow, EventModuleKind};
use ro_content::{Content, Item, ItemBase, ItemDef, ItemGear, ValueStatus};
use ro_db::{BrokenItem, BrokenPoolWrite, EventRunId, ItemOpRecord, PooledItem, RecoveryWrite};
use ro_game::broken_pool::desk::PoolQuery;
use ro_game::broken_pool::{NEW_YEAR_EVENT, PRESENT_BOX, STOCKING};
use ro_game::event::message::{EventInput, StatusLine};
use ro_game::instance::InstanceInput;
use ro_game::item::{ItemInstance, ItemTxnFailure};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;
use ro_util::{EventId, ItemId, ItemSerial};
use tokio::sync::mpsc;

use super::fixture::*;

const NEW_YEAR: EventId = EventId(-24);
const OTHER_SEASON: EventId = EventId(-31);
const RUN: EventRunId = EventRunId(7);
const BRACERS_4: ItemId = ItemId(201_004_004);
const BRACERS_5: ItemId = ItemId(201_004_005);
/// The serials the instance draws for new items.
const FIRST_SERIAL: i64 = 7_000;
/// A failure and a success of the Common +6 bracers (7,500 basis points).
const FAILS: i32 = 7_501;
const SUCCEEDS: i32 = 1;

fn plain(id: ItemId, name: &str, kind: i32, countable: i32, weight: i32, duration: i32) -> Item {
    Item {
        item_id: id,
        extension_number: 0,
        name: name.to_owned(),
        kind,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration,
        countable,
    }
}

fn season(event: EventId, code: &str) -> EventDefinitionRow {
    EventDefinitionRow {
        event,
        code: code.to_owned(),
        name: code.to_owned(),
        module: "seasonal".to_owned(),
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
        configuration: r#"{"basic_attack_only": [], "gathering_nodes": []}"#.to_owned(),
        configuration_version: 1,
        is_enabled: true,
        row_status: ValueStatus::Guessed,
    }
}

/// The upgrade tests' content with the bracers +4 and +5 (so the +6 reaches its +1), the present box, the stocking
/// and the two seasons.
fn pool_content() -> Content {
    content_with(|mut builder| {
        for (id, grade) in [(BRACERS_4, 4), (BRACERS_5, 5)] {
            let mut def = ItemDef::from_item(plain(
                id,
                &format!("Warrior Leather Bracers (+{grade})"),
                210,
                0,
                20,
                BRACERS_DURATION,
            ));
            def.gear = ItemGear {
                quality: 1,
                ..ItemGear::default()
            };
            builder = builder.item_def(def);
        }
        for (id, name, weight) in [
            (PRESENT_BOX, "Christmas present box", 0),
            (STOCKING, "Christmas stocking", 1),
        ] {
            builder = builder
                .item(Item {
                    slot: 15,
                    ..plain(id, name, 95, 1, weight, 0)
                })
                .item_base(ItemBase {
                    item_base_id: ItemId(id.0 / 1000 * 1000),
                    extension_number: 0,
                });
        }
        builder.events(EventRows {
            definitions: vec![
                season(NEW_YEAR, NEW_YEAR_EVENT),
                season(OTHER_SEASON, "other_season"),
            ],
            ..EventRows::default()
        })
    })
}

/// The events whose status lines reach the instance now (one tick).
fn running(s: &mut Smith, events: &[(EventId, EventRunId)]) {
    let lines = events
        .iter()
        .map(|(event, run)| StatusLine {
            event: *event,
            name: String::new(),
            zone: None,
            ends: None,
            module: EventModuleKind::Seasonal,
            run: *run,
            is_listed: false,
        })
        .collect();
    s.h.input(InstanceInput::Event(EventInput::Status(Arc::new(lines))));
    s.h.tick();
}

fn bracers_6() -> [(u16, ItemInstance); 2] {
    [(0, held(1, BRACERS_6, 1)), (1, held(2, COMMON_SCROLL, 3))]
}

/// The pool write of a failed (`roll` FAILS) or successful attempt of the +6 bracers.
async fn attempt_with(events: &[(EventId, EventRunId)], roll: i32) -> ro_db::ItemTxnRecord {
    let mut s = smith_with(pool_content()).await;
    running(&mut s, events);
    s.set_items(&bracers_6());
    let job = s.attempt(&anvil(1, 0, &[1]), roll);
    s.answer(job, Ok(()))
}

#[tokio::test]
async fn a_failure_on_the_way_to_seven_during_the_new_year_pools_the_plus_one_form() {
    let record = attempt_with(&[(NEW_YEAR, RUN)], FAILS).await;
    assert_eq!(
        record.broken_pool,
        Some(BrokenPoolWrite::Pool(BrokenItem {
            run: RUN,
            broken_item_id: BRACERS_6.0,
            pool_item_id: BRACERS_1.0,
        }))
    );
    // The Gift of Reclamation keeps the item in the same transaction (K319).
    assert!(
        matches!(&record.recovery, Some(RecoveryWrite::Keep(kept)) if kept.len() == 1),
        "{:?}",
        record.recovery
    );
}

#[tokio::test]
async fn outside_the_new_year_or_after_a_success_nothing_is_pooled() {
    let outside = attempt_with(&[], FAILS).await;
    assert!(
        outside.recovery.is_some(),
        "vacuum guard: the failure destroyed the item"
    );
    assert_eq!(outside.broken_pool, None, "no event");
    let other = attempt_with(&[(OTHER_SEASON, EventRunId(5))], FAILS).await;
    assert_eq!(other.broken_pool, None, "another season");
    let success = attempt_with(&[(NEW_YEAR, RUN)], SUCCEEDS).await;
    assert_eq!(success.broken_pool, None, "a success breaks nothing");
}

/// K59: a test-shop item never leaves its owner. One that breaks on its way to +7 during the New Year is not pooled,
/// so no other player can draw it from a present box as a fresh, tradeable +1 (review items-1).
#[tokio::test]
async fn a_test_shop_item_that_breaks_during_the_new_year_is_not_pooled() {
    let mut s = smith_with(pool_content()).await;
    running(&mut s, &[(NEW_YEAR, RUN)]);
    let [(at, mut item), scroll] = bracers_6();
    item.is_test_shop_item = true;
    s.set_items(&[(at, item), scroll]);
    let job = s.attempt(&anvil(1, 0, &[1]), FAILS);
    let record = s.answer(job, Ok(()));
    assert!(
        record.ops.iter().any(|op| matches!(
            op,
            ItemOpRecord::Delete { serial, .. } if *serial == item.serial.0
        )),
        "vacuum guard: the failure destroyed the test-shop item: {:?}",
        record.ops
    );
    assert_eq!(record.broken_pool, None, "a test-shop item is not pooled");
}

/// A joined player with two present boxes in slot 0, the New Year running or not.
async fn boxes(new_year: bool) -> (Smith, mpsc::Receiver<PoolQuery>) {
    let (mut s, queries) = smith_with_pool(pool_content(), FIRST_SERIAL).await;
    if new_year {
        running(&mut s, &[(NEW_YEAR, RUN)]);
    }
    // The box is this file's content, not the shared upgrade items `held` reads; it has no duration.
    s.set_items(&[(0, ItemInstance::plain(ItemSerial(1), PRESENT_BOX, 2, 0))]);
    s.authorize();
    (s, queries)
}

/// The Fortune Teller's request of the box in slot 0, drawing `roll`.
fn open(s: &mut Smith, roll: i32) {
    s.dice.set_box(roll);
    s.send_social(&social::ServerExchangeItemRunParams {
        p_target_npc: Some(ObjectRef::new(0)),
        required_item_id: Some(PRESENT_BOX.0),
        required_slot: Some(0),
    });
    assert_eq!(s.dice.left(), 0, "the box drew one seed");
}

/// The items the record creates, as (item, pieces, duration, no rune: every socket closed and empty of value).
fn created(record: &ro_db::ItemTxnRecord) -> Vec<(i32, i32, i32, bool)> {
    record
        .ops
        .iter()
        .filter_map(|op| match op {
            ItemOpRecord::Create { item, .. } => Some((
                item.item_id,
                item.amount,
                item.duration,
                item.runes
                    .iter()
                    .all(|rune| !rune.is_open && rune.value == 0),
            )),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_box_on_the_ten_percent_gives_the_oldest_pooled_item_and_marks_it_drawn() {
    let (mut s, mut queries) = boxes(true).await;
    let mark = s.mark();
    open(&mut s, 10);
    let query = queries.try_recv().unwrap();
    assert_eq!(query.run, RUN, "the pool of the running occurrence");
    s.no_job();
    query
        .reply
        .send(Some(PooledItem {
            id: 41,
            pool_item_id: BRACERS_1.0,
        }))
        .unwrap();
    s.h.tick();
    let job = s.next_job();
    let record = s.answer(job, Ok(()));
    assert_eq!(
        record.broken_pool,
        Some(BrokenPoolWrite::Draw { id: 41 }),
        "marked drawn in the box's own transaction"
    );
    assert_eq!(
        created(&record),
        [(BRACERS_1.0, 1, BRACERS_DURATION, true)],
        "a fresh +1: one piece, its own duration, no runes"
    );
    assert_eq!(
        s.state(),
        [(0, 1, PRESENT_BOX.0, 1), (1, FIRST_SERIAL, BRACERS_1.0, 1)]
    );
    let results = s.social_calls::<social::ClientExchangeItemRunResultParams>(mark);
    let [result] = &results[..] else {
        panic!("one answer: {results:?}");
    };
    assert_eq!(result.result_code.unwrap_or(0), 0);
    let group = result.exchange_item_group.as_ref().unwrap();
    assert_eq!(
        (group.required_id, group.item_id),
        (PRESENT_BOX.0, BRACERS_1.0)
    );
    assert_eq!(group.droprate, 1_000, "10 % in ten-thousandths");
}

#[tokio::test]
async fn a_box_on_the_ninety_percent_gives_a_stocking_without_reading_the_pool() {
    let (mut s, mut queries) = boxes(true).await;
    open(&mut s, 11);
    let job = s.next_job();
    let record = s.answer(job, Ok(()));
    assert!(queries.try_recv().is_err(), "the pool is not read");
    assert_eq!(record.broken_pool, None);
    assert_eq!(created(&record), [(STOCKING.0, 1, 0, true)]);
}

#[tokio::test]
async fn an_empty_pool_gives_a_stocking() {
    let (mut s, mut queries) = boxes(true).await;
    open(&mut s, 1);
    let query = queries.try_recv().unwrap();
    query.reply.send(None).unwrap();
    s.h.tick();
    let job = s.next_job();
    let record = s.answer(job, Ok(()));
    assert_eq!(record.broken_pool, None);
    assert_eq!(created(&record), [(STOCKING.0, 1, 0, true)]);
}

#[tokio::test]
async fn outside_the_new_year_a_box_gives_a_stocking() {
    let (mut s, mut queries) = boxes(false).await;
    open(&mut s, 1);
    let job = s.next_job();
    let record = s.answer(job, Ok(()));
    assert!(queries.try_recv().is_err(), "no pool without the event");
    assert_eq!(created(&record), [(STOCKING.0, 1, 0, true)]);
}

/// The database refused the draw (another box drew the row first, `POOL_ITEM_TAKEN`): nothing changed, the box is
/// kept, and the wheel is answered with a refusal.
#[tokio::test]
async fn a_draw_the_database_refuses_keeps_the_box() {
    let (mut s, mut queries) = boxes(true).await;
    let mark = s.mark();
    open(&mut s, 3);
    let query = queries.try_recv().unwrap();
    query
        .reply
        .send(Some(PooledItem {
            id: 41,
            pool_item_id: BRACERS_1.0,
        }))
        .unwrap();
    s.h.tick();
    let job = s.next_job();
    let record = s.answer(job, Err(ItemTxnFailure::Conflict));
    assert_eq!(record.broken_pool, Some(BrokenPoolWrite::Draw { id: 41 }));
    assert_eq!(s.state(), [(0, 1, PRESENT_BOX.0, 2)], "the box is kept");
    let results = s.social_calls::<social::ClientExchangeItemRunResultParams>(mark);
    let [result] = &results[..] else {
        panic!("one answer: {results:?}");
    };
    assert_ne!(result.result_code.unwrap_or(0), 0, "a refusal");
}
