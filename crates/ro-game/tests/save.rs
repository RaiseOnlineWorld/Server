//! Character save and load across logout (Task 29, spec 11.4): the instance's persist phase queues
//! a periodic snapshot per player and a final save on every leave, forwards how the final save ended
//! to World (handover barrier), keeps a final save the full queue refused, and never saves a player
//! whose join failed (K94 P10). The start items (K101) come with the character.
//!
//! No database: the repositories are the in-memory ones of `ro-db` behind a gate that can hold the
//! saves. A player joins as the zone endpoint delivers it (`InstanceInput::PlayerJoin`, with a
//! connection over an in-memory stream). The instance is driven tick by tick; time comes from a `ManualClock` (R-ARCH-8). The tests
//! run on paused tokio time, where a timeout only elapses once every task is idle: "has not
//! completed" is a timeout that elapses, and every wait for a login is bounded by one, so a broken
//! barrier fails the test instead of hanging it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/log_lines.rs"]
mod log_lines;
#[path = "common/prepared.rs"]
mod prepared;
#[path = "magic/rows.rs"]
#[allow(dead_code)]
mod rows;

use glam::{IVec3, Vec3};
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::test_support::ContentBuilder;
use ro_content::{Content, Item};
use ro_db::{
    AccountRepo, AccountRow, CharacterEntry, CharacterRepo, CharacterRow, CharacterSnapshot,
    CreateCharacterError, DbError, MemAccountRepo, MemCharacterRepo, NewCharacter, PasswordHash,
    StartGrant, StartItem,
};
use ro_game::effect::Effect;
use ro_game::instance::{
    ActorIdRange, Instance, InstanceClosed, InstanceConfig, InstanceDef, InstanceDeps,
    InstanceHandle, InstanceId, InstanceInput, LeaveReason, PlayerJoin, System, WorldNotifier,
    spawn_instance,
};
use ro_game::item::Container;
use ro_game::movement::SpeedCheckConfig;
use ro_game::nav::AlwaysWalkable;
use ro_game::persist::{PersistConfig, PersistHandle, PersistJob, spawn_writer};
use ro_game::player::Player;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::{ActorId, PlayerId, UnitRef};
use ro_game::world::{
    AdmissionId, ChannelKey, ChannelNo, ChannelOpen, EndpointId, SaveCommitted, SessionAccount,
    TcpAdmission, WorldConfig, WorldDeps, WorldError, WorldHandle, spawn_world,
};
use ro_game::zone::TcpSessionDeps;
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, Clock, ItemId, ManualClock, ZoneId};
use std::future::Future;
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::DuplexStream;
use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

#[path = "save/bank.rs"]
mod bank;
#[path = "save/barrier.rs"]
mod barrier;
#[path = "save/buffs.rs"]
mod buffs;
#[path = "save/crash.rs"]
mod crash;
#[path = "save/detached.rs"]
mod detached;
#[path = "save/durability.rs"]
mod durability;
#[path = "save/packs.rs"]
mod packs;
#[path = "save/points.rs"]
mod points;
#[path = "save/premium.rs"]
mod premium;
#[path = "save/quest_days.rs"]
mod quest_days;
#[path = "save/quests.rs"]
mod quests;
#[path = "save/turn_in.rs"]
mod turn_in;
#[path = "save/uses.rs"]
mod uses;
#[path = "save/wheel.rs"]
mod wheel;

const START_MILLIS: i64 = 1_765_000_000_000;
const DORION: ZoneId = ZoneId(common::DORION);
const ENDPOINT: EndpointId = EndpointId(1);
const QUEUE: usize = 16;
/// The first actor id the test instance gives a player (K94 P5).
const FIRST_ACTOR_ID: u64 = 9000;
/// K91 (9): a save every 60 s (guessed, docs/phase-1/guessed-values.md).
const SAVE_INTERVAL: Duration = Duration::from_secs(60);
/// Paused time: elapses only when every task is idle, i.e. the login is parked.
const PARKED: Duration = Duration::from_secs(5);

/// Awaits a login that must complete; fails (instead of hanging) when it stays parked.
async fn completes<T>(login: impl Future<Output = T>) -> T {
    tokio::time::timeout(PARKED, login)
        .await
        .expect("the login stayed parked at the barrier")
}
const KARUS: i32 = 1;
/// `ClassRace::OrcWarriorMale` and `EPlayerClass::Warlord`: the class the test content knows.
const RACE: i32 = 8;
const CLASS: i32 = 106;

/// The in-memory character repository with a gate in front of the saves: while the gate is closed a
/// save waits (a slow database). Loads are never held.
struct Gated {
    inner: MemCharacterRepo,
    open: watch::Sender<bool>,
    /// The gate in front of the item transactions (final review B I-1: a slow item write).
    items_open: watch::Sender<bool>,
}

impl Gated {
    fn set_open(&self, open: bool) {
        self.open.send_replace(open);
    }

    fn set_items_open(&self, open: bool) {
        self.items_open.send_replace(open);
    }
}

impl ro_db::ItemRepo for Gated {
    fn apply_txn(
        &self,
        txn: &ro_db::ItemTxnRecord,
    ) -> impl Future<Output = Result<(), ro_db::ItemRepoError>> + Send {
        let mut gate = self.items_open.subscribe();
        let txn = txn.clone();
        let inner = &self.inner;
        async move {
            gate.wait_for(|open| *open).await.unwrap();
            inner.apply_txn(&txn).await
        }
    }
}

impl CharacterRepo for Gated {
    fn add_points(
        &self,
        character: CharacterId,
        points: &ro_db::PointDelta,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        self.inner.add_points(character, points)
    }

    fn end_detached_stay(
        &self,
        character: CharacterId,
        points: &ro_db::PointDelta,
        exit: Option<&ro_db::StayExit>,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        self.inner.end_detached_stay(character, points, exit)
    }

    fn list(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<CharacterRow>, DbError>> + Send {
        self.inner.list(account)
    }

    fn equipped_items(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<ro_db::EquippedItemRow>, DbError>> + Send {
        self.inner.equipped_items(account)
    }

    fn create(
        &self,
        new: &NewCharacter,
    ) -> impl Future<Output = Result<CharacterRow, CreateCharacterError>> + Send {
        self.inner.create(new)
    }

    fn load(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterRow>, DbError>> + Send {
        self.inner.load(id)
    }

    fn run_quest_job(
        &self,
        job: &ro_db::QuestJobRecord,
    ) -> impl Future<Output = Result<(), ro_db::QuestJobError>> + Send {
        self.inner.run_quest_job(job)
    }

    fn save_snapshot(
        &self,
        snapshot: &CharacterSnapshot,
    ) -> impl Future<Output = Result<ro_db::SaveReport, DbError>> + Send {
        let mut gate = self.open.subscribe();
        let snapshot = snapshot.clone();
        let inner = &self.inner;
        async move {
            gate.wait_for(|open| *open).await.unwrap();
            inner.save_snapshot(&snapshot).await
        }
    }

    fn punishments(
        &self,
        account: AccountId,
        character: Option<CharacterId>,
    ) -> impl Future<Output = Result<Vec<ro_db::moderation::PunishmentRow>, DbError>> + Send {
        self.inner.punishments(account, character)
    }

    fn load_entry(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterEntry>, DbError>> + Send {
        self.inner.load_entry(id)
    }

    fn world_route(
        &self,
        id: CharacterId,
        fresh: &str,
    ) -> impl Future<Output = Result<String, DbError>> + Send {
        self.inner.world_route(id, fresh)
    }

    fn change_identity(
        &self,
        change: &ro_db::IdentityChange,
    ) -> impl Future<Output = Result<Vec<ro_db::CharacterIdentity>, ro_db::IdentityError>> + Send
    {
        self.inner.change_identity(change)
    }
}

struct Fixture {
    world: WorldHandle,
    clock: Arc<ManualClock>,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<Gated>,
    content: Arc<Content>,
    /// The client ends of the players' connections, kept open for the length of the test.
    clients: std::sync::Mutex<Vec<DuplexStream>>,
    /// Kept so the notifier's channel stays open.
    closed: mpsc::Sender<InstanceClosed>,
    /// Its instances can make items (`detached.rs`).
    draws_serials: bool,
}

fn fixture(content: Content) -> Fixture {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let (open, _) = watch::channel(true);
    let (items_open, _) = watch::channel(true);
    let characters = Arc::new(Gated {
        inner: MemCharacterRepo::new(accounts.clone(), clock.clone()),
        open,
        items_open,
    });
    let spawned = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 10,
            queue_capacity: NonZeroUsize::new(QUEUE).unwrap(),
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(29)),
            characters: characters.clone(),
        },
    );
    Fixture {
        world: spawned.handle,
        clock,
        accounts,
        characters,
        content: Arc::new(content),
        clients: std::sync::Mutex::new(Vec::new()),
        closed: spawned.instance_closed,
        draws_serials: false,
    }
}

fn persist_config() -> PersistConfig {
    PersistConfig {
        queue_capacity: NonZeroUsize::new(QUEUE).unwrap(),
        save_interval_s: std::num::NonZeroU64::new(SAVE_INTERVAL.as_secs()).unwrap(),
        max_contended_attempts: NonZeroU32::new(3).unwrap(),
        ..PersistConfig::default()
    }
}

fn hash() -> PasswordHash {
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
        .unwrap()
}

impl Fixture {
    /// An instance of Dorion registered with World, writing `persist`; returns it with its inbound
    /// sender.
    async fn instance(&self, persist: PersistHandle) -> (Instance, mpsc::Sender<InstanceInput>) {
        let (tx, rx) = mpsc::channel(QUEUE);
        let (notifier, _) = mpsc::channel(1);
        let deps = self.deps(persist, Vec::new(), WorldNotifier::new(notifier));
        let id = InstanceId(1);
        let instance = Instance::new(id, def(), deps, rx);
        self.world
            .open_channel(
                ChannelOpen::new(
                    ChannelKey::new(DORION, ChannelNo::FIRST),
                    "Dorion",
                    ENDPOINT,
                    InstanceHandle { id, tx: tx.clone() },
                )
                .unwrap(),
            )
            .await
            .unwrap();
        (instance, tx)
    }

    /// A running instance task of Dorion (it ticks on tokio's timer) with `systems`, registered
    /// with World; its supervisor reports its end to World.
    async fn spawned(
        &self,
        persist: PersistHandle,
        systems: Vec<Box<dyn System>>,
    ) -> InstanceHandle {
        let deps = self.deps(persist, systems, WorldNotifier::new(self.closed.clone()));
        let handle = spawn_instance(InstanceId(1), def(), deps);
        self.world
            .open_channel(
                ChannelOpen::new(
                    ChannelKey::new(DORION, ChannelNo::FIRST),
                    "Dorion",
                    ENDPOINT,
                    handle.clone(),
                )
                .unwrap(),
            )
            .await
            .unwrap();
        handle
    }

    fn deps(
        &self,
        persist: PersistHandle,
        systems: Vec<Box<dyn System>>,
        world: WorldNotifier,
    ) -> InstanceDeps {
        InstanceDeps {
            config: InstanceConfig {
                tick_hz: NonZeroU32::new(30).unwrap(),
                inbound_capacity: NonZeroUsize::new(QUEUE).unwrap(),
                player_actor_ids: ActorIdRange {
                    first: FIRST_ACTOR_ID,
                    last: FIRST_ACTOR_ID + 999,
                },
            },
            clock: self.clock.clone(),
            nav: Arc::new(AlwaysWalkable),
            systems,
            world,
            session: TcpSessionDeps {
                content: self.content.clone(),
                social: SocialPorts {
                    chat_url: "https://chat.example.test:9443/".to_owned(),
                    auction_url: "https://auction.example.test:9444/".to_owned(),
                    clan_url: "https://clan.example.test:9096/".to_owned(),
                },
                events: ServerEvents::default(),
                speed_check: SpeedCheckConfig::K91,
                movement: ro_game::movement::MovementConfig::default(),
                wire: ro_protocol::wire_dump::WireDump::off(),
                transfers: std::sync::Arc::new(ro_game::world::NoTransfers),
                server_zone: ro_game::server_zone::ServerZone::default(),
                server: ro_game::server_number::ServerNumber::DEVELOPMENT,
            },
            persist,
            save_interval: SAVE_INTERVAL,
            rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(25)),
            items: {
                let mut items = ro_game::instance::ItemDeps::new(ro_util::Gold(2_100_000_000));
                if self.draws_serials {
                    items.serials = Some(Box::new(detached::serials()));
                }
                items
            },
        }
    }

    /// The real writer on the fixture's repository.
    fn writer(&self) -> (PersistHandle, JoinHandle<()>) {
        spawn_writer(
            self.characters.clone(),
            self.characters.clone(),
            persist_config(),
            self.clock.clone() as Arc<dyn Clock>,
        )
    }

    async fn account_with(&self, login: &str, start: StartGrant) -> (AccountRow, CharacterId) {
        let account = self.accounts.create(login, &hash()).await.unwrap();
        let character = self
            .character(&account, &format!("{login}_hero"), start)
            .await;
        (account, character)
    }

    /// A character of `account`.
    async fn character(&self, account: &AccountRow, name: &str, start: StartGrant) -> CharacterId {
        self.character_of(account, name, start, CLASS).await
    }

    /// A character of `account` of `class`.
    async fn character_of(
        &self,
        account: &AccountRow,
        name: &str,
        start: StartGrant,
        class: i32,
    ) -> CharacterId {
        self.characters
            .create(&NewCharacter {
                account: account.id,
                name: name.to_owned(),
                nation: KARUS,
                race: RACE,
                class,
                level: 1,
                experience: 0,
                health: 41,
                mana: 21,
                strength: 70,
                stamina: 70,
                dexterity: 60,
                intelligence: 50,
                charisma: 40,
                stat_points: 10,
                skill_points: [0; 11],
                zone_id: DORION.0,
                position: Vec3::new(100.0, -200.0, 300.0),
                rotation_yaw: 90.0,
                appearance: common::row(
                    ro_content::Race::OrcWarriorMale,
                    ro_content::PlayerClass::Warlord,
                    [70, 70, 60, 50, 40],
                    (41, 21),
                )
                .appearance,
                start,
                guessed_fields: vec![],
            })
            .await
            .unwrap()
            .id
    }

    async fn account(&self, login: &str) -> (AccountRow, CharacterId) {
        self.account_with(login, StartGrant::default()).await
    }

    async fn session(&self, account: &AccountRow) -> SessionKey {
        self.world
            .open_session(SessionAccount::from(account))
            .await
            .unwrap()
    }

    /// Selects and resolves the zone TCP login: the admission an instance would take.
    async fn admit(
        &self,
        account: &AccountRow,
        key: &SessionKey,
        character: CharacterId,
    ) -> TcpAdmission {
        self.world.select(account.id, key, character).await.unwrap();
        completes(
            self.world
                .resolve_tcp_login(ENDPOINT, key.as_str(), character),
        )
        .await
        .unwrap()
    }

    /// Selects, then starts the zone TCP login in its own task (it may wait at the barrier).
    async fn login_task(
        &self,
        account: &AccountRow,
        key: &SessionKey,
        character: CharacterId,
    ) -> JoinHandle<Result<TcpAdmission, WorldError>> {
        self.world.select(account.id, key, character).await.unwrap();
        let world = self.world.clone();
        let key = key.as_str().to_owned();
        tokio::spawn(async move { world.resolve_tcp_login(ENDPOINT, &key, character).await })
    }

    /// A snapshot of the stored character: a job that fills a queue of capacity 1.
    async fn blocker(&self, character: CharacterId) -> PersistJob {
        let row = self.characters.load(character).await.unwrap().unwrap();
        PersistJob::Snapshot(CharacterSnapshot {
            id: row.id,
            zone_id: row.zone_id,
            channel: None,
            position: row.position.as_vec3(),
            rotation_yaw: row.rotation_yaw,
            level: row.level,
            experience: row.experience,
            writes_level_and_experience: true,
            health: row.health,
            mana: row.mana,
            appearance: row.appearance.clone(),
            game_total_seconds: row.game_total_seconds,
            logged_out_at: None,
            shortcuts: None,
            progress: None,
            saved_skills: None,
            professions: None,
            item_durations: Vec::new(),
            item_rune_flags: Vec::new(),
            item_decrements: Vec::new(),
            premiums: None,
            helper: None,
            auto_loot: None,
            hides_equipment_info: None,
            points: None,
            quests: ro_db::QuestSave::default(),
            settled_rewards: Vec::new(),
        })
    }

    /// The player entity of an admission, built as the join builds it (for comparisons).
    fn player(&self, admission: &TcpAdmission) -> Player {
        let mut entry = common::entry(admission.authority, ActorId::new(FIRST_ACTOR_ID).unwrap());
        entry.items = admission.items.clone();
        Player::from_row(&admission.row, entry, &self.content).unwrap()
    }

    /// Delivers the admission to the instance as the zone endpoint does (`PlayerJoin` with a
    /// connection) and ticks once; returns the player if the instance took it.
    async fn join(
        &self,
        instance: &mut Instance,
        tx: &mpsc::Sender<InstanceInput>,
        admission: TcpAdmission,
        key: &SessionKey,
    ) -> Option<PlayerId> {
        let character = admission.character;
        let (tcp_out, client) = common::connection(self.clock.clone()).await;
        self.clients.lock().unwrap().push(client);
        tx.send(InstanceInput::PlayerJoin(Box::new(PlayerJoin {
            admission,
            session_key: key.clone(),
            tcp_out,
        })))
        .await
        .unwrap();
        instance.tick(self.clock.now());
        instance.player_id(character)
    }
}

fn def() -> InstanceDef {
    InstanceDef {
        name: "Dorion 1".to_owned(),
        zone: DORION,
        channel: 1,
    }
}

/// Ticks (yielding to the other tasks between ticks) until `done` holds.
async fn tick_until(
    instance: &mut Instance,
    clock: &ManualClock,
    done: impl Fn(&Instance) -> bool,
) {
    for _ in 0..1000 {
        instance.tick(clock.now());
        if done(instance) {
            return;
        }
        tokio::task::yield_now().await;
    }
    panic!("the instance never reached the expected state");
}

fn move_to(instance: &mut Instance, id: ro_game::unit::PlayerId, position: Vec3, yaw_deg: f32) {
    instance.apply(&mut vec![Effect::MoveTo {
        unit: UnitRef::Player(id),
        position,
        yaw_deg: Some(yaw_deg),
    }]);
}

fn leave(character: CharacterId, admission: AdmissionId, reason: LeaveReason) -> InstanceInput {
    InstanceInput::PlayerLeave {
        character,
        admission,
        reason,
    }
}

/// A system that panics once `armed` is set: the instance task dies in its compute phase.
struct PanicWhenArmed(Arc<std::sync::atomic::AtomicBool>);

impl System for PanicWhenArmed {
    fn name(&self) -> &'static str {
        "panic_when_armed"
    }

    fn run(&self, _: &Instance, _: std::time::Instant, _: &mut Vec<Effect>) {
        assert!(
            !self.0.load(std::sync::atomic::Ordering::SeqCst),
            "test: the instance panics"
        );
    }
}

/// An item number the test content does not have.
const UNKNOWN_ITEM: i32 = 999_999_999;
/// A class of `EPlayerClass` (BountyHunter) the test content has no class coefficient for.
const NO_COEFFICIENT_CLASS: i32 = 108;

/// An item of the test content with the formula terms of `content.item` (item.md).
fn item(item_id: i32, countable: i32, weight: i32) -> Item {
    Item {
        item_id: ItemId(item_id),
        extension_number: 0,
        name: format!("item {item_id}"),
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
        duration: 100,
        countable,
    }
}

const SWORD: i32 = 110_010_041;
const POTION: i32 = 389_020_000;
/// `ELogTimingProcessSourceType` Inventory and Equipment.
const INVENTORY: i16 = 2;
const EQUIPMENT: i16 = 3;
/// `EquipmentType::WeaponRight`.
const WEAPON_RIGHT: i32 = 6;

/// The saved rows of `character` in the repository.
fn saved(f: &Fixture, character: CharacterId) -> Vec<ro_db::SavedSkill> {
    f.characters.inner.saved_skills(character)
}
