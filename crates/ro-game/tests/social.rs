//! The social services (Phase 6 Task 4, `ro_game::social`): the one way of a payment from a request to its
//! one end, the owner's task, the projections. No database: the memory repositories of `ro-db`, which
//! follow the rules of the Postgres ones, and their injected faults. The test stands where World is (the
//! `Route`), so it can lose, hold and answer everything that passes; World's own part is tested in
//! `world.rs`. The tests run on paused tokio time.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use glam::Vec3;
use jiff::Timestamp;
use rand::SeedableRng;
use ro_content::{ClanCape, Content, ContentHandle, Item, ItemBase};
use ro_db::clan::{
    ClanChange, ClanCurrency, ClanLogRow, ClanRecord, ClanState, Founding, Recruitment,
};
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, ClanRepo, DbError, ItemTxnRecord, MORPH_ARRAY_LEN,
    MemAccountRepo, MemCharacterRepo, MemClanRepo, MemMarketRepo, NewCharacter, PasswordHash,
    SocialRepoError, StartGrant, TxnFault,
};
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceId, InstanceInput,
    ItemDeps, LeaveReason, WorldNotifier,
};
use ro_game::item::{
    Container, Counterpart, CountingSerials, EconomyReason, Inventory, ItemInstance,
    ItemTxnFailure, NewItem, Receive, SlotRef,
};
use ro_game::movement::SpeedCheckConfig;
use ro_game::nav::AlwaysWalkable;
use ro_game::persist::{
    ItemTxnJob, PersistConfig, PersistHandle, PersistJob, SocialJob, spawn_writer_with,
};
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::social::actor::{ActorDeps, spawn};
use ro_game::social::clan::{
    BoxKeeper, ClanDraft, ClanEvent, ClanNews, ClanRules, Clans, MemberRef, Newcomer,
};
use ro_game::social::{
    ActorPorts, Asker, CharacterSide, ClanAnswer, ClanCommand, ClanHandle, ClanTag, Committing,
    Handing, PaymentEnd, PaymentOutcome, Port, Projection, Receipt, Route, ShowPort, ShownItem,
    SocialChange, SocialCommit, SocialCommitted, SocialDelivery, SocialEvent, SocialInput,
    SocialPayment, SocialRecord, SocialRefusal, SocialRepos, SocialUpdate, Ticket,
};
use ro_game::unit::PlayerId;
use ro_game::world::{AdmissionId, NoTransfers, TransferPort, TransferRequest};
use ro_game::zone::TcpSessionDeps;
use ro_protocol::enums::{EGiveItemType, EGoldLossType, ItemFlag, SpinBoardPriceType};
use ro_util::{CharacterId, ClanId, Clock, Gold, ItemId, ItemSerial, ManualClock, ZoneId};
use tokio::sync::{Semaphore, broadcast, mpsc, watch};

#[path = "social/alliance.rs"]
mod alliance;
#[path = "social/bank.rs"]
mod bank;
#[path = "social/building.rs"]
mod building;
#[path = "social/clan.rs"]
mod clan;
#[path = "social/groups.rs"]
mod groups;
#[path = "social/instance.rs"]
mod instance;
#[path = "social/market.rs"]
mod market;
#[path = "social/owner.rs"]
mod owner;
#[path = "social/settings.rs"]
mod settings;
#[path = "social/whole.rs"]
mod whole;
#[path = "social/writer.rs"]
mod writer;

const START_MS: i64 = 1_800_000_000_000;
const CAP: Gold = Gold(10_000_000);
const START_GOLD: i64 = 5_000;
const START_POINTS: i64 = 500;
const START_ACTION_POINTS: i32 = 40;
/// The admission the test instance's player came in with.
const ADMISSION: AdmissionId = AdmissionId::new(10);
/// Longer than the clock that repairs what was lost.
const REPAIRED: Duration = Duration::from_millis(1_500);
/// Paused time: it passes only once every task waits.
const SETTLED: Duration = Duration::from_millis(1);

const POTION: ItemId = ItemId(389_010_000);
const SWORD: ItemId = ItemId(120_010_041);

fn number(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap()
}

/// The end `ticket` got; panics when it has none yet.
fn ended(end: &mut mpsc::UnboundedReceiver<PaymentEnd>) -> PaymentOutcome {
    end.try_recv().expect("the payment has an end").outcome
}

/// Commits that the test can hold, or lose before anything is written.
struct Gate {
    repos: SocialRepos<MemClanRepo, MemMarketRepo>,
    open: Arc<Semaphore>,
    loses: Arc<AtomicBool>,
}

impl SocialCommit for Gate {
    fn commit(&self, record: SocialRecord) -> Committing {
        let writing = self.repos.commit(record);
        let open = Arc::clone(&self.open);
        let loses = self.loses.swap(false, Ordering::SeqCst);
        Box::pin(async move {
            let _permit = open.acquire().await.unwrap();
            if loses {
                return Err(SocialRepoError::OutcomeUnknown(DbError::Connect(
                    "the connection broke before the commit arrived".to_owned(),
                )));
            }
            writing.await
        })
    }
}

/// The clans, whose single reads the test can hold.
#[derive(Debug)]
struct Reads {
    clans: Arc<MemClanRepo>,
    open: Arc<Semaphore>,
}

impl ClanRepo for Reads {
    async fn load_all(&self) -> Result<Vec<ClanState>, DbError> {
        self.clans.load_all().await
    }

    async fn read(&self, id: ClanId) -> Result<Option<ClanState>, DbError> {
        let _permit = self.open.acquire().await.unwrap();
        self.clans.read(id).await
    }

    async fn clan_of(&self, member: CharacterId) -> Result<Option<ClanState>, DbError> {
        let _permit = self.open.acquire().await.unwrap();
        self.clans.clan_of(member).await
    }

    async fn log(
        &self,
        id: ClanId,
        before: Option<i64>,
        limit: i64,
    ) -> Result<Vec<ClanLogRow>, DbError> {
        self.clans.log(id, before, limit).await
    }

    async fn commit(
        &self,
        record: &ClanRecord,
    ) -> Result<ro_db::clan::ClanCommitted, SocialRepoError> {
        self.clans.commit(record).await
    }
}

/// The way to the instances, which ends in the test's hands.
#[derive(Debug)]
struct Wire(mpsc::UnboundedSender<Sent>);

#[derive(Debug)]
struct Sent {
    to: CharacterId,
    admission: Option<AdmissionId>,
    input: SocialInput,
}

impl Route for Wire {
    fn deliver(&self, to: CharacterId, admission: Option<AdmissionId>, input: SocialInput) {
        let _ = self.0.send(Sent {
            to,
            admission,
            input,
        });
    }
}

/// Notes whose box is to be read again.
#[derive(Debug, Default)]
struct Boxes(std::sync::Mutex<Vec<CharacterId>>);

impl BoxKeeper for Boxes {
    fn read_again(&self, character: CharacterId) {
        self.0.lock().unwrap().push(character);
    }
}

/// One clan with a leader and two members, a character without a clan, and the running owner.
struct Fixture {
    clock: Arc<ManualClock>,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
    clans: Arc<MemClanRepo>,
    commits: Arc<Gate>,
    /// Room for commits, and for reads of one clan.
    writes: Arc<Semaphore>,
    reads: Arc<Semaphore>,
    handle: ClanHandle,
    /// The content the owner follows: a test reloads through it (Phase 8 Task 22).
    content: ContentHandle,
    boxes: Arc<Boxes>,
    news: broadcast::Receiver<ClanNews>,
    wire: mpsc::UnboundedReceiver<Sent>,
    /// The clans whose disband the owner told, as the event service hears them (K425 (b)).
    disbands: mpsc::UnboundedReceiver<ClanId>,
    clan: ClanId,
    leader: CharacterId,
    member: CharacterId,
    scout: CharacterId,
    stranger: CharacterId,
}

/// The price of a clan in these tests.
const CLAN_COST: i64 = 1_000;

fn at() -> Timestamp {
    Timestamp::from_millisecond(START_MS).unwrap()
}

fn side(character: CharacterId) -> ItemTxnRecord {
    ItemTxnRecord {
        character,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: None,
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        service: None,
        log: Vec::new(),
        counterpart: None,
        occurred_at: at(),
        shop_order: None,
        reward: None,
        sign_in: None,
        bingo: None,
        skill_unlock: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    }
}

async fn character(
    accounts: &MemAccountRepo,
    characters: &MemCharacterRepo,
    name: &str,
) -> CharacterId {
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = accounts.create(name, &hash).await.unwrap();
    characters
        .create(&NewCharacter {
            account: account.id,
            name: format!("{name}_hero"),
            nation: 1,
            race: 12,
            class: 101,
            level: 1,
            experience: 0,
            health: 41,
            mana: 21,
            strength: 100,
            stamina: 60,
            dexterity: 60,
            intelligence: 40,
            charisma: 40,
            stat_points: 0,
            skill_points: [0; 11],
            zone_id: common::DORION,
            position: Vec3::new(100.0, -200.0, 300.0),
            rotation_yaw: 90.0,
            appearance: Appearance {
                skin_color_index: 1,
                eye_index: 2,
                hair_index: 3,
                hair_color: -4,
                eye_color: 5,
                lip_edge_color: 6,
                lip_center_color: 7,
                eye_shadow_color: 8,
                eyelash_color: 9,
                head_tattoo_image_index: 255,
                tattoo_color: 10,
                mask_scalar: 11,
                fade_distance: 12,
                morph_array: vec![0; MORPH_ARRAY_LEN],
            },
            start: StartGrant {
                gold: START_GOLD,
                loyalty: START_POINTS,
                action_points: START_ACTION_POINTS,
                ..StartGrant::default()
            },
            guessed_fields: vec![],
        })
        .await
        .unwrap()
        .id
}

impl Fixture {
    async fn new() -> Self {
        Self::with(|rules| rules).await
    }

    /// With the rules `change` makes of the usual ones.
    async fn with(change: impl FnOnce(ClanRules) -> ClanRules) -> Self {
        let clock = Arc::new(ManualClock::new(START_MS));
        let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
        let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
        let market = Arc::new(MemMarketRepo::new(characters.clone()));
        let clans = Arc::new(MemClanRepo::new(characters.clone(), market.clone()));
        let leader = character(&accounts, &characters, "leader").await;
        let member = character(&accounts, &characters, "member").await;
        let scout = character(&accounts, &characters, "scout").await;
        let stranger = character(&accounts, &characters, "stranger").await;
        let founded = clans
            .commit(&ClanRecord {
                character_side: Some(side(leader)),
                ..ClanRecord::of(
                    ClanChange::Found(Founding {
                        name: "Wolves".to_owned(),
                        leader,
                        type_flag: 0,
                        grade: 0,
                        symbol: 3,
                        recruitment: Recruitment::default(),
                    }),
                    at(),
                )
            })
            .await
            .unwrap();
        let clan = founded.founded.unwrap();
        for character in [member, scout] {
            let join = ClanChange::Join {
                clan,
                character,
                member_limit: 30,
            };
            clans.commit(&ClanRecord::of(join, at())).await.unwrap();
        }
        let writes = Arc::new(Semaphore::new(Semaphore::MAX_PERMITS));
        let reads = Arc::new(Semaphore::new(Semaphore::MAX_PERMITS));
        let commits = Arc::new(Gate {
            repos: SocialRepos::new(clans.clone(), market),
            open: writes.clone(),
            loses: Arc::default(),
        });
        let (tx, wire) = mpsc::unbounded_channel();
        let repo = Arc::new(Reads {
            clans: clans.clone(),
            open: reads.clone(),
        });
        let rules = change(ClanRules {
            create_cost: CLAN_COST,
            ..ClanRules::default()
        });
        let boxes = Arc::new(Boxes::default());
        let content = ContentHandle::new(content());
        let (told_disbands, disbands) = mpsc::unbounded_channel();
        let owner = Clans::load(repo, content.snapshot(), rules)
            .await
            .unwrap()
            .following(content.clone())
            .with_boxes(boxes.clone())
            .with_serials(Box::new(CountingSerials::starting_at(7_000)))
            .reporting_disbands(told_disbands);
        let news = owner.news();
        let (handle, _task) = spawn(
            owner,
            ActorDeps {
                route: Arc::new(Wire(tx)),
                commits: commits.clone(),
                clock: clock.clone(),
                queue: number(8),
            },
        );
        Self {
            clock,
            accounts,
            characters,
            clans,
            commits,
            writes,
            reads,
            handle,
            content,
            boxes,
            news,
            wire,
            disbands,
            clan,
            leader,
            member,
            scout,
            stranger,
        }
    }

    /// Asks in a task of its own, as a socket does.
    fn ask(
        &self,
        by: CharacterId,
        command: ClanCommand,
    ) -> tokio::task::JoinHandle<Result<ClanAnswer, SocialRefusal>> {
        let handle = self.handle.clone();
        tokio::spawn(async move { handle.ask(by, command).await })
    }

    fn donate(
        &self,
        by: CharacterId,
        gold: i64,
    ) -> tokio::task::JoinHandle<Result<ClanAnswer, SocialRefusal>> {
        let command = ClanCommand::Donate {
            currency: ClanCurrency::Gold,
            amount: gold,
        };
        self.ask(by, command)
    }

    /// The clan as its owner has it.
    async fn look(&self) -> Option<Arc<ClanState>> {
        match self
            .handle
            .ask(self.stranger, ClanCommand::Look(self.clan))
            .await
        {
            Ok(ClanAnswer::Clan(clan)) => clan,
            other => panic!("no clan: {other:?}"),
        }
    }

    /// The stored gold of a character and of the clan.
    async fn stored(&self, character: CharacterId) -> (i64, i64) {
        let row = self.characters.load(character).await.unwrap().unwrap();
        let clan = self.clans.read(self.clan).await.unwrap();
        (row.gold, clan.map_or(0, |state| state.clan.balances.gold))
    }

    /// The next payment on the way to an instance; what else passes arrives.
    async fn payment(&mut self) -> (CharacterId, SocialPayment) {
        loop {
            let sent = self.wire.recv().await.unwrap();
            match sent.input {
                SocialInput::Pay(payment) => return (sent.to, *payment),
                other => other.absent(),
            }
        }
    }

    /// Carries out `payment` for the character `by`, as its instance and the writer do.
    async fn pay(&self, by: CharacterId, payment: SocialPayment) {
        use ro_db::{EconomyLogEntry, GoldChange, ReasonCode};
        let SocialPayment {
            side: asked,
            change,
            mut ticket,
        } = payment;
        let delta = std::num::NonZeroI64::new(asked.gold_delta).unwrap();
        let reason = ReasonCode::new(u16::from(u8::from(EGoldLossType::Clan))).unwrap();
        let record = change.with(ItemTxnRecord {
            gold: Some(GoldChange { delta, cap: CAP.0 }),
            log: vec![EconomyLogEntry::Gold { delta, reason }],
            ..side(by)
        });
        ticket.sent();
        match self.commits.commit(record).await {
            Ok(made) => ticket.end(PaymentOutcome::Committed(made)),
            Err(error) => ticket.refuse(SocialRefusal::from(&error)),
        }
    }
}

// ---------------------------------------------------------------- the instance

fn item(id: ItemId, countable: i32) -> Item {
    Item {
        item_id: id,
        extension_number: 0,
        name: String::new(),
        kind: 0,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 1,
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

fn content() -> Content {
    content_of(alliance::capes(), building::buildings())
}

/// The content of these tests with `capes` and `buildings`: what a reload brings.
fn content_of(
    capes: impl IntoIterator<Item = (i16, ClanCape)>,
    buildings: ro_content::clan_building::ClanBuildingRows,
) -> Content {
    let base = |id: ItemId| ItemBase {
        item_base_id: ItemId(id.0 / 1000 * 1000),
        extension_number: 0,
    };
    let builder = common::content_builder(common::dorion())
        .item(item(POTION, 1))
        .item(item(SWORD, 0))
        .item_base(base(POTION))
        .item_base(base(SWORD))
        .item(item(building::PLANK, 1))
        .item(item(building::STONE, 1))
        .item_base(base(building::PLANK))
        .item_base(base(building::STONE))
        .clan_buildings(buildings);
    capes
        .into_iter()
        .fold(builder, |builder, (id, cape)| builder.clan_cape(id, cape))
        .build()
        .unwrap()
}

fn slot(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

fn potions(serial: i64, amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), POTION, amount, 0)
}

/// An instance with one player of [`START_GOLD`] gold and the given items.
struct Stage {
    instance: Instance,
    tx: mpsc::Sender<InstanceInput>,
    clock: Arc<ManualClock>,
    who: CharacterId,
    hero: PlayerId,
}

impl Stage {
    fn new(
        persist: PersistHandle,
        clock: Arc<ManualClock>,
        who: CharacterId,
        items: &[(u16, ItemInstance)],
        transfers: Arc<dyn TransferPort>,
    ) -> Self {
        let (tx, rx) = mpsc::channel(16);
        let (closed, _) = mpsc::channel(1);
        let deps = InstanceDeps {
            config: InstanceConfig {
                tick_hz: NonZeroU32::new(30).unwrap(),
                inbound_capacity: number(16),
                player_actor_ids: ActorIdRange {
                    first: 9000,
                    last: 9999,
                },
            },
            clock: clock.clone(),
            nav: Arc::new(AlwaysWalkable),
            systems: Vec::new(),
            world: WorldNotifier::new(closed),
            session: TcpSessionDeps {
                content: Arc::new(content()),
                social: SocialPorts {
                    chat_url: "https://chat.example.test:9443/".to_owned(),
                    auction_url: "https://auction.example.test:9444/".to_owned(),
                    clan_url: "https://clan.example.test:9096/".to_owned(),
                },
                events: ServerEvents::default(),
                speed_check: SpeedCheckConfig::K91,
                movement: ro_game::movement::MovementConfig::default(),
                wire: ro_protocol::wire_dump::WireDump::off(),
                transfers,
                server_zone: ro_game::server_zone::ServerZone::default(),
                server: ro_game::server_number::ServerNumber::DEVELOPMENT,
            },
            persist,
            save_interval: Duration::from_secs(60),
            rng: Box::new(rand::rngs::StdRng::seed_from_u64(64)),
            items: ItemDeps {
                serials: Some(Box::new(CountingSerials::starting_at(5_000))),
                ..ItemDeps::new(CAP)
            },
        };
        let def = InstanceDef {
            name: "test".to_owned(),
            zone: ZoneId(common::DORION),
            channel: 1,
        };
        let mut instance = Instance::new(InstanceId(1), def, deps, rx);
        let mut row = common::warrior_row();
        row.loyalty = START_POINTS;
        row.action_points = START_ACTION_POINTS;
        let mut player = common::player(&row, 1);
        player.character = who;
        player.gold = Gold(START_GOLD);
        player.weight.maximum = 500;
        player.inventory = Inventory::new();
        for (index, item) in items {
            let is_stack = item.item != SWORD;
            player
                .inventory
                .place(slot(*index), *item, is_stack)
                .unwrap();
        }
        let hero = instance.add_player(player, ADMISSION).unwrap();
        Self {
            instance,
            tx,
            clock,
            who,
            hero,
        }
    }

    fn tick(&mut self) {
        self.instance.tick(self.clock.now());
    }

    /// Hands `input` to the player as World does.
    fn give(&self, admission: AdmissionId, input: SocialInput) {
        let to = Asker {
            character: self.who,
            admission,
        };
        let delivery = SocialDelivery { to, input };
        self.tx
            .try_send(InstanceInput::Social(Box::new(delivery)))
            .unwrap();
    }

    /// The player's gold and its inventory: slot, serial, pieces.
    fn state(&self) -> (i64, Vec<(u16, i64, u32)>) {
        let player = &self.instance.player(self.hero).unwrap().player;
        let items = player.inventory.iter(Container::Inventory);
        let items = items.map(|(at, item)| (at.index(), item.serial.0, item.amount));
        (player.gold.0, items.collect())
    }

    fn is_busy(&self) -> bool {
        let player = &self.instance.player(self.hero).unwrap().player;
        player.has_pending_txn() || player.inventory.has_locks()
    }
}
