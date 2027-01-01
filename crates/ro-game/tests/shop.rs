//! The NPC shop and the test shop (plan Phase 3 Task 23; K55, K59, K129, K141; spec 11.4): the
//! ported prices and checks of the client's bodies (`fpl` §6.1–§6.3, §6.5; E-5), the interaction
//! gate, the purchase and the sale as Exchanges, and the anti-dupe rules on both. The wire tests are
//! driven through the instance's tick with the simulated engine client (`common/remote.rs`): the
//! player is the harness's viewer, a zone TCP login joined over UDP, standing 5 m from a potion
//! merchant. The persistence handle has no writer: a test reads the queued jobs and answers them.
//!
//! Item rows, prices and lists are test values in the official shape, except where a test names
//! the official item it reproduces (`fpl` §6.5, `official-session-mining.md` §11).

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
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use remote::{Harness, VIEWER, placed, tuning};
use ro_content::{Content, Item, ItemBase, ItemDef, LevelActor, SellingGroupId, TEST_SHOP};
use ro_game::instance::{InstanceInput, InstancePlayer, LeaveReason};
use ro_game::item::{
    Container, Counterpart, CountingSerials, Inventory, ItemInstance, ItemTxnFailure, SlotRef,
};
use ro_game::npc_interaction::{InteractionRefusal, NpcActorRef, NpcFunction, gate};
use ro_game::persist::{ItemTxnJob, PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_game::shop::price::{SELL_DIVISOR, buy_price, line_price, sell_unit, sell_unit_of};
use ro_game::shop::{SellLine, ShopRefusal, buy, sell};
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuid;
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::{
    BuyingErrorCode, EGiveItemType, ItemFlag, MerchantState, PlayerResHpType, SellingErrorCode,
};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{BuyingPacket, ItemRuinSlot, SellinPacket};

#[path = "shop/content_change.rs"]
mod content_change;
#[path = "shop/error_texts.rs"]
mod error_texts;
#[path = "shop/gates.rs"]
mod gates;
#[path = "shop/kingdom_tax.rs"]
mod kingdom_tax;
#[path = "shop/prices.rs"]
mod prices;
#[path = "shop/purchases.rs"]
mod purchases;
#[path = "shop/sales.rs"]
mod sales;

/// The rune slots of a plain item, as the client sends them (the server ignores them).
fn no_runes() -> ItemRuinSlot {
    ro_game::item::wire::slot_info(&ro_game::player::ItemSlot::default()).ruin
}
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, udp};
use ro_util::{Gold, ItemId, ItemSerial, NpcId, ZoneId};
use std::num::NonZeroUsize;
use std::sync::Arc;
use tokio::sync::mpsc;
use ue_client::call;

// ---------------------------------------------------------------- content

/// The potion merchant's list (Dorion's Althea sells list 253).
const LIST: SellingGroupId = SellingGroupId(253);
/// The merchant and the quest NPC of the level (`remote::npc_seed`: types 21 and 0).
const MERCHANT: &str = "AltheaPotionMerchant3";
const MERCHANT_NPC: i32 = 7111;
const QUEST: &str = "AgathaQuest";
const QUEST_NPC: i32 = 7114;
/// Where the merchant stands: 5 m east of the viewer.
const MERCHANT_AT: Vec3 = Vec3::new(VIEWER.x + 500.0, VIEWER.y, VIEWER.z);

const POTION: ItemId = ItemId(389_010_000);
const ARROW: ItemId = ItemId(391_010_000);
const SWORD: ItemId = ItemId(120_010_041);
/// `Carving Knife (+8)` (`fpl` §6.5): `BuyPrice` 38400.
const KNIFE: ItemId = ItemId(110_050_048);
/// `Stiletto (+4)` (`fpl` §6.5): `BuyPrice` 42000, `SellPrice` 1.
const STILETTO: ItemId = ItemId(110_070_044);
/// `Falchion (+1)` (official session, a sale of 129,600): `BuyPrice` 648000.
const FALCHION: ItemId = ItemId(120_550_041);
/// An upgrade scroll at 1,400,000 (E-5's wrap: 1,400,000 × 3,068 → 232,704 in 32 bits).
const SCROLL: ItemId = ItemId(379_016_000);
/// A stack at 750,000,000 a piece: two lines of two pass the 2,100,000,000 bound together.
const INGOT: ItemId = ItemId(379_070_000);
/// An item the merchant does not sell.
const UNLISTED: ItemId = ItemId(389_020_000);
/// A test-shop stack (list 1000, 3 pieces per give).
const TEST_CAPE: ItemId = ItemId(810_010_000);
/// An item of no shop list whose `BuyPrice` is negative (content does not bound it; review M-2).
const NEGATIVE_PRICE: ItemId = ItemId(389_090_000);

const MAX_WEIGHT: i32 = 5000;
const CAP: Gold = Gold(2_100_000_000);

fn item(id: ItemId, countable: i32, weight: i32, kind: i32) -> Item {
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
        duration: 0,
        countable,
    }
}

fn def(id: ItemId, countable: i32, weight: i32, price: i64, full: bool) -> ItemDef {
    ItemDef {
        buy_price: Gold(price),
        sells_at_full_price: full,
        ..ItemDef::from_item(item(id, countable, weight, 0))
    }
}

fn base(id: ItemId) -> ItemBase {
    ItemBase {
        item_base_id: ItemId(id.0 / 1000 * 1000),
        extension_number: 0,
    }
}

fn defs() -> Vec<ItemDef> {
    vec![
        def(POTION, 1, 2, 200, false),
        def(ARROW, 1, 0, 2, false),
        def(SWORD, 0, 30, 600, false),
        def(KNIFE, 0, 10, 38_400, false),
        def(STILETTO, 0, 10, 42_000, true),
        def(FALCHION, 0, 10, 648_000, false),
        def(SCROLL, 1, 0, 1_400_000, false),
        def(INGOT, 1, 0, 750_000_000, false),
        def(UNLISTED, 1, 1, 100, false),
        def(TEST_CAPE, 1, 1, 5_000, false),
        def(NEGATIVE_PRICE, 1, 1, -500, false),
    ]
}

fn content() -> Content {
    content_of(defs())
}

/// [`content`] with the item rows `defs`.
fn content_of(defs: Vec<ItemDef>) -> Content {
    // Hagard Castle as a zone of its own, for the kingdom's tax (WP-2.2, `shop/kingdom_tax.rs`); its instance in these
    // tests runs Dorion's level ([`shop_in`]). It gets no level row, as Exile Island in `bank.rs`: a level loaded by
    // two zones makes a same-zone gate destination ambiguous.
    let hagard = ro_content::ZoneDefinition {
        zone_id: zone_join::HAGARD,
        zone_name: "Hagard Castle".to_owned(),
        ..common::dorion()
    };
    let mut builder = common::content_builder(common::dorion()).zone(hagard);
    for d in defs {
        builder = builder.item_base(base(d.item.item_id)).item_def(d.clone());
        if ![UNLISTED, TEST_CAPE, NEGATIVE_PRICE].contains(&d.item.item_id) {
            builder = builder.shop_row(LIST, d.item.item_id, 0);
        }
    }
    builder
        .shop_row(TEST_SHOP, TEST_CAPE, 3)
        .level_actor(
            common::DORION_LEVEL,
            placed(MERCHANT, udp::NPC_C.name, Some(MERCHANT_NPC), MERCHANT_AT),
        )
        .level_actor(
            common::DORION_LEVEL,
            placed(
                QUEST,
                udp::NPC_C.name,
                Some(QUEST_NPC),
                VIEWER + Vec3::Y * 300.0,
            ),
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
        .npc_init_seed(remote::npc_seed(MERCHANT_NPC))
        .npc_init_seed(remote::npc_seed(QUEST_NPC))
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

fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

fn stack(serial: i64, item: ItemId, amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), item, amount, 0)
}

// ---------------------------------------------------------------- the wire harness

/// The joined viewer of a harness on [`content`], its persistence jobs and its violation counters.
struct Shop {
    h: Harness,
    pawn: u32,
    jobs: mpsc::Receiver<PersistJob>,
    metrics: PrometheusHandle,
    content: Content,
    /// The entry was authorised (the controller's `SocialSystemComponent` exists).
    authorized: bool,
}

async fn shop() -> Shop {
    shop_with(true).await
}

/// A transfer port that serves every zone and never answers: a zone transfer stays under way.
#[derive(Debug)]
struct UnansweredTransfers;

impl ro_game::world::TransferPort for UnansweredTransfers {
    fn serves(&self, _zone: ZoneId) -> bool {
        true
    }

    fn request(&self, _request: ro_game::world::TransferRequest) {}
}

/// A joined player with 1000 gold and an empty inventory, 5 m from the merchant; the test shop
/// `test_shop_open`; World never answers a zone transfer.
async fn shop_with(test_shop_open: bool) -> Shop {
    shop_at(test_shop_open, zone_join::DORION).await
}

/// [`shop`] in the zone `zone`: Dorion's level, with `zone`'s rules.
async fn shop_in(zone: ZoneId) -> Shop {
    shop_at(true, zone).await
}

async fn shop_at(test_shop_open: bool, zone: ZoneId) -> Shop {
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
        deps.items.test_shop_open = test_shop_open;
        deps.session.transfers = Arc::new(UnansweredTransfers);
    })
    .await;
    let pawn = h.pawn_channel();
    let mut s = Shop {
        h,
        pawn,
        jobs,
        metrics,
        content: content(),
        authorized: false,
    };
    s.set(&[], Gold(1000));
    s.h.tcp.drain().await;
    s
}

impl Shop {
    fn instance_player(&self) -> &InstancePlayer {
        self.h.instance.player(self.h.viewer).unwrap()
    }

    fn player(&self) -> &Player {
        &self.instance_player().player
    }

    fn player_mut(&mut self) -> &mut Player {
        self.h.instance.player_mut(self.h.viewer).unwrap()
    }

    /// Replaces the player's items, gold and weights between ticks.
    fn set(&mut self, items: &[(u16, ItemInstance)], gold: Gold) {
        let mut inventory = Inventory::new();
        for (index, held) in items {
            let is_stack = self.content.items.get(held.item).unwrap().is_stack();
            inventory.place(inv(*index), *held, is_stack).unwrap();
        }
        let weight = i32::try_from(inventory.total_weight(&self.content.items).unwrap()).unwrap();
        let player = self.player_mut();
        player.inventory = inventory;
        player.weight.carried = weight;
        player.weight.maximum = MAX_WEIGHT;
        player.gold = gold;
    }

    /// The inventory as (slot, item, amount).
    fn state(&self) -> Vec<(u16, i32, u32)> {
        self.player()
            .inventory
            .iter(Container::Inventory)
            .map(|(at, item)| (at.index(), item.item.0, item.amount))
            .collect()
    }

    fn gold(&self) -> i64 {
        self.player().gold.0
    }

    fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    /// The calls `R` the client got on its pawn after `mark`.
    fn calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.h.calls_since::<R>(mark, self.pawn)
    }

    /// The names of the RPCs the client got on its pawn after `mark`, in order.
    fn names(&self, mark: usize) -> Vec<&'static str> {
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == self.pawn && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MODULAR_PLAYER_CHARACTER_C))
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, _) => Some(name),
                _ => None,
            })
            .collect()
    }

    /// The client calls the pawn RPCs `rpcs` in one bunch (one tick).
    fn pawn_rpcs(&mut self, rpcs: &[ro_bitstream::BitWriter]) {
        let channel = self.pawn;
        let bunch = self.h.client.actor_calls(channel, true, rpcs);
        self.h.send(&[bunch]);
    }

    /// The NetGUID of the level actor `name` in the instance's cache.
    fn guid_of(&self, name: &str) -> NetGuid {
        // Its NetGUID: a dynamic one where the build spawns the level's NPCs (client 17.0.0).
        let zone = self.h.instance.zone().unwrap();
        zone.level_actor_guid(name)
            .unwrap_or_else(|| panic!("{name} is not in the cache"))
    }

    fn npc(&self, name: &str) -> ObjectRef {
        ObjectRef::new(self.guid_of(name).0)
    }

    /// `SendServerShopBuying` of `lines` from the NPC `npc` (one tick).
    fn buy_from(&mut self, npc: ObjectRef, lines: &[(ItemId, i32)]) {
        let params = buying(npc, lines);
        self.pawn_rpcs(&[call(&params, &udp::MODULAR_PLAYER_CHARACTER_C)]);
    }

    fn buy(&mut self, lines: &[(ItemId, i32)]) {
        let npc = self.npc(MERCHANT);
        self.buy_from(npc, lines);
    }

    /// `SendServerShopSelling` of `lines` (item, slot, count) to the NPC `npc` (one tick).
    fn sell_to(&mut self, npc: ObjectRef, lines: &[(ItemId, i32, i32)]) {
        let params = selling(npc, lines);
        self.pawn_rpcs(&[call(&params, &udp::MODULAR_PLAYER_CHARACTER_C)]);
    }

    fn sell(&mut self, lines: &[(ItemId, i32, i32)]) {
        let npc = self.npc(MERCHANT);
        self.sell_to(npc, lines);
    }

    /// The client calls `rpc` on its controller's `SocialSystemComponent` (one tick), once the
    /// entry is authorised (the sub-object exists then).
    fn social_rpc<R: Rpc>(&mut self, rpc: &R) {
        let pc_channel = self.h.pc_channel();
        if !self.authorized {
            self.authorized = true;
            let bunch = self.h.client.actor_calls(
                pc_channel,
                true,
                &[call(
                    &pc::AuthorizeEnterGameParams {},
                    &udp::MMO_PLAYER_CONTROLLER_C,
                )],
            );
            self.h.send(&[bunch]);
        }
        let controller = self.h.session().actor_ids().unwrap().controller;
        let target = ContentObject::ClientSubObject(ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
                path: Some(ObjectPath {
                    outer: ObjectRef::new(controller.0),
                    name: FString::new("SocialSystemComponent"),
                    network_checksum: udp::SOCIAL_SYSTEM_COMPONENT_C.checksum,
                }),
            })),
        });
        let bunch = self.h.client.object_calls(
            pc_channel,
            &target,
            &[call(rpc, &udp::SOCIAL_SYSTEM_COMPONENT_C)],
        );
        self.h.send(&[bunch]);
    }

    /// The `Client_GetFreeShop` answers on the controller's sub-object after `mark`.
    fn free_shop_answers(&self, mark: usize) -> Vec<bool> {
        let pc_channel = self.h.pc_channel();
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == pc_channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                ue_client::Item::SubRpc(_, "Client_GetFreeShop", params) => {
                    Some(ue_client::decode::<social::ClientGetFreeShopParams>(&params).is_available)
                }
                _ => None,
            })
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

    /// Commits the next queued exchange and runs a tick.
    fn commit(&mut self) {
        let job = self.next_job();
        job.done.send(Ok(())).unwrap();
        self.h.tick();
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

    fn buying_errors(&self, mark: usize) -> Vec<BuyingErrorCode> {
        self.calls::<pawn::BuyingErrorParams>(mark)
            .into_iter()
            .map(|e| e.error_log.unwrap())
            .collect()
    }

    fn selling_errors(&self, mark: usize) -> Vec<SellingErrorCode> {
        self.calls::<pawn::SellingErrorParams>(mark)
            .into_iter()
            .map(|e| e.error_log.unwrap())
            .collect()
    }

    /// The gold records after `mark` as (Type, newGold, CurrentGold), absent values as 0.
    fn gold_changes(&self, mark: usize) -> Vec<(u8, u64, u64)> {
        self.calls::<pawn::ChangeGoldClinetSendParams>(mark)
            .into_iter()
            .map(|c| {
                (
                    c.type_value.unwrap_or(0),
                    c.new_gold.unwrap_or(0),
                    c.current_gold.unwrap_or(0),
                )
            })
            .collect()
    }

    fn place(&mut self, at: Vec3) {
        self.player_mut().unit.position = at;
    }
}

fn buying(npc: ObjectRef, lines: &[(ItemId, i32)]) -> pawn::SendServerShopBuyingParams {
    pawn::SendServerShopBuyingParams {
        buying_packet: Some(
            lines
                .iter()
                .map(|(item, count)| BuyingPacket {
                    item_id: item.0,
                    count: *count,
                })
                .collect(),
        ),
        shop_npc: Some(npc),
    }
}

fn selling(npc: ObjectRef, lines: &[(ItemId, i32, i32)]) -> pawn::SendServerShopSellingParams {
    pawn::SendServerShopSellingParams {
        selling_packet: Some(
            lines
                .iter()
                .map(|(item, slot, count)| SellinPacket {
                    item_id: item.0,
                    slot: *slot,
                    count: *count,
                    item_ruin_slot: no_runes(),
                })
                .collect(),
        ),
        shop_npc: Some(npc),
    }
}

/// A player of [`content`] outside any instance, with `items`, `gold` and the test weight limit.
fn lone_player(items: &[(u16, ItemInstance)], gold: Gold) -> (Player, Content) {
    let content = content();
    let mut player = common::player(&common::warrior_row(), 1);
    let mut inventory = Inventory::new();
    for (index, held) in items {
        let is_stack = content.items.get(held.item).unwrap().is_stack();
        inventory.place(inv(*index), *held, is_stack).unwrap();
    }
    player.inventory = inventory;
    player.weight.maximum = MAX_WEIGHT;
    player.gold = gold;
    (player, content)
}
