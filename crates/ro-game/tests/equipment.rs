//! Equipment (plan Phase 3 Task 22): the durability wear and the repair price against their
//! specifications, the equip rules, and the equip, unequip and repair requests end to end through
//! the instance's tick with the simulated engine client (`common/remote.rs`; the persistence handle
//! has no writer, a test answers the queued jobs itself). The recalc is `recalc.rs`, the captured
//! durability records `equipment_golden.rs`. The appearance requests (Phase 4 Task 31) are
//! `equipment/appearance.rs`.
//!
//! Sources: `docs/phase-3/formulas-skill-damage.md` (`fsd`) §8 (wear);
//! `docs/phase-3/formulas-progression-loot.md` (`fpl`) §6.4 (repair price);
//! `official-session-mining.md` §1, §2, §11 (the equip frames).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;
#[path = "common/item_rows.rs"]
mod item_rows;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

#[path = "equipment/hands.rs"]
mod hands;

use std::num::NonZeroUsize;
use std::sync::Arc;

use item_rows::{def, equip_at, instance};
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use remote::{Harness, tuning};
use ro_content::{Content, ItemBase, ItemDef, Race};
use ro_db::ItemOpRecord;
use ro_game::effect::Effect;
use ro_game::equipment::{
    self, DurabilityChange, EquipRefusal, Restore, WearKind, repair_price, restore, wear,
    wear_amount,
};
use ro_game::item::{
    Container, CountingSerials, Inventory, ItemInstance, SlotRef, TxnAction, TxnError, TxnId,
    TxnLimits, TxnRequest, plan,
};
use ro_game::persist::{ItemTxnJob, PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_game::player::stats::Requirement;
use ro_protocol::enums::EquipmentType;
use ro_protocol::tcp::{
    ActorSelfSetupComplete, EquipItemResult, ItemDurabilityUpdateActor, ItemDurabilityUpdateSelf,
    SendEquipItem, SendUnequipItem, UnequipItemResult,
};
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use ro_util::{Gold, ItemId, ItemSerial};
use tokio::sync::mpsc;

#[path = "equipment/appearance.rs"]
mod appearance;
#[path = "equipment/equip.rs"]
mod equip;
#[path = "equipment/records.rs"]
mod records;
#[path = "equipment/repair.rs"]
mod repair;
#[path = "equipment/rules.rs"]
mod rules;

// ================================================================================ on the wire

const SWORD: ItemId = ItemId(120_010_041);
const RING: ItemId = ItemId(330_150_025);
const CAPE: ItemId = ItemId(910_000_000);
const SWORD_WEIGHT: i32 = 30;
const CAP: Gold = Gold(2_100_000_000);

fn sword_row() -> ItemDef {
    def(SWORD.0, |d| {
        d.item.kind = 21;
        d.item.slot = 1;
        d.item.weight = SWORD_WEIGHT;
        d.item.duration = 1000;
        d.damage = 20;
        d.item.maximum_health_bonus = 50;
        d.item.strength_bonus = 5;
        d.buy_price = Gold(38_400);
    })
}

fn ring_row() -> ItemDef {
    def(RING.0, |d| {
        d.item.slot = 12;
        d.item.weight = 1;
        d.item.maximum_mana_bonus = 40;
    })
}

/// An item whose slot code has no verified mapping (a regalia, code 121: the badge and bangle codes
/// 121..=125 are observed as a group, not per code).
fn cape_row() -> ItemDef {
    def(CAPE.0, |d| {
        d.item.slot = 121;
        d.item.weight = 1;
    })
}

/// A single item of the `Kind` `kind` with a maximum duration and a price, as the sword's.
fn row_of_kind(kind: i32) -> ItemDef {
    def(KIND_BASE + kind * 1000, |d| {
        d.item.kind = kind;
        d.item.weight = 1;
        d.item.duration = 1000;
        d.buy_price = Gold(38_400);
    })
}

/// Item numbers of [`row_of_kind`].
const KIND_BASE: i32 = 800_000_000;
/// Kinds an NPC repairs beside those `ItemRepair` refuses (0x14579BCF0).
const KINDS: [i32; 9] = [252, 255, 91, 92, 93, 94, 90, 95, 210];

fn wire_content() -> Content {
    let mut builder = common::content_builder(common::dorion());
    for d in [sword_row(), ring_row(), cape_row()]
        .into_iter()
        .chain(KINDS.map(row_of_kind))
        .chain(hands::rows())
    {
        let base = ItemBase {
            item_base_id: ItemId(d.item.item_id.0 / 1000 * 1000),
            extension_number: 0,
        };
        builder = builder.item_def(d).item_base(base);
    }
    builder.build().unwrap()
}

fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

/// The viewer of a joined harness (a level-1 Warlord) holding the sword in inventory slot 1 and
/// the ring in slot 2, 100 000 gold.
struct Wire {
    h: Harness,
    jobs: mpsc::Receiver<PersistJob>,
    metrics: PrometheusHandle,
    content: Arc<Content>,
}

async fn wire_with(permissive: bool) -> Wire {
    wire_at(remote::empty_setup(), permissive).await
}

/// [`wire_with`] in the zone `setup` (Dorion's level with its two placed NPCs:
/// `remote::level_setup`).
async fn wire_at(setup: ro_game::zone::world_actors::ZoneSetup, permissive: bool) -> Wire {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let content = Arc::new(wire_content());
    let shared = Arc::clone(&content);
    let h = Harness::new_using(setup, &tuning(128, 0), Some(&recorder), move |deps| {
        deps.session.content = shared;
        deps.persist = persist;
        deps.items.serials = Some(Box::new(CountingSerials::starting_at(5_000)));
        deps.items.gold_carry_cap = CAP;
        deps.items.permissive_equip = permissive;
    })
    .await;
    let mut w = Wire {
        h,
        jobs,
        metrics,
        content,
    };
    w.set_items(&[
        (inv(1), ItemInstance::plain(ItemSerial(1), SWORD, 1, 900)),
        (inv(2), ItemInstance::plain(ItemSerial(2), RING, 1, 1)),
        (inv(3), ItemInstance::plain(ItemSerial(3), CAPE, 1, 1)),
    ]);
    w.h.tcp.drain().await;
    w
}

async fn wire() -> Wire {
    wire_with(false).await
}

impl Wire {
    fn player(&self) -> &Player {
        &self.h.instance.player(self.h.viewer).unwrap().player
    }

    /// Replaces the player's items between ticks and refreshes its stats.
    fn set_items(&mut self, items: &[(SlotRef, ItemInstance)]) {
        let mut inventory = Inventory::new();
        for (at, held) in items {
            inventory.place(*at, *held, false).unwrap();
        }
        let content = Arc::clone(&self.content);
        let player = self.h.instance.player_mut(self.h.viewer).unwrap();
        player.inventory = inventory;
        player.weight.carried =
            i32::try_from(player.inventory.total_weight(&content.items).unwrap()).unwrap();
        player.gold = Gold(100_000);
        player.refresh_stats(&content, 0).unwrap();
        player.unit.health = player.unit.max_health;
        player.unit.mana = player.unit.max_mana;
    }

    fn worn(&self) -> Vec<(u16, i32)> {
        self.player()
            .inventory
            .iter(Container::Equipment)
            .map(|(at, item)| (at.index(), item.item.0))
            .collect()
    }

    fn held(&self) -> Vec<(u16, i32)> {
        self.player()
            .inventory
            .iter(Container::Inventory)
            .map(|(at, item)| (at.index(), item.item.0))
            .collect()
    }

    fn next_job(&mut self) -> ItemTxnJob {
        match self.jobs.try_recv() {
            Ok(PersistJob::ItemTxn(job)) => job,
            other => panic!("expected an item transaction job, got {other:?}"),
        }
    }

    fn no_job(&mut self) {
        assert!(self.jobs.try_recv().is_err(), "no job is queued");
    }

    fn violations(&self, kind: &str) -> f64 {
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

    fn equip(&mut self, index: i32, equip_type: EquipmentType) {
        self.h.send_tcp(TcpMessage::SendEquipItem(SendEquipItem {
            inv_index: index,
            equip_type,
        }));
    }

    fn unequip(&mut self, item: ItemId, slot: EquipmentType) {
        self.h
            .send_tcp(TcpMessage::SendUnequipItem(SendUnequipItem {
                item_id: item.0,
                equip_slot_type: slot,
            }));
    }
}

/// The names of the records in order.
fn kinds(msgs: &[TcpMessage]) -> Vec<&'static str> {
    msgs.iter()
        .map(|m| match m {
            TcpMessage::ItemWeightUpdate(_) => "0x12",
            TcpMessage::EquipItemVisualMulticast(_) => "0x29/0x02",
            TcpMessage::EquipItemResult(_) => "0x29/0x01",
            TcpMessage::UnequipItemResult(_) => "0x29/0x03",
            TcpMessage::PartyMemberHpUpdate(_) => "0x08/0x00",
            TcpMessage::PartyMemberMpUpdate(_) => "0x08/0x01",
            TcpMessage::CharStateAttrDelta(_) => "0x13/0x02",
            TcpMessage::ItemDurabilityUpdateSelf(_) => "0x34/0x00",
            _ => "other",
        })
        .collect()
}

fn equip_results(msgs: &[TcpMessage]) -> Vec<EquipItemResult> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::EquipItemResult(r) => Some(r.clone()),
            _ => None,
        })
        .collect()
}

/// A purchase of a ring from an NPC for `gold_delta`, applied and left waiting for its commit:
/// its job is returned unanswered.
fn pending_purchase(w: &mut Wire, gold_delta: i64) -> ItemTxnJob {
    let txn = purchase(w, gold_delta);
    let viewer = w.h.viewer;
    let mut effects = vec![Effect::ItemTxn {
        player: viewer,
        txn,
    }];
    w.h.instance.apply(&mut effects);
    w.h.tick();
    let pending = w.next_job();
    assert!(
        w.player().has_pending_txn(),
        "vacuum guard: an exchange waits"
    );
    pending
}

/// The planned purchase of a ring from an NPC for `gold_delta` (an Exchange).
fn purchase(w: &Wire, gold_delta: i64) -> ro_game::item::ItemTxn {
    let player = w.player().clone();
    plan(
        &player.inventory,
        player.gold,
        &w.content.items,
        &w.h.instance.txn_limits(w.h.viewer).unwrap(),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(ro_game::item::Exchange {
                receive: vec![ro_game::item::Receive::New(ro_game::item::NewItem::plain(
                    RING, 1, 1,
                ))],
                give: Vec::new(),
                gold_delta,
                reason: ro_game::item::EconomyReason::ItemGain(
                    ro_protocol::enums::EGiveItemType::NpcShop,
                ),
                counterpart: ro_game::item::Counterpart::Npc(ro_util::NpcId(7)),
            }),
        },
    )
    .unwrap()
}
