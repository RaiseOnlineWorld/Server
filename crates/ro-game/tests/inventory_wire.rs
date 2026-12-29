//! The inventory on the wire (plan Phase 3 Task 19): the client's inventory requests (c2s 0x30,
//! `DestroyInventoryStack`, `InventorySortServer`, `InventoryYenileServer`, `AddDeleteItemLogCPP`,
//! `Server_ClearMyInventoryRequest`, the bag requests, c2s 0x12), the records that answer them,
//! the weight push (K99) and the consumables, driven through the instance's tick with the
//! simulated engine client (`common/remote.rs`): the player is the harness's viewer, a zone TCP
//! login joined over UDP. The persistence handle has no writer: a test reads the queued jobs and
//! answers them itself.
//!
//! Evidence: blockers.md R3-01 (2026-12-13 subsection), `official-session-mining.md` section 11.
//! The five official move answers of the session 2026-12-12 (frames 206492..207059) are compared
//! value by value in `official_move_answers_match_the_captured_records`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/never_sent.rs"]
mod unsent;
#[path = "common/zone_join.rs"]
mod zone_join;

use jiff::Timestamp;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use remote::{Harness, tuning};
use ro_bitstream::{BitReader, BitWriter};
use ro_content::{
    CastRange, Content, Item, ItemBase, MagicBase, MagicId, MagicServerSetting, RawCastTime,
    RawItemGroup, RawSuccessRate,
};
use ro_db::ItemOpRecord;
use ro_game::effect::Effect;
use ro_game::instance::{InstanceInput, LeaveReason};
use ro_game::item::wire::inventory_full;
use ro_game::item::{
    AmmoKind, Container, Counterpart, CountingSerials, EconomyReason, Exchange, Give, Inventory,
    ItemCall, ItemInstance, NewItem, Receive, SlotRef, TxnAction, TxnError, TxnId, TxnLimits,
    TxnNotice, TxnRequest, UseError, ammo, plan, use_for_magic, use_item,
};
use ro_game::persist::{ItemTxnJob, PersistHandle, PersistJob};
use ro_game::player::{Authority, Player};
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::{
    EGiveItemType, EItemDeleteOperationType, EItemDeleteType, EMagicEtcTypes, ERuinFlagType,
    ERuinLimitedSlotType, ERuinType, ItemFlag, MmoBagInvOpr, SkillMoral,
};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::{
    InventoryMoveStackResult, InventoryRefresh, ServerMoveInventoryStack, StatPairWeightReport,
};
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{Dir, FString, TcpMessage, decode_tcp, udp};
use ro_util::{Gold, ItemId, ItemSerial, NpcId};
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use ue_client::call;

#[path = "inventory_wire/exchanges.rs"]
mod exchanges;
#[path = "inventory_wire/moves.rs"]
mod moves;
#[path = "inventory_wire/records.rs"]
mod records;
#[path = "inventory_wire/requests.rs"]
mod requests;

// ---------------------------------------------------------------- content and set-up

/// Test items (not the real table): two stacks and a single item.
const POTION: ItemId = ItemId(389_010_000);
const ARROW: ItemId = ItemId(391_010_000);
const SWORD: ItemId = ItemId(120_010_041);
const POTION_WEIGHT: i32 = 2;
const SWORD_WEIGHT: i32 = 30;
/// The potion's magic (a test row: `required_item` is the potion).
const POTION_MAGIC: MagicId = MagicId(30_019_902);
/// The items of the five official moves (official session 2026-12-12, frames 206492..207059).
const OFFICIAL_ITEMS: [i32; 4] = [389_044_000, 389_020_000, 606_700_000, 389_030_000];
/// The stack maximum of the client (`inventory.stack_maximum`, R3-01).
const MAX_STACK: u32 = 9999;
const MAX_WEIGHT: i32 = 500;
const CAP: Gold = Gold(1_000_000);

fn item(id: ItemId, countable: i32, weight: i32) -> Item {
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
        duration: 0,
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
    let mut builder = common::content_builder(common::dorion())
        .item(item(POTION, 1, POTION_WEIGHT))
        .item(item(ARROW, 1, 1))
        .item(item(SWORD, 0, SWORD_WEIGHT))
        .item_base(base(POTION))
        .item_base(base(ARROW))
        .item_base(base(SWORD));
    for id in OFFICIAL_ITEMS {
        builder = builder
            .item(item(ItemId(id), 1, 1))
            .item_base(base(ItemId(id)));
    }
    builder.build().unwrap()
}

/// A magic that uses `required` up (the potion's), the other columns empty.
fn magic(required: Option<ItemId>) -> MagicBase {
    MagicBase {
        magic_id: POTION_MAGIC,
        english_name: String::new(),
        skill_page_id: 0,
        class: None,
        category: None,
        required_skill_points: 0,
        needs_unlock: false,
        mana_cost: 0,
        required_item: required,
        cast_time: RawCastTime(0.0),
        cooldown: Duration::ZERO,
        cast_range: CastRange::SelfOrWeapon,
        target: SkillMoral::MoralSelf,
        special_type: EMagicEtcTypes::None,
        first_effect_type: 3,
        second_effect_type: 0,
        success_rate: RawSuccessRate(100),
        item_group: RawItemGroup(9),
        setting: MagicServerSetting::default(),
    }
}

fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

fn potions(serial: i64, amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), POTION, amount, 0)
}

fn arrows(serial: i64, amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), ARROW, amount, 0)
}

fn sword(serial: i64) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), SWORD, 1, 100)
}

/// The viewer of a joined harness on [`content`], its persistence jobs and its violation
/// counters.
struct Wire {
    h: Harness,
    /// The player's pawn channel (kept: a disconnected player has no session to ask).
    pawn: u32,
    jobs: mpsc::Receiver<PersistJob>,
    metrics: PrometheusHandle,
    content: Content,
}

/// A joined player holding 40 potions in slot 0 and a sword in slot 1, 100 gold.
async fn wire() -> Wire {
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
    w.set_items(&[(0, potions(1, 40)), (1, sword(2))]);
    w.h.tcp.drain().await;
    w
}

impl Wire {
    fn player(&self) -> &Player {
        &self.h.instance.player(self.h.viewer).unwrap().player
    }

    /// Replaces the player's items (and their weight) between ticks.
    fn set_items(&mut self, items: &[(u16, ItemInstance)]) {
        let mut inventory = Inventory::new();
        for (index, held) in items {
            let stack = self.content.items.get(held.item).unwrap().is_stack();
            inventory.place(inv(*index), *held, stack).unwrap();
        }
        let weight = i32::try_from(inventory.total_weight(&self.content.items).unwrap()).unwrap();
        let player = self.h.instance.player_mut(self.h.viewer).unwrap();
        player.inventory = inventory;
        player.weight.carried = weight;
        player.weight.maximum = MAX_WEIGHT;
        player.gold = Gold(100);
    }

    /// The inventory as (slot, serial, item, amount).
    fn state(&self) -> Vec<(u16, i64, i32, u32)> {
        self.player()
            .inventory
            .iter(Container::Inventory)
            .map(|(at, item)| (at.index(), item.serial.0, item.item.0, item.amount))
            .collect()
    }

    fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    /// The calls `R` the client got on its pawn after `mark`.
    fn calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.h.calls_since::<R>(mark, self.pawn)
    }

    /// The client calls `rpc` on its pawn (one tick).
    fn pawn_rpc<R: Rpc>(&mut self, rpc: &R) {
        let channel = self.pawn;
        let reliable = R::INFO.reliable.unwrap_or(true);
        let bunch = self.h.client.actor_calls(
            channel,
            reliable,
            &[call(rpc, &udp::MODULAR_PLAYER_CHARACTER_C)],
        );
        self.h.send(&[bunch]);
    }

    /// The client calls `rpc` on its controller's `SocialSystemComponent` (one tick).
    fn social_rpc<R: Rpc>(&mut self, rpc: &R) {
        let pc = self.h.session().actor_ids().unwrap().controller;
        let target = ContentObject::ClientSubObject(ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
                path: Some(ObjectPath {
                    outer: ObjectRef::new(pc.0),
                    name: FString::new("SocialSystemComponent"),
                    network_checksum: udp::SOCIAL_SYSTEM_COMPONENT_C.checksum,
                }),
            })),
        });
        let channel = self.h.pc_channel();
        let bunch = self.h.client.object_calls(
            channel,
            &target,
            &[call(rpc, &udp::SOCIAL_SYSTEM_COMPONENT_C)],
        );
        self.h.send(&[bunch]);
    }

    /// Applies `effects` and runs a tick that writes their records.
    fn apply(&mut self, effects: Vec<Effect>) {
        let mut effects = effects;
        self.h.instance.apply(&mut effects);
        self.h.tick();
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

    fn limits(&self) -> TxnLimits {
        self.h.instance.txn_limits(self.h.viewer).unwrap()
    }

    /// Plans `action` against the player now and starts it with `notice`.
    fn start(&mut self, action: TxnAction, notice: TxnNotice) {
        let player = self.player();
        let txn = plan(
            &player.inventory,
            player.gold,
            &self.content.items,
            &self.limits(),
            TxnRequest {
                id: TxnId::DRAFT,
                character: player.character,
                action,
            },
        )
        .unwrap();
        let viewer = self.h.viewer;
        self.apply(vec![Effect::ItemTxnNoticed {
            player: viewer,
            txn,
            notice,
        }]);
    }
}

fn move_msg(new: i32, old: i32) -> TcpMessage {
    TcpMessage::ServerMoveInventoryStack(ServerMoveInventoryStack {
        new_slot_index: new,
        old_slot_index: old,
    })
}

fn move_results(msgs: &[TcpMessage]) -> Vec<InventoryMoveStackResult> {
    msgs.iter()
        .filter_map(|msg| match msg {
            TcpMessage::InventoryMoveStackResult(r) => Some(r.clone()),
            _ => None,
        })
        .collect()
}

fn weight_pushes(msgs: &[TcpMessage]) -> Vec<(u32, u32)> {
    msgs.iter()
        .filter_map(|msg| match msg {
            TcpMessage::ItemWeightUpdate(w) => Some((w.item_weight, w.max_weight)),
            _ => None,
        })
        .collect()
}

/// A sale of `count` pieces of the slot `at` for `price` to an NPC (an exchange).
fn sell(at: SlotRef, count: u32, price: i64) -> TxnAction {
    TxnAction::Exchange(Exchange {
        receive: Vec::new(),
        give: vec![Give { at, count }],
        gold_delta: price,
        reason: EconomyReason::ItemRemoval(EItemDeleteOperationType::DeleteOperationNpcSelling),
        counterpart: Counterpart::Npc(NpcId(7)),
    })
}

/// A purchase of `what` for `price` from an NPC (an exchange).
fn buy(what: NewItem, price: i64) -> TxnAction {
    TxnAction::Exchange(Exchange {
        receive: vec![Receive::New(what)],
        give: Vec::new(),
        gold_delta: -price,
        reason: EconomyReason::ItemGain(EGiveItemType::NpcShop),
        counterpart: Counterpart::Npc(NpcId(7)),
    })
}

/// A `tracing` writer that keeps every line (the instance logs on the test's thread).
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }

    fn lines(&self, text: &str) -> Vec<String> {
        self.text()
            .lines()
            .filter(|l| l.contains(text))
            .map(str::to_owned)
            .collect()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn capture_logs() -> (Captured, tracing::subscriber::DefaultGuard) {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    (captured, tracing::subscriber::set_default(subscriber))
}
