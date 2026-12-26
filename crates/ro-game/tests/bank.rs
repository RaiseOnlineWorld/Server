//! The bank of the account (plan Phase 4 Task 8; K57, K132 Q2; spec 11.4): c2s `ServerBankaIslem` and
//! `BankaGoldIslemServer`, their answers, the refusal texts (s2c 0x27/0x15) and silences of the official
//! handlers (`docs/phase-4/re-bank.md`), the splits and merges the user allows here alone, and the 0x31
//! bank list. Driven through the instance's tick with the simulated engine client
//! (`common/remote.rs`): the player is the harness's viewer, joined over UDP, standing 5 m from a
//! banker. The persistence handle has no writer: a test reads the queued jobs and answers them itself.
//!
//! No bank record was captured (the official sessions never open a bank), so there is no byte golden;
//! the codec round trip is `ro-protocol::udp_phase3` (`bank.rs`) and the values are checked here against the
//! official handlers' reads.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;
#[path = "bank/deposit.rs"]
mod deposit;
#[path = "bank/equipment_info.rs"]
mod equipment_info;
#[path = "bank/gates.rs"]
mod gates;
#[path = "bank/gold.rs"]
mod gold;
#[path = "bank/jail.rs"]
mod jail;
#[path = "bank/lifecycle.rs"]
mod lifecycle;
#[path = "common/log_lines.rs"]
mod log_lines;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "bank/unsent.rs"]
mod unsent;
#[path = "bank/web_shop.rs"]
mod web_shop;
#[path = "bank/withdraw.rs"]
mod withdraw;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::num::NonZeroUsize;
use std::sync::Arc;

use glam::Vec3;
use jiff::Timestamp;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use remote::{Harness, VIEWER, placed, tuning};
use ro_content::{Content, Item, ItemBase, LevelActor, NpcInitSeed};
use ro_db::ItemTxnRecord;
use ro_game::item::{Container, CountingSerials, Inventory, ItemInstance, ItemTxnFailure, SlotRef};
use ro_game::persist::{ItemTxnJob, PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::enums::{EBankaServer, ItemFlag};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::InventorySlotInfo;
use ro_protocol::ue::ObjectRef;
use ro_protocol::wire_dump::WireDump;
use ro_protocol::{TcpMessage, udp};
use ro_util::{Clock, Gold, ItemId, ItemSerial, NpcId, ZoneId};
use tokio::sync::mpsc;
use ue_client::call;

/// Test items (not the real table).
const POTION: ItemId = ItemId(389_010_000);
const ARROW: ItemId = ItemId(391_010_000);
const SWORD: ItemId = ItemId(120_010_041);
/// The scroll a look at another player's equipment uses up (`/playerinfo`): the real item of client 17.0.0,
/// with its kind (100) and weight (1) of that build's row.
const WATCHER: ItemId = ro_game::instance::EQUIPMENT_VIEW_COUPON;
const WATCHER_KIND: i32 = 100;
/// A costume: the one item kind (252) the bank takes with a time limit.
const CAPE: ItemId = ItemId(810_431_000);
const COSTUME_KIND: i32 = 252;
const POTION_WEIGHT: i32 = 2;
const SWORD_WEIGHT: i32 = 30;
const MAX_WEIGHT: i32 = 500;
/// `GoldCarryCap` of the content.
const CAP: Gold = Gold(2_100_000_000);
/// The most pieces a stack holds (`inventory.stack_maximum`).
const MAX_STACK: u32 = 9999;

/// The banker, 5 m east of the viewer, and a quest NPC beside it.
const BANKER: &str = "ProteanBanka2";
const BANKER_NPC: i32 = 9029;
const BANKER_AT: Vec3 = Vec3::new(VIEWER.x + 500.0, VIEWER.y, VIEWER.z);
const QUEST: &str = "AgathaQuest";
const QUEST_NPC: i32 = 7114;

fn item(id: ItemId, countable: i32, weight: i32, duration: i32, kind: i32) -> Item {
    Item {
        item_id: id,
        extension_number: 0,
        name: String::new(),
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

fn content() -> Content {
    // Exile Island as a zone of its own (`jail.rs`: the jail's rules go by its zone); its instance in these
    // tests runs Dorion's level (`at_the_bank_in`). The island gets no level row: a level loaded by two
    // zones makes a same-zone gate destination of it ambiguous, which the content refuses (G-Q-66), and
    // the gate's place falls back to `jail::GATE_CM`.
    let island = ro_content::ZoneDefinition {
        zone_id: ro_game::jail::JAIL_ZONE,
        zone_name: "Exile Island".to_owned(),
        ..common::dorion()
    };
    let mut builder = common::content_builder(common::dorion()).zone(island);
    for (id, countable, weight, duration, kind) in [
        (POTION, 1, POTION_WEIGHT, 0, 97),
        (ARROW, 1, 0, 0, 0),
        (SWORD, 0, SWORD_WEIGHT, 100, 21),
        (CAPE, 0, 0, 0, COSTUME_KIND),
        (WATCHER, 1, 1, 0, WATCHER_KIND),
    ] {
        builder = builder
            .item(item(id, countable, weight, duration, kind))
            .item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1000 * 1000),
                extension_number: 0,
            });
    }
    builder
        .level_actor(
            common::DORION_LEVEL,
            placed(BANKER, udp::NPC_C.name, Some(BANKER_NPC), BANKER_AT),
        )
        .level_actor(
            common::DORION_LEVEL,
            placed(QUEST, udp::NPC_C.name, Some(QUEST_NPC), BANKER_AT),
        )
        .level_actor(
            common::DORION_LEVEL,
            LevelActor {
                placement: None,
                ..placed(
                    remote::WORLD_SETTINGS,
                    udp::WORLD_SETTINGS.name,
                    None,
                    Vec3::ZERO,
                )
            },
        )
        .npc_init_seed(NpcInitSeed {
            npc_id: NpcId(BANKER_NPC),
            npc_type: 31,
            ..remote::npc_seed(QUEST_NPC)
        })
        .npc_init_seed(remote::npc_seed(QUEST_NPC))
        .cash_shop_product(web_shop::potions_product())
        .cash_shop_product(web_shop::elmorad_sword_product())
        .cash_shop_product(web_shop::bound_products()[0].clone())
        .cash_shop_product(web_shop::bound_products()[1].clone())
        .cash_shop_product(web_shop::bound_products()[2].clone())
        .cash_shop_product(web_shop::bound_products()[3].clone())
        .cash_shop_product(web_shop::unsold_products()[0].clone())
        .cash_shop_product(web_shop::unsold_products()[1].clone())
        .cash_shop_product(web_shop::xp_premium_product())
        .cash_shop_product(web_shop::xp_premium_for_points())
        .cash_shop_product(web_shop::elite_product())
        .cash_shop_product(web_shop::ap_product())
        .cash_shop_product(web_shop::coin_product())
        .cash_shop_product(web_shop::ap_stock_product())
        .cash_shop_product(web_shop::coin_stock_product())
        .with_premiums()
        .build()
        .unwrap()
}

fn setup() -> ZoneSetup {
    ZoneSetup::from_content(
        &content(),
        ZoneId(common::DORION),
        1,
        None,
        remote::NPC_IDS,
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap()
}

pub fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

pub fn bank(index: u16) -> SlotRef {
    SlotRef::new(Container::Bank, index).unwrap()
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

pub fn cape(serial: i64) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), CAPE, 1, 0)
}

pub fn flagged(item: ItemInstance, flag: ItemFlag) -> ItemInstance {
    ItemInstance { flag, ..item }
}

/// (container, index, serial, item, amount) of a filled slot.
pub type Held = (Container, u16, i64, i32, u32);

/// `ServerBankaIslem(Type, BankSlotIndex, TargetSlot, Amount)` at the banker.
pub type Ask = (EBankaServer, i32, i32, i32);
pub use EBankaServer::{
    BankaToBanka as SWAP, BankaToInventory as WITHDRAW, InventoryToBanka as DEPOSIT,
};

/// The viewer of a joined harness on [`content`], its persistence jobs and its violation counters.
pub struct Bank {
    pub h: Harness,
    pawn: u32,
    jobs: mpsc::Receiver<PersistJob>,
    metrics: PrometheusHandle,
    pub content: Content,
}

/// A joined player without items, 100 gold in the hands and 0 in the bank.
pub async fn at_the_bank() -> Bank {
    at_the_bank_logged(WireDump::off()).await
}

/// [`at_the_bank`] with the development wire log `wire`.
pub async fn at_the_bank_logged(wire: WireDump) -> Bank {
    at_the_bank_in(ZoneId(common::DORION), wire).await
}

/// [`at_the_bank`] in an instance of `zone` with the same level.
pub async fn at_the_bank_in(zone: ZoneId, wire: WireDump) -> Bank {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let mut setup = setup();
    setup.zone = zone;
    let h = Harness::new_using(setup, &tuning(128, 0), Some(&recorder), move |deps| {
        deps.session.content = Arc::new(content());
        deps.persist = persist;
        deps.items.serials = Some(Box::new(CountingSerials::starting_at(5_000)));
        deps.items.gold_carry_cap = CAP;
        deps.items.shop_key = Some(web_shop::key());
        deps.session.wire = wire;
    })
    .await;
    let pawn = h.pawn_channel();
    let mut b = Bank {
        h,
        pawn,
        jobs,
        metrics,
        content: content(),
    };
    b.set_items(&[]);
    b.h.tcp.drain().await;
    b
}

impl Bank {
    pub fn player(&self) -> &Player {
        &self.h.instance.player(self.h.viewer).unwrap().player
    }

    pub fn player_mut(&mut self) -> &mut Player {
        self.h.instance.player_mut(self.h.viewer).unwrap()
    }

    pub fn now(&self) -> Timestamp {
        Timestamp::from_millisecond(self.h.clock.unix_millis()).unwrap()
    }

    /// Replaces the player's items and their weight between ticks; 100 gold in the hands.
    pub fn set_items(&mut self, items: &[(SlotRef, ItemInstance)]) {
        let mut inventory = Inventory::new();
        for (at, held) in items {
            let stack = self.content.items.get(held.item).unwrap().is_stack();
            inventory.place(*at, *held, stack).unwrap();
        }
        let weight = i32::try_from(inventory.total_weight(&self.content.items).unwrap()).unwrap();
        let player = self.player_mut();
        player.inventory = inventory;
        player.weight.carried = weight;
        player.weight.maximum = MAX_WEIGHT;
        player.gold = Gold(100);
    }

    /// `by` goes by, a second at a time with one tick each.
    pub fn pass(&mut self, by: std::time::Duration) {
        for _ in 0..by.as_secs() {
            self.h.clock.advance(std::time::Duration::from_secs(1));
            self.h.tick();
        }
    }

    pub fn state(&self) -> Vec<Held> {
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

    pub fn calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.h.calls_since::<R>(mark, self.pawn)
    }

    /// The NetGUID of the level actor `name` in the instance's cache.
    pub fn npc(&self, name: &str) -> ObjectRef {
        // Its NetGUID: a dynamic one where the build spawns the level's NPCs (client 17.0.0).
        let zone = self.h.instance.zone().unwrap();
        let guid = zone
            .level_actor_guid(name)
            .unwrap_or_else(|| panic!("{name} is not in the cache"));
        ObjectRef::new(guid.0)
    }

    /// The client calls `rpc` on its pawn (one tick).
    pub fn pawn_rpc<R: Rpc>(&mut self, rpc: &R) {
        let reliable = R::INFO.reliable.unwrap_or(true);
        let bunch = self.h.client.actor_calls(
            self.pawn,
            reliable,
            &[call(rpc, &udp::MODULAR_PLAYER_CHARACTER_C)],
        );
        self.h.send(&[bunch]);
    }

    /// Sends `ask` at the NPC `npc` (one tick) and returns the refusal texts of the tick.
    pub async fn ask_at(&mut self, npc: ObjectRef, ask: Ask) -> Vec<String> {
        let (operation, bank_slot, target_slot, amount) = ask;
        self.pawn_rpc(&pawn::ServerBankaIslemParams {
            npc: Some(npc),
            banka_server: Some(operation),
            bank_slot_index: Some(bank_slot),
            target_slot: Some(target_slot),
            amount: Some(amount),
        });
        texts(&self.h.tcp.drain().await)
    }

    pub async fn ask(&mut self, ask: Ask) -> Vec<String> {
        let npc = self.npc(BANKER);
        self.ask_at(npc, ask).await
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

    /// Answers the next job with `answer`, runs a tick and returns the job's record.
    pub fn answer(&mut self, answer: Result<(), ItemTxnFailure>) -> ItemTxnRecord {
        let job = self.next_job();
        job.done.send(answer).unwrap();
        self.h.tick();
        job.record
    }

    /// Sends `ask`, checks that nothing changed before the commit, commits it and returns its record
    /// and its one answer.
    pub async fn carried_out(
        &mut self,
        ask: Ask,
    ) -> (ItemTxnRecord, pawn::SendClinetBankaIslemParams) {
        let (before, mark) = (self.state(), self.mark());
        assert_eq!(self.ask(ask).await, Vec::<String>::new(), "{ask:?} refused");
        assert_eq!(self.state(), before, "{ask:?} applied before its commit");
        assert!(
            self.calls::<pawn::SendClinetBankaIslemParams>(mark)
                .is_empty(),
            "{ask:?} answered before its commit"
        );
        let record = self.answer(Ok(()));
        let answers = self.calls::<pawn::SendClinetBankaIslemParams>(mark);
        let [answer] = &answers[..] else {
            panic!("one answer to {ask:?}: {answers:?}");
        };
        (record, answer.clone())
    }

    /// Sends `ask` and checks that it changes, queues and answers nothing but `expected`.
    pub async fn refused(&mut self, ask: Ask, expected: Option<&str>) {
        let (before, mark) = (self.state(), self.mark());
        let texts = self.ask(ask).await;
        assert_eq!(
            texts,
            expected.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "{ask:?}"
        );
        assert_eq!(self.state(), before, "{ask:?}");
        self.no_job();
        assert!(
            self.calls::<pawn::SendClinetBankaIslemParams>(mark)
                .is_empty(),
            "{ask:?}: a refusal has no record"
        );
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

/// What an answer says: type, bank slot, other slot, and (item, amount, serial) of both records (an
/// absent parameter is 0, the engine's send rule).
pub type Told = (EBankaServer, i32, i32, (i32, i32, i64), (i32, i32, i64));

pub fn told(answer: &pawn::SendClinetBankaIslemParams) -> Told {
    let record = |slot: &Option<InventorySlotInfo>| {
        let slot = slot.as_ref().unwrap();
        (slot.item_num, slot.amount, slot.serial_num)
    };
    (
        answer.banka_server.unwrap_or(WITHDRAW),
        answer.bank_slot_index.unwrap_or(0),
        answer.target_slot.unwrap_or(0),
        record(&answer.bank_item),
        record(&answer.target_item),
    )
}

/// The record of an emptied slot.
pub const EMPTY: (i32, i32, i64) = (0, 0, 0);

/// The refusal texts among `msgs` (s2c 0x27/0x15 with the official arguments).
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
                    "ErrorMsg, Error, no PvP reset, the Item group (ServerBankaIslem_Impl)"
                );
                Some(line.log_text.to_str().unwrap().to_owned())
            }
            _ => None,
        })
        .collect()
}
