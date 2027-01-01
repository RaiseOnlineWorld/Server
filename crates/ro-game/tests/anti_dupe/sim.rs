//! `AntiDupeSim`: one or two hand-ticked channels of Dorion, the in-memory database
//! (`MemCharacterRepo`) and a persistence stub that plays the writer with injected faults, and the
//! invariant checked after every tick (module documentation of `anti_dupe.rs`).

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::future::Future;
use std::num::{NonZeroU32, NonZeroUsize};
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use glam::Vec3;
use rand::SeedableRng;
use ro_content::{
    BoxMode, Content, DropRate, DropReward, DropSlotDef, Item, ItemBase, ItemDef, LevelActor,
    Nation, NpcInitSeed, Placement, PlayerClass, Race, RawBoxLife, Rotation, RuneLayout,
    SellingGroupId, Stat, ValueStatus,
};
use ro_db::{
    AccountRepo, CharacterItem, CharacterRepo, CharacterSnapshot, ItemOpRecord, ItemRepo,
    ItemRepoError, ItemTxnRecord, MemAccountRepo, MemCharacterRepo, NewCharacter, PasswordHash,
    StartGrant, StartItem, TxnFault,
};
use ro_game::effect::Effect;
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceId, InstanceInput,
    ItemDeps, LeaveReason, LootRpc, WorldNotifier,
};
use ro_game::item::service::SealCheck;
use ro_game::item::{
    Container, CountingSerials, ItemTxn, ItemTxnFailure, SlotRef, TxnAction, TxnId, TxnRequest,
    plan,
};
use ro_game::loot::container::EntryState;
use ro_game::loot::{GOLD_ITEM, LootBoxId};
use ro_game::nav::AlwaysWalkable;
use ro_game::npc::NpcConfig;
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::player::{AbnormalType, Player};
use ro_game::unit::{ActorId, Life, PlayerId, UnitRef};
use ro_game::world::{AdmissionId, SaveCommitted};
use ro_game::zone::TcpSessionDeps;
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{
    EGiveItemType, EGoldLossType, EItemDeleteOperationType, EconomyCounterpartKind, EquipmentType,
    ItemFlag,
};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::{BuyingPacket, ItemRuinSlot, SellinPacket};
use ro_protocol::tcp::{SendEquipItem, SendUnequipItem, ServerMoveInventoryStack};
use ro_protocol::udp;
use ro_protocol::ue::ObjectRef;
use ro_util::{AccountId, CharacterId, Clock, Gold, ItemId, ManualClock, NpcId, QuestId, ZoneId};
use tokio::sync::{mpsc, oneshot};

use crate::{common, world};

// ---------------------------------------------------------------- content

/// A stack (weight 2, `BuyPrice` 200).
pub const POTION: ItemId = ItemId(389_010_000);
/// A stack (weight 1, `BuyPrice` 2).
pub const ARROW: ItemId = ItemId(391_010_000);
/// A single item (weight 30, `BuyPrice` 600).
pub const SWORD: ItemId = ItemId(120_010_041);
/// The items of the merchant's list, in [`Op::Buy`]'s index order.
pub const WARES: [ItemId; 3] = [POTION, ARROW, SWORD];
/// A Bag Expansion (`udp.bag.expansion_item`; weight 0): worn by `ServerBagProcess` operation 3 in
/// equipment slot 19 or 20, it opens bag tab 0 or 1 (Phase 4 Task 7).
pub const BAG: ItemId = ItemId(700_011_001);
/// Blades +1 to +4 (Phase 4 Task 11b): +1 becomes +2 for certain, +2 becomes +3 with 50 % and two
/// shards, +3 never becomes +4 (a chance of 0); every attempt costs 100 gold and a scroll.
pub const BLADES: [ItemId; 4] = [
    ItemId(120_020_001),
    ItemId(120_020_002),
    ItemId(120_020_003),
    ItemId(120_020_004),
];
/// Nyra of level 5 to 7: each rises with 50 % for 50 gold and a scroll of its own, or falls to level 5.
pub const NYRAS: [ItemId; 3] = [
    ItemId(620_012_005),
    ItemId(620_012_006),
    ItemId(620_012_007),
];
/// An earring +1 and +2 (final review, the accessory window): +1 becomes +2 with 50 % for 100 gold, a
/// second +1, a scroll and two shards.
pub const EARRINGS: [ItemId; 2] = [ItemId(310_500_108), ItemId(310_500_109)];
pub const EARRING_SCROLL: ItemId = ItemId(379_165_000);
pub const EARRING_SHARD: ItemId = ItemId(370_021_000);
/// `2500 Max HP Increase`, several uses in one piece (`Kind` 255): its uses are its duration. The mega
/// potions are no use here, the official trade refuses them by number (`udp.trade.refused_item_a`).
pub const PACK: ItemId = ItemId(800_016_000);
/// The web shop product that gives one [`PACK`] of [`PRODUCT_USES`].
pub const PACK_PRODUCT: i32 = 276;
pub const PRODUCT_USES: i32 = 10;
/// `Character Name Change`.
pub const NAME_SCROLL: ItemId = ItemId(810_410_200);
/// Elite Premium's coupon (`IsPremiumCoupon`): its `Duration` in hours of the premium (K199).
pub const COUPON: ItemId = ItemId(810_410_100);
pub const COUPON_HOURS: i32 = 720;
/// "Faction Change Scroll" and "Gender Change" (`ro_game::character_service`).
pub const NATION_SCROLL: ItemId = ro_game::character_service::NATION_SCROLL;
pub const RACE_SCROLL: ItemId = ro_game::character_service::RACE_SCROLL;
/// `Dino (Xmas)` (`Kind` 222), `Rae` (`Kind` 221) and the emote `Cheer` (`Kind` 223) with the skills of
/// `magic_types/rows.rs` (the items of `animals/setup.rs`).
pub const MOUNT: ItemId = ItemId(810_450_430);
pub const PET: ItemId = ItemId(508_149_100);
pub const EMOTE: ItemId = ItemId(800_550_010);
pub const ANIMALS: [ItemId; 3] = [MOUNT, PET, EMOTE];
/// A chest that always gives one [`PACK`] with [`CHEST_USES`] uses, its row naming them as pieces
/// (G-P4-180).
pub const PACK_CHEST: ItemId = ItemId(385_151_000);
pub const CHEST_USES: i32 = 25;
/// The key of the orders' tokens. A fixture, not a credential.
fn shop_key() -> ro_game::cash_shop::token::ShopKey {
    ro_game::cash_shop::token::ShopKey::new([7; ro_game::cash_shop::token::KEY_BYTES])
}
pub const SCROLL: ItemId = ItemId(379_221_000);
pub const NYRA_SCROLL: ItemId = ItemId(379_263_000);
pub const SHARD: ItemId = ItemId(370_014_000);
/// A costume (item kind 252): the one item with a time limit the bank takes (Phase 4 Task 8).
pub const CAPE: ItemId = ItemId(810_431_000);
const COSTUME_KIND: i32 = 252;
/// The other costume of the cross exchange group of [`CAPE`] (Phase 4 Task 11c).
pub const OTHER_CAPE: ItemId = ItemId(810_437_000);
/// What a cross exchange and a recovery cost.
pub const SERVICE_PRICE: Gold = Gold(100);
/// A bound sword and its free version (the recovery), and the inputs and the output of the two recipes
/// of the item combine: the first one succeeds half the time, the second one keeps the gem when it fails.
pub const BOUND_SWORD: ItemId = ItemId(121_210_047);
pub const FREE_SWORD: ItemId = ItemId(121_210_046);
pub const GEM: ItemId = ItemId(610_021_032);
pub const PURE_GEM: ItemId = ItemId(610_011_032);
pub const ORB: ItemId = ItemId(371_007_000);
pub const RECIPE: i32 = 1;
pub const KEEPING_RECIPE: i32 = 2;
/// The professions (Phase 4 Task 32): a craft turns [`GEM`] and two [`ORB`]s into a [`SWORD`], the rule
/// turns that into three orbs, each for [`SERVICE_PRICE`]; the second recipe cools down for a minute.
pub const CRAFT_RECIPE: &str = "/Game/Test/Exchanging/Sword.Sword";
pub const COOLING_RECIPE: &str = "/Game/Test/Exchanging/Cooling.Cooling";
pub const DISMANTLE_RULE: &str = "/Game/Test/Dismantle/Sword.Sword";
/// The experience of a craft.
pub const CRAFT_XP: i64 = 10;
/// A fishing area beside the characters: a bite after 2 s for a bait, a sure catch 1 s later.
pub const FISH_AREA: &str = "FishArea1";
pub const ROD: ItemId = ItemId(390_110_000);
pub const BAIT: ItemId = ItemId(650_004_160);
pub const FISH: ItemId = ItemId(651_001_000);
/// A gathering node at the characters' feet: a herb every 2 s with the bare hands.
pub const NODE: &str = "Herbalism_C_1";
pub const HERB: ItemId = ItemId(616_500_000);
/// The quest paths (Phase 5 acceptance, line 6; `sim/quests.rs`): the quest giver, 4 m west of the
/// characters, offers [`BOUNTY`], [`MAIL`] and [`TRIP`]; [`MAIL`] ends at the potion merchant.
const GIVER: &str = "AgathaQuest";
const GIVER_NPC: i32 = 7114;
const GIVER_AT: Vec3 = Vec3::new(HOME.x - 400.0, HOME.y, HOME.z);
/// Stacks a quest asks for and gives.
pub const HIDE: ItemId = ItemId(910_253_000);
pub const TOKEN: ItemId = ItemId(910_254_000);
/// The single item the accept of [`MAIL`] hands over.
pub const LETTER: ItemId = ItemId(910_352_000);
/// A stack: one of it is the price of a "Teleport (Item)" of [`TRIP`].
pub const TRIP_SCROLL: ItemId = ItemId(910_353_000);
/// A stack: what the skill quests cost.
pub const BOOK: ItemId = ItemId(910_354_000);
/// Repeatable at once: three [`HIDE`]s for two [`TOKEN`]s and [`BOUNTY_GOLD`].
pub const BOUNTY: QuestId = QuestId(21);
pub const BOUNTY_HIDES: u32 = 3;
pub const BOUNTY_TOKENS: u32 = 2;
pub const BOUNTY_GOLD: i64 = 100;
/// A delivery: its accept gives a [`LETTER`], its turn-in at the merchant takes it for [`MAIL_GOLD`].
pub const MAIL: QuestId = QuestId(25);
pub const MAIL_GOLD: i64 = 50;
/// A quest with "Teleport (Item)": one [`TRIP_SCROLL`] to the slot beside the characters, then
/// [`TRIP_COOLDOWN_S`] seconds. Never turned in.
pub const TRIP: QuestId = QuestId(11);
pub const TRIP_COOLDOWN_S: u32 = 30;
const TRIP_SLOT: &str = "SimQuestSlot";
const TRIP_SLOT_AT: Vec3 = Vec3::new(HOME.x, HOME.y + 50.0, HOME.z);
/// The quests of the wheel, for one player each.
pub const WHEEL_QUESTS: [QuestId; 2] = [QuestId(41), QuestId(42)];
/// The skills of the two skill quests of the characters' class (Warlord of Karus, from level 1): item
/// group 1 costs [`SKILL_GOLD`] and [`SKILL_BOOKS`] books, group 2 [`SKILL_BOOKS_ALONE`] books.
pub const SKILLS: [i32; 2] = [501, 502];
pub const SKILL_GOLD: i64 = 1_000;
pub const SKILL_BOOKS: u32 = 2;
pub const SKILL_BOOKS_ALONE: u32 = 5;
/// A one-handed blade of the common class without a socket, and the stones of the rune socket: a
/// Genesis opens the socket, a common rune writes it (60 %), a Destruction clears it.
pub const RUNE_BLADE: ItemId = ItemId(121_900_001);
pub const GENESIS: ItemId = ItemId(508_150_107);
pub const COMMON_RUNE: ItemId = ItemId(508_150_101);
pub const DESTRUCTION: ItemId = ItemId(508_150_105);
/// The fees of a common item (`ro_content::rune::rune_fee`): a new socket, and every other stone.
pub const OPEN_FEE: i64 = 10_000_000;
pub const RUNE_FEE: i64 = 1_000_000;
/// A magic the content does not hold: its landing has no cooldown, no MP and no effect, so the
/// landing's apply judges and consumes its item alone.
const NO_MAGIC: ro_content::MagicId = ro_content::MagicId(1);
/// The potion merchant's list (Dorion's Althea sells list 253).
const LIST: SellingGroupId = SellingGroupId(253);
const MERCHANT: &str = "AltheaPotionMerchant3";
const MERCHANT_NPC: i32 = 7111;
const WORLD_SETTINGS: &str = "WorldSettings_1";
/// Where the characters stand: Dorion's Karus town point.
pub const HOME: Vec3 = Vec3::new(-103_610.0, -2891.0, -56.0);
/// The monster stands 3 m east, the merchant 5 m north.
const MONSTER_AT: Vec3 = Vec3::new(HOME.x + 300.0, HOME.y, HOME.z);
const MERCHANT_AT: Vec3 = Vec3::new(HOME.x, HOME.y + 500.0, HOME.z);
const MONSTER_HP: i32 = 1500;
/// The banker (Phase 4 Task 8), 4 m south of the characters.
const BANKER: &str = "ProteanBanka2";
const BANKER_NPC: i32 = 9029;
const BANKER_AT: Vec3 = Vec3::new(HOME.x, HOME.y - 400.0, HOME.z);
/// The gold carry cap (`GoldCarryCap`).
pub const CAP: Gold = Gold(2_100_000_000);
const MAX_WEIGHT: i32 = 5000;
/// The tick (20 Hz).
pub const TICK: Duration = Duration::from_millis(50);
/// How long a leaving player waits for its pending exchanges (`pending_deadline`).
pub const PENDING_DEADLINE: Duration = Duration::from_secs(30);
const START_MILLIS: i64 = 1_800_000_000_000;
/// The box life of the tests that need a box to stay (seconds).
const LONG_BOX_LIFE_S: f32 = 600.0;

#[path = "sim/bank.rs"]
mod bank;
#[path = "sim/build.rs"]
mod build;
#[path = "sim/chests.rs"]
mod chests;
#[path = "sim/clan.rs"]
mod clan;
#[path = "sim/commit.rs"]
mod commit;
#[path = "sim/fixture.rs"]
mod fixture;
#[path = "sim/invariant.rs"]
mod invariant;
#[path = "sim/market.rs"]
mod market;
#[path = "sim/packs.rs"]
mod packs;
#[path = "sim/quests.rs"]
mod quests;
#[path = "sim/requests.rs"]
mod requests;
#[path = "sim/rewards.rs"]
mod rewards;
#[path = "sim/stall.rs"]
mod stall;
#[path = "sim/steps.rs"]
mod steps;
#[path = "sim/trade.rs"]
mod trade;

pub use bank::BankStats;
use bank::{is_bank_transfer, logged};
pub use clan::{BANK_SLOTS, ClanStats, FOUNDER, LEADER, MATERIAL, MEMBER};
use fixture::no_runes;
pub use fixture::{content, inv, ready};
pub use market::{MarketSide, MarketStats, Stores, entries};
pub use packs::PackStats;
pub use quests::{QuestStats, skill_path};

// ---------------------------------------------------------------- the persistence stub

/// A fault the persistence stub injects into one item transaction (plan Phase 3 Task 33).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// The database refuses the transaction before its commit (`TxnFault::Refuse`): nothing is
    /// written, the answer is a conflict.
    Refuse,
    /// The commit comes `ticks` ticks late; the character's later jobs wait behind it, as they wait
    /// behind a slow statement of the writer.
    Delay { ticks: u32 },
    /// The transaction commits and its answer never arrives (`TxnFault::LoseAnswer`): the writer
    /// answers that the outcome is unknown, or (every other such job) ends without an answer.
    CrashBeforeReply,
    /// The transaction commits at once and its answer arrives one tick late, after the answers of
    /// later jobs. The instance reads a player's answers oldest first, so for it this is a one-tick
    /// delay of the job's answer and of the answers of the player's later jobs.
    Reorder,
}

/// What became of a job's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reply {
    /// Not sent yet.
    Waiting,
    /// Held back until the step (Reorder).
    HeldUntil(u64),
    /// Sent or dropped in the step.
    Delivered(u64),
}

/// A loot entry: the restart, the channel, the box and the slot.
type EntryKey = (u64, usize, LootBoxId, usize);

/// One item transaction job the stub took.
#[derive(Debug)]
pub struct Job {
    character: CharacterId,
    /// The entry a pick-up holds (`LootItem`'s box and slot).
    claim: Option<EntryKey>,
    presence: u64,
    /// An Exchange (it names a counterpart): applied in memory only after its commit. Otherwise a
    /// write-behind Rearrange or Consume, applied in memory when it was queued.
    exchange: bool,
    /// The item pieces and the gold the record's own ops change.
    items: BTreeMap<ItemId, i64>,
    /// The pieces used in memory the record carries (K173 (1)), taken before its ops: memory took
    /// them before the job was queued, whatever the job's class.
    carried: BTreeMap<ItemId, i64>,
    gold: i64,
    /// The change of the gold in the account's bank (Phase 4 Task 8).
    bank_gold: i64,
    record: ItemTxnRecord,
    done: Option<oneshot::Sender<Result<(), ItemTxnFailure>>>,
    fault: Option<Fault>,
    commit_at: Option<u64>,
    /// The database answered.
    finished: bool,
    /// The database holds the transaction.
    committed: bool,
    result: Option<Result<(), ItemTxnFailure>>,
    reply: Reply,
    seq: usize,
    /// The place among every job of the stub (item transactions and saves): the writer's order.
    order: u64,
    /// A side of a trade (Phase 4 Task 10): the job of the other side.
    partner: Option<usize>,
    /// The whole trade, on the job of its first side (which also holds the answer).
    trade: Option<ro_db::TradeRecord>,
    /// The owner's half of a payment of the market (Phase 6 Task 15) or of a clan (P9-416), until it is
    /// written.
    social: Option<market::Payment>,
}

/// One character save the stub took (K173 (1)): it carries the pieces used in memory, so it is
/// written in its character's order, behind the item transactions queued before it, as the writer
/// does.
#[derive(Debug)]
pub struct SaveJob {
    character: CharacterId,
    presence: u64,
    snapshot: CharacterSnapshot,
    done: Option<oneshot::Sender<SaveCommitted>>,
    order: u64,
    finished: bool,
}

/// One quest job the stub took (an abandon, a spin of the wheel; Phase 5): written in its character's
/// order with its injected fault. It moves no item and no gold.
#[derive(Debug)]
pub struct QuestJobEntry {
    character: CharacterId,
    record: ro_db::QuestJobRecord,
    done: Option<oneshot::Sender<Result<(), ro_game::persist::QuestJobFailure>>>,
    fault: Option<Fault>,
    commit_at: Option<u64>,
    /// The database answered.
    finished: bool,
    /// The database holds it.
    committed: bool,
    result: Option<Result<(), ro_game::persist::QuestJobFailure>>,
    reply: Reply,
    /// The place among every job of the stub: the writer's order.
    order: u64,
}

impl Job {
    fn delivered_by(&self, step: u64) -> bool {
        matches!(self.reply, Reply::Delivered(at) if at <= step)
    }
}

/// What the run saw, for the vacuum guards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    pub jobs: usize,
    pub exchanges_committed: usize,
    pub write_behind_committed: usize,
    pub refused: usize,
    pub delayed: usize,
    pub crashed: usize,
    pub reordered: usize,
    pub kicked: usize,
    pub handovers: usize,
    pub loot_commits: usize,
    /// Answers `SerialTaken` (a new item's serial the database holds already, K58).
    pub taken: usize,
    /// Loot boxes whose life ended, and of them those with an entry claimed at their end.
    pub expired: usize,
    pub expired_claimed: usize,
    pub checks: usize,
    /// Committed write-behind changes that took an item off the equipment and put another on in
    /// one transaction (the two-handed take-off's two-move Rearrange, E2E-A fix round).
    pub take_offs: usize,
    /// Consumable uses kept in memory (a cast's item, K173 (1)) that took pieces.
    pub kept_uses: usize,
    /// Committed item transactions that carried pieces used in memory, by class.
    pub carried_by_exchange: usize,
    pub carried_by_write_behind: usize,
    /// Saves written, and the decrements they carried (K173 (1)).
    pub saves: usize,
    pub save_decrements: usize,
    /// Clean leaves whose next entry loaded exactly the memory they left.
    pub clean_leaves: usize,
    /// Of them, those whose leave save carried at least one item decrement (K173 re-review m-3).
    pub clean_leaves_with_uses: usize,
    /// `ServerBagProcess` operations planned into a Rearrange (Phase 4 Task 7).
    pub bag_ops: usize,
    /// Committed write-behind changes that touched a bag slot (container 4), and of them those
    /// that carried a use kept in memory (G-P3-144).
    pub bag_commits: usize,
    pub bag_carried: usize,
    /// Of the bag commits, those that merged two stacks (K186), and of them those that carried uses
    /// of both stacks (K176).
    pub bag_merges: usize,
    pub bag_merges_carrying_both: usize,
    /// Bag requests sent while an exchange of the player waited: none may be carried out.
    pub bag_while_pending: usize,
    /// Committed removals of a worn bag whose rental ended.
    pub bags_expired: usize,
    /// Upgrade attempts committed (Phase 4 Task 11b), and of them those that left an item (a result, a
    /// fall back) and those that destroyed it.
    pub upgrades: usize,
    pub upgraded: usize,
    pub upgrades_destroyed: usize,
    /// Upgrade requests sent while an exchange of the player waited: none may start.
    pub upgrade_while_pending: usize,
    /// What the bank requests came to (Phase 4 Task 8).
    pub bank: BankStats,
    /// Item services committed (Phase 4 Task 11c): cross exchanges, recoveries, combinations that gave an
    /// item and those that failed, and the requests sent while an exchange waited (none may start).
    pub cross_exchanges: usize,
    pub recoveries: usize,
    pub combined: usize,
    pub combine_failures: usize,
    /// Committed crafts, dismantlings and catches (Phase 4 Task 32).
    pub crafted: usize,
    pub dismantled: usize,
    pub fish_caught: usize,
    /// Committed turns at the gathering node (Phase 5 Task 15b).
    pub gathered: usize,
    /// Committed locks and unlocks, and of them those that created the account's password.
    pub protections: usize,
    pub first_protections: usize,
    pub service_while_pending: usize,
    /// Committed removals of other items whose time had passed (K191), by item.
    pub items_expired: usize,
    /// Trades (Phase 4 Task 10): committed, of them those that carried a use kept in memory, that moved
    /// gold, and that handed an item over under its serial; trade requests sent while an exchange of a side
    /// waited (none may start).
    pub trades: usize,
    pub trades_carrying: usize,
    pub trades_with_gold: usize,
    pub trades_keeping_serials: usize,
    pub trade_windows: usize,
    /// Accessory attempts, new names and web shop orders committed (final review).
    pub accessories: usize,
    pub renamed: usize,
    pub orders: usize,
    pub packs: PackStats,
    /// What the quest paths came to (Phase 5).
    pub quests: QuestStats,
    /// Committed premium coupons, nation changes, race changes, job changes and registrations of a mount, a
    /// pet or an emote (Phase 8 Task 11).
    pub coupons: usize,
    pub nations: usize,
    pub races: usize,
    pub job_changes: usize,
    pub animals: usize,
}

/// The in-memory database's totals of one character and its account's bank.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DbState {
    /// The character's items and those of the bank.
    items: Vec<CharacterItem>,
    totals: BTreeMap<ItemId, i64>,
    /// The character's own pieces, without the bank.
    own: BTreeMap<ItemId, i64>,
    gold: i64,
    bank_gold: i64,
}

/// Whose an item the database stores is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Character(CharacterId),
    Account(AccountId),
}

fn totals_of(pairs: impl Iterator<Item = (ItemId, i64)>) -> BTreeMap<ItemId, i64> {
    let mut out: BTreeMap<ItemId, i64> = BTreeMap::new();
    for (item, n) in pairs {
        *out.entry(item).or_default() += n;
    }
    out.retain(|_, n| *n != 0);
    out
}

fn sub(a: &BTreeMap<ItemId, i64>, b: &BTreeMap<ItemId, i64>) -> BTreeMap<ItemId, i64> {
    totals_of(
        a.iter()
            .map(|(k, v)| (*k, *v))
            .chain(b.iter().map(|(k, v)| (*k, -v))),
    )
}

/// The persistence stub: it reads the jobs of every channel, keeps one FIFO per character (the
/// writer's order) for the item transactions and the saves, commits them into the in-memory
/// database with the injected faults and answers them. A save carries the uses kept in memory
/// (K173 (1)), so it keeps its place in the order; none is queued for players without a connection
/// (the sim's), and `AntiDupeSim::save` writes one directly
/// (`stale_snapshot_never_moves_an_item_back`).
pub struct Stub {
    jobs: Vec<Job>,
    /// The character saves, in the order they were taken (K173 (1)).
    saves: Vec<SaveJob>,
    /// The quest jobs, in the order they were taken (Phase 5).
    quest_jobs: Vec<QuestJobEntry>,
    /// The next job's place in the writer's order.
    next_order: u64,
    /// One fault per item transaction job, taken in the order the jobs arrive (`None`: none).
    faults: VecDeque<Option<Fault>>,
    /// No job commits while set (a database that does not answer for a while).
    pub paused: bool,
    /// The next step commits the jobs of this character newest first (a writer that broke the
    /// per-character order: a stale write).
    reversed: Option<CharacterId>,
    /// Pieces the committed write-behind transactions destroyed without a log row (a destroy, a use).
    unlogged_destroyed: BTreeMap<ItemId, i64>,
    /// Every serial's item: from the database, the memory and every record's new items.
    serial_items: HashMap<i64, ItemId>,
    /// The entries of pick-ups refused for a taken serial, whose instance draws again (K58).
    retry_claims: Vec<(CharacterId, EntryKey)>,
    pub stats: Stats,
}

impl Stub {
    fn new() -> Self {
        Self {
            jobs: Vec::new(),
            saves: Vec::new(),
            quest_jobs: Vec::new(),
            next_order: 0,
            faults: VecDeque::new(),
            paused: false,
            reversed: None,
            unlogged_destroyed: BTreeMap::new(),
            serial_items: HashMap::new(),
            retry_claims: Vec::new(),
            stats: Stats::default(),
        }
    }

    /// The jobs of `character` the database has not answered.
    fn unfinished(&self, character: CharacterId) -> bool {
        self.jobs
            .iter()
            .any(|j| j.character == character && !j.finished)
            || self
                .saves
                .iter()
                .any(|j| j.character == character && !j.finished)
            || self
                .quest_jobs
                .iter()
                .any(|j| j.character == character && !j.finished)
    }

    /// The next place in the writer's order.
    fn order(&mut self) -> u64 {
        self.next_order += 1;
        self.next_order
    }

    /// The item of a serial memory or the database held.
    fn item_of(&self, serial: i64) -> ItemId {
        *self
            .serial_items
            .get(&serial)
            .unwrap_or_else(|| panic!("serial {serial} is unknown"))
    }

    /// The pieces the decrements take, per item (negative).
    fn decrements_of(&self, decrements: &[ro_db::ItemDecrement]) -> BTreeMap<ItemId, i64> {
        totals_of(
            decrements
                .iter()
                .map(|d| (self.item_of(d.serial), -i64::from(d.by))),
        )
    }

    fn delta_of(&mut self, record: &ItemTxnRecord) -> BTreeMap<ItemId, i64> {
        let mut pairs = Vec::new();
        for op in &record.ops {
            let item_of = |serial: &i64, map: &HashMap<i64, ItemId>| {
                *map.get(serial)
                    .unwrap_or_else(|| panic!("serial {serial} of a record is unknown"))
            };
            match op {
                ItemOpRecord::Create { item, .. } => {
                    self.serial_items.insert(item.serial, ItemId(item.item_id));
                    pairs.push((ItemId(item.item_id), i64::from(item.amount)));
                }
                ItemOpRecord::Delete { serial, amount, .. } => {
                    pairs.push((item_of(serial, &self.serial_items), -i64::from(*amount)));
                }
                ItemOpRecord::SetAmount {
                    serial, from, to, ..
                } => pairs.push((
                    item_of(serial, &self.serial_items),
                    i64::from(*to) - i64::from(*from),
                )),
                ItemOpRecord::Decrement { serial, by, .. } => {
                    pairs.push((item_of(serial, &self.serial_items), -i64::from(*by)));
                }
                ItemOpRecord::Become { from, to, .. } => {
                    pairs.push((ItemId(*from), -1));
                    pairs.push((ItemId(*to), 1));
                }
                ItemOpRecord::Move { .. }
                | ItemOpRecord::Swap { .. }
                | ItemOpRecord::SetDuration { .. }
                | ItemOpRecord::SetExpiry { .. }
                | ItemOpRecord::SetFlag { .. } => {}
            }
        }
        totals_of(pairs.into_iter())
    }
}

// ---------------------------------------------------------------- the sim

/// One channel of Dorion: a hand-ticked instance and the jobs its persistence handle queued.
pub struct Channel {
    pub instance: Instance,
    inbound: mpsc::Sender<InstanceInput>,
    jobs: mpsc::Receiver<PersistJob>,
    /// The password checks of its players: [`AntiDupeSim::protect`] answers them.
    checks: mpsc::Receiver<SealCheck>,
    /// The questions of its players for their waiting rewards (`game.pending_reward`, G-P8-73): each step
    /// answers them from the database while the desk is open ([`AntiDupeSim::reward_desk_open`]).
    reward_queries: mpsc::Receiver<ro_game::reward::desk::RewardQuery>,
}

/// Where a character is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// In channel `channel` as `player`.
    In { channel: usize, player: PlayerId },
    /// Left its channel (or was disconnected): enters `to` once the database answered every job of
    /// it (the handover barrier: its final save would be queued behind them) and of the other
    /// characters of its account (World's barrier is the account's, Phase 4 Task 8).
    Transit { to: usize },
    /// Out of the game: another character of its account plays (World keeps one per account).
    Parked,
}

/// A character of the sim.
#[derive(Debug, Clone)]
pub struct Char {
    pub id: CharacterId,
    pub account: AccountId,
    pub admission: AdmissionId,
    pub at: At,
    presence: u64,
    /// The channel a requested leave goes to.
    leaving_to: Option<usize>,
    /// The character of the account that enters in its place (a relog).
    relog_to: Option<usize>,
    /// What a clean leave must leave in the database (K173 (1), fix round 1 I-2): the presence and
    /// memory (gold; serial, container, slot, pieces) when the leave was asked with no exchange
    /// pending, after its save took the uses kept in memory, and whether that save carried at least
    /// one use (K173 re-review m-3). Checked at the next entry when every job of that presence
    /// committed.
    left_with: Option<(u64, Stored, bool)>,
    /// The packs it held then and their uses.
    left_uses: Vec<(i64, i32)>,
}

/// Gold and the items (serial, container, slot, pieces), sorted.
type Stored = (i64, Vec<(i64, u8, u16, u32)>);

/// Gold and an inventory as (slot, item, pieces), by slot.
pub type Holding = (i64, Vec<(u16, ItemId, u32)>);

/// The start of a character: its gold and its inventory (slot, item, pieces).
#[derive(Debug, Clone)]
pub struct Start {
    pub gold: i64,
    pub items: Vec<(u16, ItemId, u32)>,
}

/// What sets single start items apart from plain ones, by their inventory slot.
#[derive(Debug, Clone, Copy, Default)]
pub struct Marks<'a> {
    /// The item ends after so many hours (K191).
    pub timed: &'a [(u16, i64)],
    pub flagged: &'a [(u16, ItemFlag)],
    /// The duration left of a worn item.
    pub worn: &'a [(u16, i32)],
}

/// One loot entry as last seen.
#[derive(Debug, Clone, Copy)]
struct SeenEntry {
    item: ItemId,
    count: i64,
    /// The latest state seen: 0 available, 1 claimed, 2 taken.
    state: u8,
}

/// The anti-dupe simulation (module documentation of `anti_dupe.rs`).
pub struct AntiDupeSim {
    pub content: Arc<Content>,
    pub clock: Arc<ManualClock>,
    pub repo: Arc<MemCharacterRepo>,
    pub channels: Vec<Channel>,
    pub chars: Vec<Char>,
    pub stub: Stub,
    step_no: u64,
    next_admission: u64,
    next_actor: u64,
    /// The totals the characters started with.
    initial: BTreeMap<ItemId, i64>,
    initial_gold: i64,
    /// The last character of each account that was in a channel (Phase 4 Task 8).
    last_played: BTreeMap<AccountId, usize>,
    /// Loot entries seen, by restart, channel, box and slot.
    seen: BTreeMap<EntryKey, SeenEntry>,
    /// The boxes of this run of the channels seen at the last observation.
    live_boxes: BTreeSet<(usize, LootBoxId)>,
    /// Restarts of the channels so far (new serial ranges).
    restarts: u64,
    /// The uses of every pack as last seen in the database and in memory.
    stored_uses: BTreeMap<i64, i32>,
    memory_uses: BTreeMap<i64, i32>,
    /// The web shop orders made so far.
    orders: Vec<(i64, AccountId)>,
    /// The market, in the runs that have one (Phase 6 Task 15).
    pub market: Option<MarketSide>,
    /// The clans, in the runs that have them (P9-416).
    pub clan: Option<clan::ClanSide>,
    /// Whether the steps answer the questions for waiting rewards (G-P8-73); closed, the questions are
    /// dropped unanswered, as by a desk whose database failed, and the instances ask again later.
    pub reward_desk_open: bool,
}

fn channel(
    index: usize,
    content: &Arc<Content>,
    clock: &Arc<ManualClock>,
    serial_base: i64,
) -> Channel {
    let (inbound, rx) = mpsc::channel(256);
    let (world_tx, _) = mpsc::channel(1);
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(4096).unwrap());
    let (desk, checks) = mpsc::channel(4);
    let (reward_desk, reward_queries) = mpsc::channel(16);
    let number = u16::try_from(index + 1).unwrap();
    let deps = InstanceDeps {
        config: InstanceConfig {
            tick_hz: NonZeroU32::new(20).unwrap(),
            inbound_capacity: NonZeroUsize::new(256).unwrap(),
            player_actor_ids: ActorIdRange {
                first: 9000,
                last: 99_999,
            },
        },
        clock: clock.clone(),
        nav: Arc::new(AlwaysWalkable),
        systems: Vec::new(),
        world: WorldNotifier::new(world_tx),
        session: TcpSessionDeps {
            content: content.clone(),
            social: SocialPorts {
                chat_url: "https://chat.example.test:9443/".to_owned(),
                auction_url: "https://auction.example.test:9444/".to_owned(),
                clan_url: "https://clan.example.test:9096/".to_owned(),
            },
            events: ServerEvents::default(),
            speed_check: ro_game::movement::SpeedCheckConfig::K91,
            movement: ro_game::movement::MovementConfig::default(),
            wire: ro_protocol::wire_dump::WireDump::off(),
            transfers: Arc::new(ro_game::world::NoTransfers),
            server_zone: ro_game::server_zone::ServerZone::default(),
            server: ro_game::server_number::ServerNumber::DEVELOPMENT,
        },
        persist,
        save_interval: Duration::from_secs(3600),
        rng: Box::new(rand::rngs::StdRng::seed_from_u64(33 + u64::from(number))),
        items: ItemDeps {
            serials: Some(Box::new(CountingSerials::starting_at(serial_base))),
            gold_carry_cap: CAP,
            pending_deadline: PENDING_DEADLINE,
            test_shop_open: true,
            helper_every_channel: false,
            permissive_equip: true,
            seal_desk: Some(desk),
            shop_key: Some(shop_key()),
            rewards: Some(reward_desk),
            broken_pool: None,
        },
    };
    let def = InstanceDef {
        name: format!("Dorion {number}"),
        zone: ZoneId(common::DORION),
        channel: number,
    };
    let mut instance = Instance::new(InstanceId(u32::from(number)), def, deps, rx);
    let setup = ZoneSetup::from_content(
        content,
        ZoneId(common::DORION),
        u32::from(number),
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
    instance.set_zone(setup).unwrap();
    instance.populate_zone_npcs(NpcConfig {
        max_per_instance: NonZeroU32::new(100).unwrap(),
    });
    // The characters are of level 1; the wheel's other rules stay (`sim/quests.rs`).
    instance.set_wheel_settings(ro_game::quest::wheel::WheelSettings {
        minimum_level: 1,
        ..ro_game::quest::wheel::WheelSettings::default()
    });
    Channel {
        instance,
        inbound,
        jobs,
        checks,
        reward_queries,
    }
}

/// Queues a character save the stub took, in its character's order (K173 (1)).
fn queue_save(
    stub: &mut Stub,
    chars: &[Char],
    snapshot: CharacterSnapshot,
    done: Option<oneshot::Sender<SaveCommitted>>,
) {
    let character = snapshot.id;
    let presence = chars
        .iter()
        .find(|ch| ch.id == character)
        .map_or(0, |ch| ch.presence);
    let order = stub.order();
    stub.saves.push(SaveJob {
        character,
        presence,
        snapshot,
        done,
        order,
        finished: false,
    });
}

/// Whether `record` is a box entry's pick-up: the ground's item of `EGiveItemType::MonsterDrop`
/// or gold of `EGoldLossType::NpcDrop` (a player's ground item, D-2, has its own server reason).
fn is_pick_up(record: &ItemTxnRecord) -> bool {
    let ground = u8::from(EconomyCounterpartKind::Ground);
    record.counterpart.is_some_and(|c| c.kind == ground)
        && record.log.iter().any(|e| match e {
            ro_db::EconomyLogEntry::Item { reason, .. } => {
                reason.get() == i16::from(u8::from(EGiveItemType::MonsterDrop))
            }
            ro_db::EconomyLogEntry::Gold { reason, .. } => {
                reason.get() == i16::from(u8::from(EGoldLossType::NpcDrop))
            }
            ro_db::EconomyLogEntry::Currency { .. } => false,
        })
}

/// What a pick-up gives: the item and its pieces, or [`GOLD_ITEM`] and the gold.
fn picked_of(record: &ItemTxnRecord) -> (ItemId, i64) {
    let mut out = (ItemId(0), 0);
    for e in &record.log {
        out = match e {
            ro_db::EconomyLogEntry::Item {
                item_id, amount, ..
            } => (ItemId(*item_id), i64::from(amount.get())),
            ro_db::EconomyLogEntry::Gold { delta, .. } => (GOLD_ITEM, delta.get()),
            ro_db::EconomyLogEntry::Currency { .. } => continue,
        };
    }
    out
}

/// Whether `record` moves an item out of the equipment and another into it (container 3), as the
/// two-handed take-off does.
fn is_take_off(record: &ItemTxnRecord) -> bool {
    const EQUIPMENT: i16 = 3;
    let moves = || {
        record.ops.iter().filter_map(|op| match op {
            ro_db::ItemOpRecord::Move { from, to, .. } => Some((from.container, to.container)),
            _ => None,
        })
    };
    moves().any(|(from, _)| from == EQUIPMENT) && moves().any(|(_, to)| to == EQUIPMENT)
}

/// Whether `record` names a bag slot (container 4, Phase 4 Task 7).
fn touches_a_bag(record: &ItemTxnRecord) -> bool {
    const BAG_CONTAINER: i16 = 4;
    record.ops.iter().any(|op| match op {
        ro_db::ItemOpRecord::Move { from, to, .. } => {
            from.container == BAG_CONTAINER || to.container == BAG_CONTAINER
        }
        ro_db::ItemOpRecord::Swap { a, b } => {
            a.0.container == BAG_CONTAINER || b.0.container == BAG_CONTAINER
        }
        ro_db::ItemOpRecord::SetAmount { at, .. } | ro_db::ItemOpRecord::Delete { at, .. } => {
            at.container == BAG_CONTAINER
        }
        _ => false,
    })
}

/// Whether `record` is an Exchange: it has another side, or it writes an item row, which no Consume
/// and no Rearrange does (D-8; an expired bag leaves without another side), or it changes an item's
/// protection, which writes no row.
fn is_exchange(record: &ItemTxnRecord) -> bool {
    record.counterpart.is_some()
        || record
            .log
            .iter()
            .any(|entry| matches!(entry, ro_db::EconomyLogEntry::Item { .. }))
        || is_protection(record)
}

/// Whether `record` locks or unlocks an item.
fn is_protection(record: &ItemTxnRecord) -> bool {
    let set = |op: &ItemOpRecord| matches!(op, ItemOpRecord::SetFlag { .. });
    record.ops.iter().any(set)
}

/// Counts the item service `record` carries out, by the reason of the item it gives (Phase 4 Task 11c).
fn note_service(stats: &mut Stats, record: &ItemTxnRecord) {
    if is_protection(record) {
        stats.protections += 1;
        stats.first_protections += usize::from(record.seal_password.is_some());
    }
    let of = |gain: EGiveItemType| i16::from(u8::from(gain));
    let reasons = record.log.iter().filter_map(|entry| match entry {
        ro_db::EconomyLogEntry::Item { reason, amount, .. } => Some((reason.get(), amount.get())),
        ro_db::EconomyLogEntry::Gold { .. } | ro_db::EconomyLogEntry::Currency { .. } => None,
    });
    let (mut given, mut used, mut taken) = (None, false, None);
    for (reason, amount) in reasons {
        if amount > 0 {
            given = Some(reason);
        } else {
            taken = Some(reason);
        }
        // `DeleteOperationItemExchange`; a chest of the simulation always gives something.
        used |= reason == 13 && amount < 0;
    }
    match given {
        Some(reason) if reason == of(EGiveItemType::CrossExchange) => stats.cross_exchanges += 1,
        Some(reason) if reason == of(EGiveItemType::ItemRecoveryModuleRecover) => {
            stats.recoveries += 1;
        }
        Some(reason) if reason == of(EGiveItemType::ChangeItemModule) => stats.combined += 1,
        None if used => stats.combine_failures += 1,
        _ => {}
    }
    let of = |removal: EItemDeleteOperationType| i16::from(u8::from(removal));
    match (given, taken) {
        (Some(_), Some(reason))
            if reason == of(EItemDeleteOperationType::DeleteOperationCraftingExchange) =>
        {
            stats.crafted += 1;
        }
        (Some(_), Some(reason))
            if reason == of(EItemDeleteOperationType::DeleteOperationDismantle) =>
        {
            stats.dismantled += 1;
        }
        (Some(reason), None) if reason == i16::from(u8::from(EGiveItemType::ObjectDrop)) => {
            let is_herb = record.log.iter().any(|entry| {
                matches!(entry, ro_db::EconomyLogEntry::Item { item_id, .. } if *item_id == HERB.0)
            });
            if is_herb {
                stats.gathered += 1;
            } else {
                stats.fish_caught += 1;
            }
        }
        _ => {}
    }
}

/// The items `record` removes because their time had passed (the economy reason of an expiry).
fn expired_items(record: &ItemTxnRecord) -> Vec<ItemId> {
    let expired = i16::from(u8::from(
        ro_protocol::enums::EItemDeleteOperationType::DeleteOperationExpirationItemTimeOut,
    ));
    record
        .log
        .iter()
        .filter_map(|entry| match entry {
            ro_db::EconomyLogEntry::Item {
                reason, item_id, ..
            } if reason.get() == expired => Some(ItemId(*item_id)),
            _ => None,
        })
        .collect()
}

/// Whether `record` is an upgrade attempt, and whether it left an item (Phase 4 Task 11b).
fn upgrade_of(record: &ItemTxnRecord) -> Option<bool> {
    let used = i16::from(u8::from(
        ro_protocol::enums::EItemDeleteOperationType::DeleteOperationUpgrade,
    ));
    let taken = record.log.iter().any(|entry| {
        matches!(entry, ro_db::EconomyLogEntry::Item { reason, amount, .. }
            if reason.get() == used && amount.get() < 0)
    });
    taken.then(|| {
        record
            .ops
            .iter()
            .any(|op| matches!(op, ItemOpRecord::Become { .. }))
    })
}

/// Whether `record` merges two stacks, at least one of them in a bag (K186).
fn is_bag_merge(record: &ItemTxnRecord) -> bool {
    touches_a_bag(record)
        && matches!(
            record.ops[..],
            [
                ro_db::ItemOpRecord::SetAmount { .. },
                ro_db::ItemOpRecord::Delete { .. }
            ]
        )
}

/// The first serial channel `index` draws after `restarts` restarts: disjoint ranges.
fn serial_base(index: usize, restarts: u64) -> i64 {
    1_000_000 * (i64::try_from(index).unwrap() + 1) + 10_000_000 * i64::try_from(restarts).unwrap()
}
