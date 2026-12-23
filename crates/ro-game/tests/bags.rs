//! The bags (plan Phase 4 Task 7; G-P3-41, G-P3-42): c2s `ServerBagProcess` operations 0..3, their
//! answer `ClinetBagProcess`, the refusal texts (s2c 0x27/0x15) and silences of the official
//! `ServerBagProcess_Impl` (`0x1457B52A0`, `docs/phase-4/re-bags.md`), the user's no-split and
//! no-merge rule, a bag taken off with items inside, item use and the 0x31 bag list. Driven through
//! the instance's tick with the simulated engine client (`common/remote.rs`): the player is the
//! harness's viewer, joined over UDP. The persistence handle has no writer: a test reads the queued
//! jobs and answers them itself.
//!
//! `ClinetBagProcess` was recorded on the client build 2026-12-17 (operations 2 and 3, 2026-12-22), whose
//! recording is no fixture; its codec round trip is `ro-protocol::udp_phase3` and its values are checked
//! here against that recording's values and the official handler's reads.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "bags/bag_to_bag.rs"]
mod bag_to_bag;
mod common;
#[path = "bags/expired_items.rs"]
mod expired_items;
#[path = "bags/expiry.rs"]
mod expiry;
#[path = "bags/held_back.rs"]
mod held_back;
#[path = "bags/into_bag.rs"]
mod into_bag;
#[path = "bags/lifecycle.rs"]
mod lifecycle;
#[path = "bags/limits.rs"]
mod limits;
#[path = "bags/merge.rs"]
mod merge;
#[path = "bags/out_of_bag.rs"]
mod out_of_bag;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "bags/wear.rs"]
mod wear;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::num::NonZeroUsize;
use std::sync::Arc;

use jiff::Timestamp;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use remote::{Harness, tuning};
use ro_content::{Content, Item, ItemBase};
use ro_game::equipment::equipment_slot;
use ro_game::item::{Container, CountingSerials, Inventory, ItemInstance, SlotRef};
use ro_game::persist::{ItemTxnJob, PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_protocol::enums::{EquipmentType, MmoBagInvOpr};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::{TcpMessage, facts, udp};
use ro_util::{Clock, Gold, ItemId, ItemSerial};
use tokio::sync::mpsc;
use ue_client::call;

/// Test items (not the real table) beside the three real bag expansions.
const POTION: ItemId = ItemId(389_010_000);
const ARROW: ItemId = ItemId(391_010_000);
const SWORD: ItemId = ItemId(120_010_041);
const BAG: ItemId = ItemId(700_011_001);
const MATERIAL_BAG: ItemId = ItemId(700_012_001);
const CRAFTED_BAG: ItemId = ItemId(700_013_001);
const POTION_WEIGHT: i32 = 2;
const SWORD_WEIGHT: i32 = 30;
/// A torso item with a maximum HP bonus.
const VEST: ItemId = ItemId(230_010_041);
const VEST_HEALTH: i32 = 400;
/// The bags' `Duration` (ITEMBASE: 720 for all three).
const BAG_HOURS: i32 = 720;
const MAX_WEIGHT: i32 = 500;
const CAP: Gold = Gold(1_000_000);

fn item(id: ItemId, countable: i32, weight: i32, duration: i32) -> Item {
    Item {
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
        duration,
        countable,
    }
}

fn base(id: ItemId) -> ItemBase {
    ItemBase {
        item_base_id: ItemId(id.0 / 1000 * 1000),
        extension_number: 0,
    }
}

fn content() -> Content {
    let mut builder = common::content_builder(common::dorion());
    for (id, countable, weight, duration) in [
        (POTION, 1, POTION_WEIGHT, 0),
        (ARROW, 1, 1, 0),
        (SWORD, 0, SWORD_WEIGHT, 100),
        (BAG, 0, 0, BAG_HOURS),
        (MATERIAL_BAG, 0, 0, BAG_HOURS),
        (CRAFTED_BAG, 0, 0, BAG_HOURS),
    ] {
        builder = builder
            .item(item(id, countable, weight, duration))
            .item_base(base(id));
    }
    let mut vest = item(VEST, 0, 10, 100);
    vest.maximum_health_bonus = VEST_HEALTH;
    vest.slot = 5;
    builder.item(vest).item_base(base(VEST)).build().unwrap()
}

pub fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

/// The bag slot `tab * 25 + slot`.
pub fn bag(tab: u16, slot: u16) -> SlotRef {
    SlotRef::new(Container::Bag, tab * 25 + slot).unwrap()
}

pub fn worn(slot: EquipmentType) -> SlotRef {
    equipment_slot(slot).unwrap()
}

pub fn potions(serial: i64, amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), POTION, amount, 0)
}

pub fn arrows(serial: i64, amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), ARROW, amount, 0)
}

pub fn sword(serial: i64) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), SWORD, 1, 100)
}

pub fn vest(serial: i64) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), VEST, 1, 100)
}

/// A bag expansion of `item` as it lies in the inventory (no expiry, `Duration` hours left).
pub fn expansion(serial: i64, item: ItemId) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), item, 1, BAG_HOURS)
}

/// A worn bag of `item` that expires at `end`.
pub fn worn_bag(serial: i64, item: ItemId, end: Timestamp) -> ItemInstance {
    ItemInstance {
        expires_at: Some(end),
        ..expansion(serial, item)
    }
}

/// `ServerBagProcess` as the client sends it.
pub fn request(
    opr: MmoBagInvOpr,
    tab: i32,
    source: i32,
    target: i32,
    amount: i32,
) -> pawn::ServerBagProcessParams {
    pawn::ServerBagProcessParams {
        opr: Some(opr),
        source_bag_tab: Some(tab),
        source_slot_index: Some(source),
        target_slot_index: Some(target),
        amount: Some(amount),
    }
}

/// The viewer of a joined harness on [`content`], its persistence jobs and its violation counters.
pub struct Wire {
    pub h: Harness,
    pawn: u32,
    jobs: mpsc::Receiver<PersistJob>,
    metrics: PrometheusHandle,
    pub content: Content,
}

/// A joined player without items, 100 gold.
pub async fn wire() -> Wire {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let h = Harness::new_using(
        remote::empty_setup(),
        &tuning(128, 0),
        Some(&recorder),
        move |deps| {
            deps.session.content = Arc::new(content());
            deps.persist = persist;
            deps.items.serials = Some(Box::new(CountingSerials::starting_at(5_000)));
            deps.items.gold_carry_cap = CAP;
        },
    )
    .await;
    let pawn = h.pawn_channel();
    let mut w = Wire {
        h,
        pawn,
        jobs,
        metrics,
        content: content(),
    };
    w.set_items(&[]);
    w.h.tcp.drain().await;
    w
}

impl Wire {
    pub fn player(&self) -> &Player {
        &self.h.instance.player(self.h.viewer).unwrap().player
    }

    /// The instance's time now.
    pub fn now(&self) -> Timestamp {
        Timestamp::from_millisecond(self.h.clock.unix_millis()).unwrap()
    }

    /// Replaces the player's items (and their weight) between ticks.
    pub fn set_items(&mut self, items: &[(SlotRef, ItemInstance)]) {
        let mut inventory = Inventory::new();
        for (at, held) in items {
            let stack = self.content.items.get(held.item).unwrap().is_stack();
            inventory.place(*at, *held, stack).unwrap();
        }
        let weight = i32::try_from(inventory.total_weight(&self.content.items).unwrap()).unwrap();
        let player = self.h.instance.player_mut(self.h.viewer).unwrap();
        player.inventory = inventory;
        player.weight.carried = weight;
        player.weight.maximum = MAX_WEIGHT;
        player.gold = Gold(100);
    }

    /// Every filled slot as (container, index, serial, item, amount).
    pub fn state(&self) -> Vec<(Container, u16, i64, i32, u32)> {
        self.player()
            .inventory
            .all()
            .map(|e| {
                (
                    e.at.container(),
                    e.at.index(),
                    e.item.serial.0,
                    e.item.item.0,
                    e.item.amount,
                )
            })
            .collect()
    }

    pub fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    /// The calls `R` the client got on its pawn after `mark`.
    pub fn calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.h.calls_since::<R>(mark, self.pawn)
    }

    /// The client calls `rpc` on its pawn (one tick).
    pub fn pawn_rpc<R: Rpc>(&mut self, rpc: &R) {
        let channel = self.pawn;
        let reliable = R::INFO.reliable.unwrap_or(true);
        let bunch = self.h.client.actor_calls(
            channel,
            reliable,
            &[call(rpc, &udp::MODULAR_PLAYER_CHARACTER_C)],
        );
        self.h.send(&[bunch]);
    }

    /// Sends `ServerBagProcess` and returns its `ClinetBagProcess` answers and refusal texts.
    pub async fn bag(
        &mut self,
        params: &pawn::ServerBagProcessParams,
    ) -> (Vec<pawn::ClinetBagProcessParams>, Vec<String>) {
        let mark = self.mark();
        self.pawn_rpc(params);
        let answers = self.calls::<pawn::ClinetBagProcessParams>(mark);
        (answers, texts(&self.h.tcp.drain().await))
    }

    pub fn next_job(&mut self) -> ItemTxnJob {
        match self.jobs.try_recv() {
            Ok(PersistJob::ItemTxn(job)) => job,
            other => panic!("expected an item transaction job, got {other:?}"),
        }
    }

    pub fn no_job(&mut self) {
        assert!(self.jobs.try_recv().is_err(), "no job is queued");
    }

    pub fn violations(&self, kind: &str) -> f64 {
        self.metrics
            .render()
            .lines()
            .find(|l| {
                l.starts_with("ro_violations_total") && l.contains(&format!("kind=\"{kind}\""))
            })
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0)
    }
}

/// One case of a refusal table: the items, then the request's tab, source, target and amount, the
/// texts expected and whether the request is a violation.
pub type Case = (
    Vec<(SlotRef, ItemInstance)>,
    i32,
    i32,
    i32,
    i32,
    Vec<String>,
    bool,
);

/// `ClinetBagProcess`'s four addressing values (an absent parameter is 0, the engine's send rule).
pub fn addressing(a: &pawn::ClinetBagProcessParams) -> (MmoBagInvOpr, i32, i32, i32) {
    (
        a.opr.unwrap_or(MmoBagInvOpr::BagToBag),
        a.source_bag_tab.unwrap_or(0),
        a.source_slot_index.unwrap_or(0),
        a.target_slot_index.unwrap_or(0),
    )
}

/// The bag of tab 0, worn and expiring in a day.
pub fn tab0_bag(w: &Wire) -> (SlotRef, ItemInstance) {
    let end = w.now() + jiff::SignedDuration::from_hours(24);
    (worn(EquipmentType::CospBag1), worn_bag(90, BAG, end))
}

/// The bag refusal texts among `msgs` (s2c 0x27/0x15 with the official arguments).
pub fn texts(msgs: &[TcpMessage]) -> Vec<String> {
    msgs.iter()
        .filter_map(|msg| match msg {
            TcpMessage::WriteLogFromServer(line) => {
                assert_eq!(
                    (
                        u8::from(line.message_type),
                        line.system_message_type,
                        line.reset_pvp,
                        line.log_window_type_group
                    ),
                    (16, 2, false, 2),
                    "ErrorMsg, Error, no PvP reset, the Item group (ServerBagProcess_Impl)"
                );
                Some(line.log_text.to_str().unwrap().to_owned())
            }
            _ => None,
        })
        .collect()
}

/// The text `fact` as the client gets it.
pub fn text(fact: &str) -> Vec<String> {
    vec![fact.to_owned()]
}

/// The bag process facts the tests name.
pub use facts::{
    UDP_BAG_TEXT_AMOUNT_NOT_EQUAL as AMOUNT_NOT_EQUAL, UDP_BAG_TEXT_BAD_ITEM as BAD_ITEM,
    UDP_BAG_TEXT_CRAFTED_EXPANSION_FULL as CRAFTED_FULL,
    UDP_BAG_TEXT_EXPANSION_FULL as EXPANSION_FULL,
    UDP_BAG_TEXT_INDEX_NOT_CORRECT as INDEX_NOT_CORRECT,
    UDP_BAG_TEXT_INVALID_ITEM_SLOT as INVALID_ITEM_SLOT,
    UDP_BAG_TEXT_ITEM_NOT_EQUAL as ITEM_NOT_EQUAL,
    UDP_BAG_TEXT_MATERIAL_EXPANSION_FULL as MATERIAL_FULL, UDP_BAG_TEXT_MAX_AMOUNT as MAX_AMOUNT,
    UDP_BAG_TEXT_ONLY_EMPTY_SLOT as ONLY_EMPTY_SLOT, UDP_BAG_TEXT_SLOT_ERROR as SLOT_ERROR,
    UDP_BAG_TEXT_STACKABLE_ONLY as STACKABLE_ONLY, UDP_BAG_TEXT_TOO_HEAVY as TOO_HEAVY,
    UDP_BAG_TEXT_UNKNOWN_EXPANSION as UNKNOWN_EXPANSION,
};
