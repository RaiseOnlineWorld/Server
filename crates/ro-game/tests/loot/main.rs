//! Drop and loot (plan Phase 3 Task 30; K51, K141, K145, K146; D-1, D-2, D-4; spec §11.4): the
//! ported loot bodies against `fpl` §5.7 and §7 (`ports.rs`), then the flow through the instance:
//! the drop at the death, the box as a `DropBox_C` dynamic actor, `TryToLootBox` /
//! `OpenLootContainer`, `LootItem` / the pick-up's Exchange / `DropItemSucces`, the box life, the
//! owner's window and the anti-dupe cases (`flow.rs`); the fixes of the review's first round: the
//! box of an empty list and the box life's bound (`boxes.rs`), the picked-up item's duration and
//! more anti-dupe cases (`pickups.rs`), the chest's room before its roll (`chests.rs`), the drop
//! caps' round trip with World (`caps.rs`); the loot range of K159 (`range.rs`); the Magical Looter's whole-box pick-up (`magic.rs`, Phase 4
//! Task 31); the pet's loot run (`pet.rs`, Phase 4 Task 13); the rare-drop announcement (`announce.rs`, K308 (5)). The instance runs hand-ticked with an
//! injected clock and a seeded RNG (R-ARCH-8); the wire records go through the simulated engine
//! client (`common/remote.rs`). Builder data only: the real snapshot has no drop chances yet (Task
//! 36). No database, no fixture.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../magic_types/rows.rs"]
#[allow(
    dead_code,
    reason = "the magic tests' rows; these tests use a pet's skill"
)]
mod rows;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[allow(
    dead_code,
    reason = "the combat tests' world; these tests use its content only"
)]
#[path = "../combat/world.rs"]
mod world;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod announce;
mod boxes;
mod caps;
mod chests;
mod flow;
mod helper;
mod magic;
mod one_reward;
mod party;
mod pet;
mod pickups;
mod ports;
mod range;
mod right_click;

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use ro_content::test_support::ContentBuilder;
use ro_content::{
    BoxMode, Content, DropRate, DropReward, DropSlotDef, Item, ItemBase, ItemDef, RuneLayout, Stat,
    ValueStatus,
};
use ro_game::instance::ActorIdRange;
use ro_game::item::CountingSerials;
use ro_game::loot::{LootBox, LootBoxId, LootSettings};
use ro_game::npc::{NpcConfig, NpcKey};
use ro_game::persist::{ItemTxnJob, PersistHandle, PersistJob};
use ro_game::player::AbnormalType;
use ro_game::zone::world_actors::ZoneSetup;
use ro_util::{Gold, ItemId, NpcId, ZoneId};
use tokio::sync::mpsc;

use crate::remote::{Harness, VIEWER, tuning};

/// The monster of the tests (`combat/world.rs`).
pub const MONSTER: NpcId = world::MONSTER;
/// A sword (a single item).
pub const SWORD: ItemId = ItemId(120_010_041);
/// A potion (a stack).
pub const POTION: ItemId = ItemId(389_010_000);
/// Arrows.
pub const ARROW: ItemId = ItemId(391_010_000);
/// A chest and its reward.
pub const CHEST: ItemId = ItemId(810_020_000);
/// The special item of the generator.
pub const SPECIAL: ItemId = ItemId(800_654_000);
/// The gold carry cap.
pub const CAP: Gold = Gold(2_100_000_000);

fn guessed<T>(value: T) -> Option<Stat<T>> {
    Some(Stat {
        value,
        status: ValueStatus::Guessed,
    })
}

fn item(id: ItemId, countable: i32, weight: i32) -> ItemDef {
    ItemDef::from_item(Item {
        item_id: id,
        extension_number: 0,
        name: String::new(),
        kind: 0,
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
        duration: 7500,
        countable,
    })
}

/// The test items (with their bases, so the client can reach them).
pub fn with_items(mut b: ContentBuilder) -> ContentBuilder {
    for (id, countable) in [
        (SWORD, 0),
        (POTION, 1),
        (ARROW, 1),
        (CHEST, 1),
        (SPECIAL, 0),
    ] {
        b = b
            .item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1000 * 1000),
                extension_number: 0,
            })
            .item_def(item(id, countable, 1));
    }
    b
}

/// Content of the items and whatever `f` adds (the pure tests).
pub fn item_content(f: impl FnOnce(ContentBuilder) -> ContentBuilder) -> Content {
    f(with_items(common::content_builder(common::dorion())))
        .build()
        .unwrap()
}

/// The loot settings of `content`.
pub fn settings(content: &Content) -> LootSettings {
    LootSettings::from_mechanics(&content.mechanics)
}

/// The monster's stat row: level 10, `money` 100, box mode `mode`.
pub fn loot_stat(mode: BoxMode, money: f32) -> ro_content::NpcStat {
    ro_content::NpcStat {
        money: guessed(money),
        box_mode: guessed(mode),
        ..world::stat(1500)
    }
}

/// The content of the flow: the combat monster 3 m east of the viewer with a shared box, `money`
/// 100, a table whose slot 0 always drops a potion, and what `f` adds.
pub fn content(f: impl FnOnce(ContentBuilder) -> ContentBuilder) -> ContentBuilder {
    let b = with_items(world::content_at(1500, VIEWER + Vec3::X * 300.0))
        .npc_stat(loot_stat(BoxMode::Shared, 100.0))
        .drop_link(MONSTER, MONSTER.0)
        .drop_slot(
            MONSTER.0,
            DropSlotDef {
                reward: DropReward::Item(POTION),
                rate: Some(DropRate(10_000)),
                rune_layout: RuneLayout::None,
            },
        );
    f(b)
}

/// The viewer joined over UDP, the monster spawned and in view; item serials from 5000; the
/// persistence queue is read by the test.
pub async fn harness(content: ContentBuilder) -> (Harness, NpcKey, mpsc::Receiver<PersistJob>) {
    harness_with(content, None).await
}

/// The malformed-packet violations counted so far.
pub fn malformed(metrics: &metrics_exporter_prometheus::PrometheusHandle) -> f64 {
    metrics
        .render()
        .lines()
        .find(|l| l.contains("ro_violations_total") && l.contains("kind=\"malformed_packet\""))
        .and_then(|l| l.rsplit(' ').next()?.parse().ok())
        .unwrap_or(0.0)
}

/// [`harness`] whose metrics go to `recorder`.
pub async fn harness_with(
    content: ContentBuilder,
    recorder: Option<&metrics_exporter_prometheus::PrometheusRecorder>,
) -> (Harness, NpcKey, mpsc::Receiver<PersistJob>) {
    let content = content.build().unwrap();
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(common::DORION),
        1,
        None,
        ActorIdRange {
            first: 257,
            last: 1023,
        },
        ActorIdRange {
            first: 1024,
            last: 4095,
        },
    )
    .unwrap();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let content = Arc::new(content);
    let mut h = Harness::new_entering(
        setup,
        &tuning(128, 0),
        recorder,
        move |deps| {
            deps.session.content = content;
            deps.persist = persist;
            deps.items.serials = Some(Box::new(CountingSerials::starting_at(5_000)));
            deps.items.gold_carry_cap = CAP;
        },
        None,
    )
    .await;
    h.instance.populate_zone_npcs(NpcConfig {
        max_per_instance: NonZeroU32::new(100).unwrap(),
    });
    h.clock.advance(world::FIRST_DELAY);
    h.update();
    {
        let viewer = h.instance.player_mut(h.viewer).unwrap();
        viewer.abnormal_type = AbnormalType::Normal;
        viewer.level = 10;
        viewer.weight.maximum = 5000;
    }
    let near: Vec<NpcKey> = h
        .instance
        .npcs()
        .iter()
        .filter(|(_, n)| n.unit.position.distance(VIEWER) < 1000.0)
        .map(|(k, _)| k)
        .collect();
    assert_eq!(near.len(), 1);
    let _ = h.tcp.drain().await;
    (h, near[0], jobs)
}

/// Runs acknowledged ticks `by` later.
pub fn later(h: &mut Harness, by: Duration) {
    h.clock.advance(by);
    h.ack();
}

/// The only loot box.
pub fn the_box(h: &Harness) -> (LootBoxId, LootBox) {
    let boxes: Vec<(LootBoxId, LootBox)> = h
        .instance
        .loot_boxes()
        .map(|(id, b)| (id, b.clone()))
        .collect();
    assert_eq!(boxes.len(), 1, "one box");
    boxes.into_iter().next().unwrap()
}

/// The next queued item transaction.
pub fn next_job(jobs: &mut mpsc::Receiver<PersistJob>) -> ItemTxnJob {
    match jobs.try_recv() {
        Ok(PersistJob::ItemTxn(job)) => job,
        other => panic!("expected an item transaction job, got {other:?}"),
    }
}
