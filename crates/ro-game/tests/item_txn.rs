//! The item transaction core (plan Phase 3 Task 15; spec 11.4, R-ARCH-7, decision D-1): the
//! planner's checks, the commit classes in the instance, the locks of a pending exchange, the
//! handover barrier and the inbound seam. No database: the persistence handle has no writer, so a
//! test reads the queued jobs and answers them itself.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use proptest::prelude::*;
use rand::SeedableRng;
use ro_content::{Content, Item, ItemBase};
use ro_db::{EconomyLogEntry, ItemOpRecord};
use ro_game::effect::Effect;
use ro_game::instance::{
    ActorIdRange, InboundTcp, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceId,
    InstanceInput, ItemDeps, LeaveReason, WorldNotifier,
};
use ro_game::item::{
    Container, Counterpart, CountingSerials, CsprngSerials, EconomyReason, Exchange, Give,
    Inventory, ItemInstance, ItemOp, ItemTxn, ItemTxnFailure, NewItem, Receive, SerialSource,
    SlotRef, TxnAction, TxnClass, TxnError, TxnId, TxnLimits, TxnRequest, count_from_wire, plan,
};
use ro_game::movement::SpeedCheckConfig;
use ro_game::nav::AlwaysWalkable;
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::PlayerId;
use ro_game::world::AdmissionId;
use ro_game::zone::{TcpSessionDeps, inbound_tcp};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{
    EGiveItemType, EGoldLossType, EItemDeleteOperationType, EconomyCounterpartKind, ItemFlag,
};
use ro_protocol::tcp::{ActorStateFlag01, PingKeepalive, PingWidget, Pong, TownReturnRequest};
use ro_util::{CharacterId, Clock, Gold, ItemId, ItemSerial, ManualClock, NpcId, ZoneId};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

#[path = "item_txn/aimed.rs"]
mod aimed;
#[path = "item_txn/become_item.rs"]
mod become_item;
#[path = "item_txn/fix_round_1.rs"]
mod fix_round_1;
#[path = "item_txn/instance.rs"]
mod instance;
#[path = "item_txn/packs.rs"]
mod packs;
#[path = "item_txn/planner.rs"]
mod planner;
#[path = "item_txn/planner_records.rs"]
mod planner_records;
#[path = "item_txn/race.rs"]
mod race;
#[path = "item_txn/recovery.rs"]
mod recovery;
#[path = "item_txn/registry.rs"]
mod registry;
#[path = "item_txn/sequences.rs"]
mod sequences;
#[path = "item_txn/trade_side.rs"]
mod trade_side;
#[path = "item_txn/uses.rs"]
mod uses;

/// Test items (not the real table): two stacks, a single item, a pseudo item and a row the
/// client cannot reach (no base).
const POTION: ItemId = ItemId(389_010_000);
const ARROW: ItemId = ItemId(391_010_000);
const SWORD: ItemId = ItemId(120_010_041);
/// One piece that holds 1000 uses (`Kind` 255).
const PACK: ItemId = ItemId(810_410_700);
const COIN: ItemId = ItemId(900_000_000);
const ORPHAN: ItemId = ItemId(555_000_001);
const POTION_WEIGHT: i32 = 2;
const SWORD_WEIGHT: i32 = 30;

/// The stack maximum of the client (`inventory.stack_maximum`).
const MAX_STACK: u32 = 9999;
/// The limits the tests plan against.
const CAP: Gold = Gold(1_000);
const MAX_WEIGHT: u32 = 500;
const LIMITS: TxnLimits = TxnLimits {
    gold_carry_cap: CAP,
    max_weight: MAX_WEIGHT,
    now: None,
};
const HERO: CharacterId = CharacterId(10);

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
    common::content_builder(common::dorion())
        .item(Item {
            kind: 255,
            duration: 1000,
            ..item(PACK, 0, 1)
        })
        .item_base(base(PACK))
        .item(item(POTION, 1, POTION_WEIGHT))
        .item(item(ARROW, 1, 1))
        .item(item(SWORD, 0, SWORD_WEIGHT))
        .item(item(COIN, 2, 0))
        .item(item(ORPHAN, 0, 1))
        .item_base(base(POTION))
        .item_base(base(ARROW))
        .item_base(base(SWORD))
        .item_base(base(COIN))
        .build()
        .unwrap()
}

fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

fn potions(serial: i64, amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), POTION, amount, 0)
}

fn sword(serial: i64) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), SWORD, 1, 100)
}

/// `amount` potions that do not exist yet (a purchase, a drop).
fn new_potions(amount: u32) -> NewItem {
    NewItem::plain(POTION, amount, 0)
}

/// A sword that does not exist yet.
fn new_sword() -> NewItem {
    NewItem::plain(SWORD, 1, 100)
}

/// The serial the planner gives the first new item of a transaction: a draft, unique in the
/// inventory, that the instance replaces when it applies the transaction.
const FIRST_DRAFT: i64 = i64::MAX;

/// An inventory with the given stacks and single items placed.
fn inventory(items: &[(u16, ItemInstance)], content: &Content) -> Inventory {
    let mut inventory = Inventory::new();
    for (index, instance) in items {
        let is_stack = content.items.get(instance.item).unwrap().is_stack();
        inventory.place(inv(*index), *instance, is_stack).unwrap();
    }
    inventory
}

fn request(action: TxnAction) -> TxnRequest {
    TxnRequest {
        id: TxnId::DRAFT,
        character: HERO,
        action,
    }
}

fn planned(inv: &Inventory, gold: i64, content: &Content, action: TxnAction) -> ItemTxn {
    plan(inv, Gold(gold), &content.items, &LIMITS, request(action)).unwrap()
}

fn refused(inv: &Inventory, gold: i64, content: &Content, action: TxnAction) -> TxnError {
    plan(inv, Gold(gold), &content.items, &LIMITS, request(action)).unwrap_err()
}

/// The pieces of `item` in the whole inventory.
fn total(inventory: &Inventory, item: ItemId) -> u64 {
    inventory
        .all()
        .filter(|e| e.item.item == item)
        .map(|e| u64::from(e.item.amount))
        .sum()
}

fn buy(what: NewItem, price: i64, npc: i32) -> TxnAction {
    TxnAction::Exchange(Exchange {
        receive: vec![Receive::New(what)],
        give: Vec::new(),
        gold_delta: -price,
        reason: EconomyReason::ItemGain(EGiveItemType::NpcShop),
        counterpart: Counterpart::Npc(NpcId(npc)),
    })
}

fn sell(at: SlotRef, count: u32, price: i64) -> TxnAction {
    TxnAction::Exchange(Exchange {
        receive: Vec::new(),
        give: vec![Give { at, count }],
        gold_delta: price,
        reason: EconomyReason::ItemRemoval(EItemDeleteOperationType::DeleteOperationNpcSelling),
        counterpart: Counterpart::Npc(NpcId(7)),
    })
}

/// The other player of a trade.
const PARTNER: CharacterId = CharacterId(11);

/// `item`, an item that exists, comes from another player: it keeps its serial.
fn take_over(item: ItemInstance) -> TxnAction {
    TxnAction::Exchange(Exchange {
        receive: vec![Receive::Existing(item)],
        give: Vec::new(),
        gold_delta: 0,
        reason: EconomyReason::Trade,
        counterpart: Counterpart::Player(PARTNER),
    })
}

fn give_away(at: SlotRef, count: u32) -> TxnAction {
    TxnAction::Exchange(Exchange {
        receive: Vec::new(),
        give: vec![Give { at, count }],
        gold_delta: 0,
        reason: EconomyReason::Trade,
        counterpart: Counterpart::Player(PARTNER),
    })
}

// ---------------------------------------------------------------- the instance

const TICK_HZ: u32 = 30;
const INBOUND_CAPACITY: usize = 16;
const DEADLINE: Duration = Duration::from_secs(30);

fn session(content: Content) -> TcpSessionDeps {
    TcpSessionDeps {
        content: Arc::new(content),
        social: SocialPorts {
            chat_url: "https://chat.example.test:9443/".to_owned(),
            auction_url: "https://auction.example.test:9444/".to_owned(),
            clan_url: "https://clan.example.test:9096/".to_owned(),
        },
        events: ServerEvents::default(),
        speed_check: SpeedCheckConfig::K91,
        movement: ro_game::movement::MovementConfig::default(),
        wire: ro_protocol::wire_dump::WireDump::off(),
        transfers: Arc::new(ro_game::world::NoTransfers),
        server_zone: ro_game::server_zone::ServerZone::default(),
        server: ro_game::server_number::ServerNumber::DEVELOPMENT,
    }
}

/// An instance with one player (100 gold, 40 potions in slot 0, a sword in slot 1), the queued
/// persistence jobs and the clock.
struct World {
    instance: Instance,
    tx: mpsc::Sender<InstanceInput>,
    jobs: mpsc::Receiver<PersistJob>,
    clock: Arc<ManualClock>,
    hero: PlayerId,
    content: Content,
}

fn world() -> World {
    world_with_queue(64)
}

/// [`world`] with a persistence queue that holds `capacity` jobs.
fn world_with_queue(capacity: usize) -> World {
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(capacity).unwrap());
    world_on(persist, jobs)
}

/// [`world`] on the persistence handle `persist`, whose jobs `jobs` receives (an empty channel
/// when a real writer takes them).
fn world_on(persist: PersistHandle, jobs: mpsc::Receiver<PersistJob>) -> World {
    let clock = Arc::new(ManualClock::new(1_800_000_000_000));
    let (tx, rx) = mpsc::channel(INBOUND_CAPACITY);
    let (closed, _) = mpsc::channel(1);
    let deps = InstanceDeps {
        config: InstanceConfig {
            tick_hz: NonZeroU32::new(TICK_HZ).unwrap(),
            inbound_capacity: NonZeroUsize::new(INBOUND_CAPACITY).unwrap(),
            player_actor_ids: ActorIdRange {
                first: 9000,
                last: 9999,
            },
        },
        clock: clock.clone(),
        nav: Arc::new(AlwaysWalkable),
        systems: Vec::new(),
        world: WorldNotifier::new(closed),
        session: session(content()),
        persist,
        save_interval: Duration::from_secs(60),
        rng: Box::new(rand::rngs::StdRng::seed_from_u64(25)),
        items: ItemDeps {
            serials: Some(Box::new(CountingSerials::starting_at(5_000))),
            gold_carry_cap: CAP,
            pending_deadline: DEADLINE,
            test_shop_open: true,
            helper_every_channel: false,
            permissive_equip: false,
            seal_desk: None,
            shop_key: None,
            rewards: None,
            broken_pool: None,
        },
    };
    let def = InstanceDef {
        name: "test".to_owned(),
        zone: ZoneId(common::DORION),
        channel: 1,
    };
    let mut instance = Instance::new(InstanceId(1), def, deps, rx);
    let content = content();
    let mut player = common::player(&common::warrior_row(), 1);
    player.character = HERO;
    player.gold = Gold(100);
    player.weight.maximum = i32::try_from(MAX_WEIGHT).unwrap();
    player.inventory = inventory(&[(0, potions(1, 40)), (1, sword(2))], &content);
    let hero = instance.add_player(player, AdmissionId::new(10)).unwrap();
    World {
        instance,
        tx,
        jobs,
        clock,
        hero,
        content,
    }
}

impl World {
    fn player(&self) -> &Player {
        &self.instance.player(self.hero).unwrap().player
    }

    /// Plans `action` against the player's state now and hands it to the apply phase.
    fn start(&mut self, action: TxnAction) {
        let player = self.player();
        let txn = plan(
            &player.inventory,
            player.gold,
            &self.content.items,
            &LIMITS,
            request(action),
        )
        .unwrap();
        self.propose(txn);
    }

    fn propose(&mut self, txn: ItemTxn) {
        self.instance.apply(&mut vec![Effect::ItemTxn {
            player: self.hero,
            txn,
        }]);
    }

    fn tick(&mut self) {
        self.instance.tick(self.clock.now());
    }

    /// The next queued item transaction job.
    fn next_job(&mut self) -> ro_game::persist::ItemTxnJob {
        match self.jobs.try_recv() {
            Ok(PersistJob::ItemTxn(job)) => job,
            other => panic!("expected an item transaction job, got {other:?}"),
        }
    }

    fn no_job(&mut self) {
        assert!(self.jobs.try_recv().is_err(), "no job is queued");
    }

    fn state(&self) -> (i64, Vec<(u16, i64, u32)>) {
        let player = self.player();
        (
            player.gold.0,
            player
                .inventory
                .iter(Container::Inventory)
                .map(|(at, item)| (at.index(), item.serial.0, item.amount))
                .collect(),
        )
    }
}

/// An item repository whose database is down: every transaction fails to connect.
struct Unreachable;

impl ro_db::ItemRepo for Unreachable {
    fn apply_txn(
        &self,
        _txn: &ro_db::ItemTxnRecord,
    ) -> impl std::future::Future<Output = Result<(), ro_db::ItemRepoError>> + Send {
        std::future::ready(Err(ro_db::ItemRepoError::Db(ro_db::DbError::Connect(
            "test outage".to_owned(),
        ))))
    }
}

// ---------------------------------------------------------------- K173 (1): uses kept in memory

/// A magic the test content does not hold: its landing has no cooldown, no MP and no effect, so the
/// landing's apply judges and consumes the item alone.
const NO_MAGIC: ro_content::MagicId = ro_content::MagicId(1);

/// The database place of inventory slot `index`.
fn place(index: i32) -> ro_db::Place {
    ro_db::Place {
        container: 2,
        slot_number: index,
    }
}

impl World {
    /// The landing of a cast whose item is `count` pieces of `item`, from the stack `slot` (a
    /// potion's bag use) or the lowest free stacks (`None`: an arrow release, c2s 0x19), applied as
    /// the instance applies a landing (`Effect::CastLanding`).
    fn land_item(&mut self, item: ItemId, count: u32, slot: Option<SlotRef>) {
        let landing = ro_game::magic::Landing {
            caster: ro_game::unit::UnitRef::Player(self.hero),
            magic: NO_MAGIC,
            at: self.clock.now(),
            mana_cost: 0,
            item: Some(ro_game::magic::landing::LandingItem {
                player: self.hero,
                item,
                count,
                slot,
                records_at: 0,
            }),
            buff_gate: None,
            revives_caster: false,
            effects: Vec::new(),
            open_cast: None,
            release: false,
        };
        self.instance
            .apply(&mut vec![Effect::CastLanding(Box::new(landing))]);
    }

    /// The pieces used in memory and not handed to the database: (serial, slot, pieces).
    fn kept(&self) -> Vec<(i64, u16, u32)> {
        self.player()
            .consumed()
            .pending()
            .map(|c| (c.serial.0, c.at.index(), c.by))
            .collect()
    }
}
