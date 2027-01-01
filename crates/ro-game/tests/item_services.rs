//! The item services beside the upgrade (plan Phase 4 Task 11c; K193, K194): the item protection with the
//! account's password, what a protected item refuses, the cross exchange, the item combine and the
//! recovery. Driven through the instance's tick with the simulated engine client (`common/remote.rs`),
//! joined over UDP. The persistence handle has no writer and the password desk is the test's own end of
//! the queue, unless a test says otherwise: a test reads the jobs and the checks and answers them itself.
//!
//! None of these records was captured, so there is no byte golden; the codec round trips are
//! `ro-protocol::udp_phase3` (`item_services.rs`), and the values are checked here against what the
//! client's windows read (`docs/phase-4/re-item-services.md`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "item_services/awake.rs"]
mod awake;
#[path = "item_services/bingo.rs"]
mod bingo;
#[path = "item_services/character.rs"]
mod character;
#[path = "item_services/clan.rs"]
mod clan;
#[path = "item_services/combine.rs"]
mod combine;
mod common;
#[path = "item_services/costume_rune.rs"]
mod costume_rune;
#[path = "item_services/craft.rs"]
mod craft;
#[path = "item_services/cross_exchange.rs"]
mod cross_exchange;
#[path = "item_services/dismantle.rs"]
mod dismantle;
#[path = "item_services/dungeon_key.rs"]
mod dungeon_key;
#[path = "item_services/dungeon_wire.rs"]
mod dungeon_wire;
#[path = "item_services/fishing.rs"]
mod fishing;
#[path = "item_services/fishing_ends.rs"]
mod fishing_ends;
#[path = "item_services/fishing_stance.rs"]
mod fishing_stance;
#[path = "item_services/fortune_teller.rs"]
mod fortune_teller;
#[path = "item_services/gathering.rs"]
mod gathering;
#[path = "item_services/gathering_ends.rs"]
mod gathering_ends;
#[path = "item_services/gathering_shown.rs"]
mod gathering_shown;
#[path = "item_services/helper.rs"]
mod helper;
#[path = "item_services/link.rs"]
mod link;
#[path = "common/log_lines.rs"]
mod log_lines;
#[path = "item_services/lucky_request.rs"]
mod lucky_request;
#[path = "item_services/profession_rows.rs"]
mod profession_rows;
#[path = "item_services/protection.rs"]
mod protection;
#[path = "item_services/protection_2fa.rs"]
mod protection_2fa;
#[path = "item_services/recovery.rs"]
mod recovery;
#[path = "item_services/refusals.rs"]
mod refusals;
#[path = "common/remote.rs"]
mod remote;
#[path = "item_services/rewards.rs"]
mod rewards;
#[path = "item_services/rune.rs"]
mod rune;
#[path = "item_services/sign_in.rs"]
mod sign_in;
#[path = "item_services/skill_quest.rs"]
mod skill_quest;
#[path = "item_services/spin.rs"]
mod spin;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use jiff::Timestamp;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use remote::{Harness, placed, tuning};
use ro_content::{
    ChannelRule, Content, CostumeRune, CrossExchangeGroup, Item, ItemBase, ItemChange,
    ItemRecovery, LevelActor, ZoneDefinition,
};
use ro_db::{EconomyLogEntry, ItemOpRecord, ItemTxnRecord, LoggedCurrency};
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::instance::{InstanceInput, LeaveReason};
use ro_game::item::service::{SealCheck, SealDesk, SealVerdict};
use ro_game::item::{Container, CountingSerials, Inventory, ItemInstance, ItemTxnFailure, SlotRef};
use ro_game::persist::{ItemTxnJob, PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_game::social::ActorPorts;
use ro_game::unit::{LevelActorIndex, UnitRef};
use ro_game::world::{PlayerChanged, TransferPort, TransferRequest};
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::{
    EPlayerStateMessageType, ERuinFlagType, ERuinLimitedSlotType, ERuinType, ItemFlag,
    SpinBoardPriceType,
};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, TcpMessage, udp};
use ro_util::{Clock, Gold, ItemId, ItemSerial, ZoneId};
use tokio::sync::mpsc;
use ue_client::call;

const COSTUME: i32 = 252;
/// Test items (not the real table): a group of four costumes, one of another group.
pub const RED: ItemId = ItemId(810_431_000);
pub const BLUE: ItemId = ItemId(810_432_000);
/// For the race of the harness's character, and for another one.
pub const OWN_RACE: ItemId = ItemId(802_670_000);
pub const OTHER_RACE: ItemId = ItemId(802_690_000);
pub const WINGS: ItemId = ItemId(810_638_000);
/// An item of the cloak group that is no costume (the window's slot refuses it).
pub const NO_COSTUME: ItemId = ItemId(120_020_000);
pub const SWORD: ItemId = ItemId(121_210_047);
pub const FREE_SWORD: ItemId = ItemId(121_210_046);
pub const POTION: ItemId = ItemId(389_010_000);
/// The inputs and outputs of the test recipes.
pub const ANKLET: ItemId = ItemId(610_021_032);
pub const PURE_ANKLET: ItemId = ItemId(610_011_032);
pub const ORB: ItemId = ItemId(371_007_000);

pub const CLOAKS: &str = "/Game/Test/ItemChangeGroups/CloakExchange.CloakExchange";
pub const WING_GROUP: &str = "/Game/Test/ItemChangeGroups/WingExchange.WingExchange";
pub const RECOVERY: &str = "/Game/Test/ItemRecoverModule/SoulBound.SoulBound";
pub const PRICE: i64 = 100_000;
pub const RECOVERY_PRICE: i64 = 50_000;
/// A coupon that gives a costume 75 HP, and its price here (the game's coupons cost nothing).
pub const COUPON: ItemId = ItemId(680_007_010);
pub const COUPON_PRICE: i64 = 1_000;
/// A coupon that costs nothing, as every coupon of the game.
pub const FREE_COUPON: ItemId = ItemId(680_008_010);

/// The recipes: anklet and orb, certain; the same with the anklet kept, never; three anklets and an orb,
/// never; three anklets and an orb, certain.
pub const CERTAIN: i32 = 1;
pub const NEVER_KEPT: i32 = 2;
pub const NEVER: i32 = 3;
pub const CERTAIN_THREE: i32 = 4;

const MAX_WEIGHT: i32 = 100;
const SWORD_WEIGHT: i32 = 60;
/// `GoldCarryCap` of the content.
const CAP: Gold = Gold(2_100_000_000);
/// What the player carries at the start.
pub const PURSE: Gold = Gold(1_000_000);

pub fn item(id: ItemId, kind: i32, countable: i32, weight: i32, race_code: i32) -> Item {
    Item {
        item_id: id,
        extension_number: 0,
        name: String::new(),
        kind,
        slot: 0,
        race_code,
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
        duration: 500,
        countable,
    }
}

fn group(asset: &str, items: &[ItemId]) -> CrossExchangeGroup {
    CrossExchangeGroup {
        asset: asset.to_owned(),
        price_type: SpinBoardPriceType::PriceGold,
        price: Gold(PRICE),
        items: items.iter().copied().collect(),
    }
}

fn recipe(id: i32, required: &[ItemId], rate: u32, kept: Option<ItemId>) -> ItemChange {
    ItemChange {
        id,
        required: required.to_vec(),
        given: PURE_ANKLET,
        rate,
        kept_on_failure: kept,
    }
}

/// `Race` of an item for the harness's character, an orc warrior (8): race + 10.
const OWN_RACE_CODE: i32 = 18;

/// `rule`: the rule row of the channel; no row without it. `free_minutes`: the daily free time of the player
/// helper.
fn content(rule: Option<ChannelRule>, free_minutes: u32) -> Content {
    content_in(common::dorion(), rule, free_minutes)
}

/// [`content`] with `zone` as the row of the zone (a Dorion variant, e.g. without PvP).
fn content_in(zone: ZoneDefinition, rule: Option<ChannelRule>, free_minutes: u32) -> Content {
    content_rows_in(zone, rule, free_minutes).build().unwrap()
}

/// The rows of [`content`], for a test that adds its own.
pub fn content_rows(
    rule: Option<ChannelRule>,
    free_minutes: u32,
) -> ro_content::test_support::ContentBuilder {
    content_rows_in(common::dorion(), rule, free_minutes)
}

/// The rows of [`content_in`]: [`content_rows`] with `zone` as the row of the zone.
fn content_rows_in(
    zone: ZoneDefinition,
    rule: Option<ChannelRule>,
    free_minutes: u32,
) -> ro_content::test_support::ContentBuilder {
    let mut builder = common::content_builder(zone).with_premiums().mechanic(
        ro_content::MechanicKey::HelperFreeDailyMinutes,
        &free_minutes.to_string(),
    );
    if let Some(rule) = rule {
        builder = builder.channel_rule(ZoneId(common::DORION), 1, rule);
    }
    for row in [
        item(RED, COSTUME, 0, 0, 0),
        item(BLUE, COSTUME, 0, 0, 0),
        item(OWN_RACE, COSTUME, 0, 0, OWN_RACE_CODE),
        item(OTHER_RACE, COSTUME, 0, 0, OWN_RACE_CODE + 1),
        item(WINGS, COSTUME, 0, 0, 0),
        item(NO_COSTUME, 21, 0, 0, 0),
        item(SWORD, 21, 0, SWORD_WEIGHT, 0),
        item(FREE_SWORD, 21, 0, SWORD_WEIGHT + 1, 0),
        item(POTION, 97, 1, 1, 0),
        item(ANKLET, 81, 0, 1, 0),
        item(PURE_ANKLET, 81, 0, 1, 0),
        item(ORB, 97, 1, 1, 0),
        // Slot code 17, as the build's row (`ITEMEXT_22`): an item that is not worn.
        Item {
            slot: 17,
            ..item(awake::SKILL_BOOK, 97, 1, 1, 0)
        },
        item(skill_quest::TOME, 97, 1, 1, 0),
        item(skill_quest::RECOVERY_SCROLL, 97, 0, 1, 0),
        item(character::NAME_SCROLL, 255, 0, 0, 0),
        item(character::NATION_SCROLL, 255, 0, 0, 0),
        item(character::RACE_SCROLL, 255, 0, 0, 0),
        Item {
            duration: character::COUPON_HOURS,
            ..item(character::ELITE, 255, 0, 0, 0)
        },
        Item {
            duration: character::COUPON_HOURS,
            ..item(character::ROYAL, 255, 0, 0, 0)
        },
        item(COUPON, 130, 1, 1, 0),
        item(bingo::CHIP, bingo::CHIP_KIND, 1, 1, 0),
        item(bingo::OLD_CHIP, bingo::CHIP_KIND, 1, 1, 0),
        item(FREE_COUPON, 130, 1, 1, 0),
    ]
    .into_iter()
    .chain(helper::helper_items())
    {
        builder = builder.item_base(ItemBase {
            item_base_id: ItemId(row.item_id.0 / 1000 * 1000),
            extension_number: 0,
        });
        builder = builder.item(row);
    }
    builder = fortune_teller::wheel_rows(character::content_rows(awake::awake_rows(builder)));
    builder = skill_quest::skill_quests(builder);
    builder = profession_rows::profession_rows(builder);
    builder = rune::rune_rows(builder);
    builder
        .cross_exchange(group(
            CLOAKS,
            &[RED, BLUE, OWN_RACE, OTHER_RACE, NO_COSTUME],
        ))
        .cross_exchange(group(WING_GROUP, &[WINGS]))
        .costume_rune(CostumeRune {
            coupon: COUPON,
            slot_index: 0,
            item_kind: COSTUME,
            price: Gold(COUPON_PRICE),
            kind: ERuinType::Hpbonus,
            value: 75,
            flag: ERuinFlagType::None,
            limited: ERuinLimitedSlotType::None,
        })
        .costume_rune(CostumeRune {
            coupon: FREE_COUPON,
            slot_index: 0,
            item_kind: COSTUME,
            price: Gold(0),
            kind: ERuinType::Hpbonus,
            value: 75,
            flag: ERuinFlagType::None,
            limited: ERuinLimitedSlotType::None,
        })
        .item_recovery(ItemRecovery {
            asset: RECOVERY.to_owned(),
            item: SWORD,
            flag: ItemFlag::ItemFlagSoulbound,
            recovered: FREE_SWORD,
            recovered_flag: ItemFlag::ItemFlagNone,
            price: Gold(RECOVERY_PRICE),
            needs_premium: false,
        })
        .item_change(recipe(CERTAIN, &[ANKLET, ORB], 10_000, None))
        .item_change(recipe(NEVER_KEPT, &[ANKLET, ORB], 0, Some(ANKLET)))
        .item_change(recipe(NEVER, &[ANKLET, ANKLET, ANKLET, ORB], 0, None))
        .item_change(recipe(
            CERTAIN_THREE,
            &[ANKLET, ANKLET, ANKLET, ORB],
            10_000,
            None,
        ))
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
}

fn setup(content: &Content) -> ZoneSetup {
    ZoneSetup::from_content(
        content,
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

/// A single item or a stack of `amount` pieces, with the duration 7.
pub fn held(serial: i64, item: ItemId, amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), item, amount, 7)
}

pub fn flagged(item: ItemInstance, flag: ItemFlag) -> ItemInstance {
    ItemInstance { flag, ..item }
}

/// The reference of the data asset `path` as the client writes it: its package, then its object.
pub fn asset(path: &str) -> ObjectRef {
    let (package, object) = path.rsplit_once('.').unwrap();
    let by_name = |outer, name| ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH,
            path: Some(ObjectPath {
                outer,
                name: FString::new(name),
                network_checksum: None,
            }),
        })),
    };
    by_name(by_name(ObjectRef::new(0), package), object)
}

/// The daily free time of the player helper in most tests; the real setting is 0 (K219 (6)).
pub const FREE_MINUTES: u32 = 120;

/// The viewer of a joined harness, its persistence jobs, its password checks and its violations.
pub struct Services {
    pub h: Harness,
    jobs: mpsc::Receiver<PersistJob>,
    /// The test's end of the desk's queue; nothing arrives when the real desk serves.
    pub checks: mpsc::Receiver<SealCheck>,
    /// The questions for the waiting rewards; the test answers them itself.
    pub reward_queries: mpsc::Receiver<ro_game::reward::desk::RewardQuery>,
    metrics: PrometheusHandle,
    content: Content,
    /// What the instance told World of a player's new name or nation.
    pub told_world: Arc<ToWorld>,
}

/// A port to World that keeps what it is told and serves no zone.
#[derive(Debug, Default)]
pub struct ToWorld {
    pub changes: std::sync::Mutex<Vec<PlayerChanged>>,
    /// The ways to the social services, when a test sets them.
    pub social: std::sync::OnceLock<ActorPorts>,
    /// Where the reports about chat go, when a test sets it.
    pub reports: std::sync::OnceLock<ro_game::moderation::report::ReportPort>,
}

impl TransferPort for ToWorld {
    fn serves(&self, _: ZoneId) -> bool {
        false
    }

    fn request(&self, request: TransferRequest) {
        panic!("no transfer is asked for here: {request:?}");
    }

    fn player_changed(&self, changed: PlayerChanged) {
        self.changes.lock().unwrap().push(changed);
    }

    fn social(&self) -> Option<&ActorPorts> {
        self.social.get()
    }

    fn reports(&self) -> Option<&ro_game::moderation::report::ReportPort> {
        self.reports.get()
    }
}

/// A joined player with [`PURSE`] and no item; `desk` serves the passwords, the test itself without one.
pub async fn served_by(desk: Option<SealDesk>) -> Services {
    serve(desk, true, None, FREE_MINUTES).await
}

/// A joined player in a channel with the rules `rule`.
pub async fn services_with(rule: ChannelRule) -> Services {
    serve(None, true, Some(rule), FREE_MINUTES).await
}

/// [`served_by`] with the player helper on every channel (`[items] helper_every_channel`) or not, and with
/// the rule row of the channel or none, and `free_minutes` of its daily free time.
pub async fn serve(
    desk: Option<SealDesk>,
    helper_every_channel: bool,
    rule: Option<ChannelRule>,
    free_minutes: u32,
) -> Services {
    serve_content(desk, helper_every_channel, || content(rule, free_minutes)).await
}

/// [`serve`] in a zone whose row is `zone` (its rules, such as PvP; the zone number stays Dorion's).
pub async fn serve_in(
    zone: ZoneDefinition,
    desk: Option<SealDesk>,
    helper_every_channel: bool,
    rule: Option<ChannelRule>,
    free_minutes: u32,
) -> Services {
    serve_content(desk, helper_every_channel, move || {
        content_in(zone.clone(), rule, free_minutes)
    })
    .await
}

/// [`serve`] with the content `content` builds.
pub async fn serve_content(
    desk: Option<SealDesk>,
    helper_every_channel: bool,
    content: impl Fn() -> Content,
) -> Services {
    serve_content_on(
        desk,
        helper_every_channel,
        content,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    )
    .await
}

/// A joined player with [`PURSE`] and no item on the game server numbered `server` (G-P8-63).
pub async fn services_on(server: ro_game::server_number::ServerNumber) -> Services {
    serve_content_on(None, true, || content(None, FREE_MINUTES), server).await
}

/// [`serve_content`] on the game server numbered `server`.
pub async fn serve_content_on(
    desk: Option<SealDesk>,
    helper_every_channel: bool,
    content: impl Fn() -> Content,
    server: ro_game::server_number::ServerNumber,
) -> Services {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let (own, checks) = mpsc::channel(4);
    let desk = desk.unwrap_or(own);
    let (reward_desk, reward_queries) = mpsc::channel(16);
    let told_world = Arc::new(ToWorld::default());
    let port = Arc::clone(&told_world);
    let served = content();
    let zone = setup(&served);
    let h = Harness::new_using(zone, &tuning(128, 0), Some(&recorder), move |deps| {
        deps.session.content = Arc::new(served);
        deps.persist = persist;
        deps.items.serials = Some(Box::new(CountingSerials::starting_at(5_000)));
        deps.items.gold_carry_cap = CAP;
        deps.items.seal_desk = Some(desk);
        deps.items.rewards = Some(reward_desk);
        deps.items.helper_every_channel = helper_every_channel;
        deps.session.transfers = port;
        deps.session.server = server;
    })
    .await;
    let mut s = Services {
        h,
        jobs,
        checks,
        reward_queries,
        metrics,
        content: content(),
        told_world,
    };
    s.controller_rpc(&pc::AuthorizeEnterGameParams {});
    s.set_items(&[]);
    s.h.tcp.drain().await;
    s
}

pub async fn services() -> Services {
    served_by(None).await
}

impl Services {
    pub fn player(&self) -> &Player {
        &self.h.instance.player(self.h.viewer).unwrap().player
    }

    pub fn player_mut(&mut self) -> &mut Player {
        self.h.instance.player_mut(self.h.viewer).unwrap()
    }

    pub fn now(&self) -> Timestamp {
        Timestamp::from_millisecond(self.h.clock.unix_millis()).unwrap()
    }

    /// Replaces the player's items and their weight between ticks; [`PURSE`] gold in the hands.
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
        player.gold = PURSE;
        // The race of the costumes named for it (vacuum guard of `OWN_RACE`).
        assert_eq!(10 + i32::from(u8::from(player.race)), OWN_RACE_CODE);
    }

    /// The player is stunned for `lasts`.
    pub fn stun(&mut self, lasts: Duration) {
        let ends_at = self.h.clock.now() + lasts;
        self.player_mut().unit.buffs.apply(Buff {
            magic: ro_content::MagicId(1),
            kind: BuffType::STUN,
            ends_at,
            caster: UnitRef::Level(LevelActorIndex::new(0).unwrap()),
            applied: AppliedAmounts::default(),
            debuff: true,
            speed_percent: 100,
        });
    }

    /// The next service may be asked for.
    pub fn rest(&mut self) {
        self.h.clock.advance(Duration::from_secs(1));
        self.h.tick();
    }

    /// The next protection may be asked for: they are further apart than the other services.
    pub fn rest_protection(&mut self) {
        self.h.clock.advance(Duration::from_secs(3));
        self.h.tick();
    }

    pub fn items(&self) -> Vec<(SlotRef, ItemInstance)> {
        self.player()
            .inventory
            .all()
            .map(|entry| (entry.at, *entry.item))
            .collect()
    }

    pub fn item(&self, at: SlotRef) -> Option<ItemInstance> {
        self.player().inventory.get(at).copied()
    }

    pub fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    pub fn pawn_calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.h.calls_since::<R>(mark, self.h.pawn_channel())
    }

    /// The calls `R` on the controller, or on its `SocialSystemComponent`, since `mark`.
    pub fn controller_calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.controller_calls_on(mark, self.h.pc_channel())
    }

    /// [`Self::controller_calls`] on `channel`, also after the player is gone.
    pub fn controller_calls_on<R: Rpc>(&self, mark: usize, channel: u32) -> Vec<R> {
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, params) | ue_client::Item::SubRpc(_, name, params)
                    if name == R::INFO.name =>
                {
                    Some(ue_client::decode::<R>(&params))
                }
                _ => None,
            })
            .collect()
    }

    /// What the client was told since `mark`: the last `UpdateInventory` as (slot, item, flag), and how
    /// many `ChangeGoldClinetSend` calls.
    pub fn told(&self, mark: usize) -> (Vec<(i32, i32, u8)>, usize) {
        let lists = self.pawn_calls::<pawn::UpdateInventoryParams>(mark);
        let slots = lists
            .last()
            .and_then(|list| list.items_array.as_deref())
            .unwrap_or_default();
        let gold = self.pawn_calls::<pawn::ChangeGoldClinetSendParams>(mark);
        (
            slots
                .iter()
                .filter(|slot| slot.item_num != 0)
                .map(|slot| (slot.slot_number, slot.item_num, slot.b_flag))
                .collect(),
            gold.len(),
        )
    }

    /// The client calls `rpc` on its controller (one tick).
    pub fn controller_rpc<R: Rpc>(&mut self, rpc: &R) {
        let channel = self.h.pc_channel();
        let call = call(rpc, &udp::MMO_PLAYER_CONTROLLER_C);
        let bunch = self.h.client.actor_calls(channel, true, &[call]);
        self.h.send(&[bunch]);
    }

    /// The client calls `rpc` on its pawn (one tick).
    pub fn pawn_rpc<R: Rpc>(&mut self, rpc: &R) {
        let channel = self.h.pawn_channel();
        let call = call(rpc, &udp::MODULAR_PLAYER_CHARACTER_C);
        let bunch = self.h.client.actor_calls(channel, true, &[call]);
        self.h.send(&[bunch]);
    }

    /// The client calls `rpc` on its controller's `SocialSystemComponent` (one tick).
    pub fn social_rpc<R: Rpc>(&mut self, rpc: &R) {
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
        let channel = self.h.pc_channel();
        let call = call(rpc, &udp::SOCIAL_SYSTEM_COMPONENT_C);
        let bunch = self.h.client.object_calls(channel, &target, &[call]);
        self.h.send(&[bunch]);
    }

    pub fn next_job(&mut self) -> ItemTxnJob {
        match self.jobs.try_recv() {
            Ok(PersistJob::ItemTxn(job)) => job,
            other => panic!("expected an item transaction job, got {other:?}"),
        }
    }

    /// A bonus event of `percent` runs on the whole server for an hour.
    pub fn start_bonus(&mut self, kind: ro_content::BonusKind, percent: u16) {
        let ends = self.h.clock.now() + std::time::Duration::from_secs(3600);
        self.h
            .input(InstanceInput::Bonuses(ro_game::event::bonus::BonusUpdate {
                generation: 1,
                running: vec![ro_game::event::bonus::RunningBonus {
                    kind,
                    percent,
                    scope: ro_game::world::event::director::RunScope::SERVER,
                    ends,
                }],
            }));
        self.h.tick();
    }

    /// The next item transaction, past any save before it.
    pub fn next_item_job(&mut self) -> ItemTxnJob {
        loop {
            match self.jobs.try_recv() {
                Ok(PersistJob::ItemTxn(job)) => return job,
                Ok(_) => {}
                Err(error) => panic!("expected an item transaction job: {error}"),
            }
        }
    }

    /// The viewer leaves its channel (read at the next tick).
    pub fn leave(&mut self, reason: LeaveReason) {
        let character = self.player().character;
        let input = InstanceInput::PlayerLeave {
            character,
            admission: self.h.admission,
            reason,
        };
        self.h.inbound.try_send(input).unwrap();
    }

    /// No item transaction is queued; the saves of a leave may be.
    pub fn no_item_job(&mut self) {
        while let Ok(job) = self.jobs.try_recv() {
            assert!(!matches!(job, PersistJob::ItemTxn(_)), "{job:?}");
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

    /// The chat lines since the last look: the text, and whether it is no error line.
    pub async fn lines(&mut self) -> Vec<(String, bool)> {
        lines(&self.h.tcp.drain().await)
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

    /// The password check the desk was asked for.
    pub fn check(&mut self) -> SealCheck {
        self.checks
            .try_recv()
            .expect("a password check was asked for")
    }

    /// Answers the password check with `verdict` and runs the tick that takes it.
    pub fn judge(&mut self, verdict: SealVerdict) {
        self.check().reply.send(verdict).unwrap();
        self.h.tick();
    }
}

/// The chat lines among `msgs`, all of the item log.
fn lines(msgs: &[TcpMessage]) -> Vec<(String, bool)> {
    msgs.iter()
        .filter_map(|msg| match msg {
            TcpMessage::WriteLogFromServer(line) => {
                let done = line.message_type == EPlayerStateMessageType::Green;
                let system = if done { 0 } else { 2 };
                assert_eq!(line.system_message_type, system, "Normal or Error");
                assert_eq!((line.reset_pvp, line.log_window_type_group), (false, 2));
                Some((line.log_text.to_str().unwrap().to_owned(), done))
            }
            _ => None,
        })
        .collect()
}

/// An item row of the economy log: item, pieces, reason.
type ItemRow = (i32, i32, i16);
/// A gold row of the economy log: gold, reason.
type GoldRow = (i64, i16);

/// The economy rows of `record`.
pub fn rows(record: &ItemTxnRecord) -> (Vec<ItemRow>, Vec<GoldRow>) {
    let mut items = Vec::new();
    let mut gold = Vec::new();
    for entry in &record.log {
        match entry {
            EconomyLogEntry::Item {
                item_id,
                amount,
                reason,
                ..
            } => items.push((*item_id, amount.get(), reason.get())),
            EconomyLogEntry::Gold { delta, reason } => gold.push((delta.get(), reason.get())),
            EconomyLogEntry::Currency { .. } => panic!("no currency row"),
        }
    }
    (items, gold)
}

/// An Action Point row of the economy log (kind 4): the change, reason.
type PointRow = (i64, i16);

/// The economy rows of `record` ([`rows`]) and, apart, its Action Point rows (kind 4).
pub fn rows_and_points(record: &ItemTxnRecord) -> ((Vec<ItemRow>, Vec<GoldRow>), Vec<PointRow>) {
    let mut rest = record.clone();
    let mut points = Vec::new();
    rest.log.retain(|entry| match entry {
        EconomyLogEntry::Currency {
            currency: LoggedCurrency::ActionPoints,
            delta,
            reason,
        } => {
            points.push((delta.get(), reason.get()));
            false
        }
        _ => true,
    });
    (rows(&rest), points)
}

/// The one flag change of `record`: (serial, from, to).
pub fn flag_change(record: &ItemTxnRecord) -> (i64, i16, i16) {
    match &record.ops[..] {
        [
            ItemOpRecord::SetFlag {
                serial, from, to, ..
            },
        ] => (*serial, *from, *to),
        other => panic!("one flag change, got {other:?}"),
    }
}
