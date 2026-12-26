//! Rooms in World and their keeper (Phase 7 Task 4a): who gets in, who gets an entry back, who comes back
//! after a lost connection, and how everybody gets home.
//!
//! No database: the repositories are the in-memory ones of `ro-db`, the rooms' records a ledger with the
//! rules of the tables (`rooms/ledger.rs`). Instances are fake handles whose queue the test reads; the test
//! plays the instance that holds a player. The keeper's task does not run: [`Fixture::settle`] does what it
//! does once a second. Time comes from a `ManualClock` (R-ARCH-8).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use glam::Vec3;
use jiff::Timestamp;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_db::{
    AccountRepo, AccountRow, Appearance, CharacterRepo, DbError, EndReason, EnterBatch, EnterError,
    EntryCharge, EventPayment, EventRoomRunId, FinishRoom, MORPH_ARRAY_LEN, MemAccountRepo,
    MemCharacterRepo, NewCharacter, NewRoomRun, OpenRoomRun, OpenRoomRunError, Paid, PasswordHash,
    Release, ReleasedEntry, RoomEnd, RoomFinish, RoomOpener,
};
use ro_game::instance::{InstanceClosed, InstanceHandle, InstanceId, InstanceInput};
use ro_game::party::PartyRules;
use ro_game::world::event::{
    EnterRoomError, LedgerFuture, OpenRoomError, OpenedRoom, ReleasedRooms, RoomKeeper, RoomLedger,
    RoomMember, RoomPlan, RoomSpawnError, RoomSpawner, SpawnedRoom, release_rooms_of_last_run,
};
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, ChannelRules, EndpointId, HandedOver, HomePlace, RoomDeps,
    RoomEntrant, RoomLimits, RoomNotice, RoomPlace, RoomRefusal, RoomStep, SaveCommitted,
    Selection, SessionAccount, TcpAdmission, TransferIssued, TransferKind, TransferRefusal,
    TransferRequest, WorldConfig, WorldDeps, WorldError, WorldHandle, spawn_world_with_rooms,
};
use ro_protocol::enums::{EevtRoomType, RoomType};
use ro_util::credential::SessionKey;
use ro_util::{CharacterId, Clock, EventId, ManualClock, ZoneId};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::num::{NonZeroU8, NonZeroUsize};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

#[path = "rooms/back.rs"]
mod back;
#[path = "rooms/dungeons.rs"]
mod dungeons;
#[path = "rooms/end.rs"]
mod end;
#[path = "rooms/entry.rs"]
mod entry;
#[path = "rooms/event_service.rs"]
mod event_service;
#[path = "rooms/finish.rs"]
mod finish;
#[path = "rooms/ledger.rs"]
mod ledger;

use ledger::MemLedger;

const TTL: Duration = Duration::from_secs(60);
const START_MILLIS: i64 = 1_765_000_000_000;
const DORION: ZoneId = ZoneId(7000);
const LUNASKAR: ZoneId = ZoneId(2000);
const ROOM_ZONE: ZoneId = ZoneId(17_000);
const EVENT: EventId = EventId(-12);
const DORION_ENDPOINT: EndpointId = EndpointId(1);
const DORION_2_ENDPOINT: EndpointId = EndpointId(2);
const LUNASKAR_ENDPOINT: EndpointId = EndpointId(3);
const ROOM_ENDPOINT: EndpointId = EndpointId(4);
/// The channel of the room's endpoint row: what the client is told at the entry (K349: the official snowball
/// room is told channel 6).
const ROOM_CHANNEL: ChannelNo = match ChannelNo::new(6) {
    Some(channel) => channel,
    None => panic!("a channel number"),
};
const QUEUE: usize = 32;
/// Where every character is saved.
const OLD_PLACE: Vec3 = Vec3::new(100.0, -200.0, 300.0);
const OLD_YAW: f32 = 90.0;
/// Where a member stands in the room.
const START: Vec3 = Vec3::new(5_000.0, 6_000.0, 70.0);
/// The start place of its nation.
const FALLBACK: Vec3 = Vec3::new(-900.0, 800.0, 20.0);
const COUNTED: EntryCharge = EntryCharge::Count { day: 20_000 };

/// RFC 5737 documentation range.
fn address(endpoint: EndpointId) -> SocketAddrV4 {
    SocketAddrV4::new(
        Ipv4Addr::new(203, 0, 113, 42),
        u16::try_from(2000 + endpoint.0).unwrap(),
    )
}

/// Starts fake instances: number 100 + room, the queue kept for the test.
#[derive(Default)]
struct FakeRooms(Mutex<BTreeMap<i32, mpsc::Receiver<InstanceInput>>>);

impl RoomSpawner for FakeRooms {
    fn spawn(&self, plan: &RoomPlan, room: i32) -> Result<SpawnedRoom, RoomSpawnError> {
        if plan.zone != ROOM_ZONE {
            return Err(RoomSpawnError::NoEndpoint(plan.zone));
        }
        let (tx, rx) = mpsc::channel(QUEUE);
        self.0.lock().unwrap().insert(room, rx);
        Ok(SpawnedRoom {
            name: "Darkness Cavern".to_owned(),
            rules: ChannelRules::default(),
            channel: ROOM_CHANNEL,
            endpoint: ROOM_ENDPOINT,
            address: Some(SocketAddr::V4(address(ROOM_ENDPOINT))),
            handle: InstanceHandle {
                id: InstanceId(100 + room.unsigned_abs()),
                tx,
            },
        })
    }
}

struct Fixture {
    world: WorldHandle,
    clock: Arc<ManualClock>,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
    ledger: Arc<MemLedger>,
    rooms: Arc<FakeRooms>,
    keeper: Arc<RoomKeeper>,
    notices: mpsc::UnboundedReceiver<RoomNotice>,
    /// Where the supervisors report a closed instance; the test plays them.
    closed: mpsc::Sender<InstanceClosed>,
}

/// A player in the game: the test plays the instance that holds it.
struct Player {
    account: AccountRow,
    character: CharacterId,
    key: SessionKey,
    held: HandedOver,
}

fn fixture() -> Fixture {
    fixture_with(RoomLimits::default())
}

fn fixture_with(limits: RoomLimits) -> Fixture {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    start(clock, accounts, characters, Arc::default(), limits)
}

fn start(
    clock: Arc<ManualClock>,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
    ledger: Arc<MemLedger>,
    limits: RoomLimits,
) -> Fixture {
    let (spawned, notices) = spawn_world_with_rooms(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 10,
            queue_capacity: NonZeroUsize::new(QUEUE).unwrap(),
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(74)),
            characters: characters.clone(),
        },
        PartyRules::default(),
        RoomDeps {
            limits,
            ledger: ledger.clone(),
        },
    );
    let rooms = Arc::new(FakeRooms::default());
    let keeper = RoomKeeper::new(
        spawned.handle.clone(),
        ledger.clone(),
        rooms.clone(),
        clock.clone(),
    );
    Fixture {
        world: spawned.handle,
        clock,
        accounts,
        characters,
        ledger,
        rooms,
        keeper,
        notices,
        closed: spawned.instance_closed,
    }
}

/// A dungeon of 8 without a limit for lost connections.
fn dungeon() -> RoomPlan {
    RoomPlan {
        event: EVENT,
        room_type: Some(EevtRoomType::SoloDungeon),
        occurrence: None,
        zone: ROOM_ZONE,
        level_path: None,
        difficulty: Some(0),
        opened_by: RoomOpener::Player,
        capacity: 8,
        roster: Vec::new(),
        away_limit: None,
        duration: None,
    }
}

/// A war event: a lost connection keeps its place for 60 seconds.
fn war() -> RoomPlan {
    RoomPlan {
        room_type: Some(EevtRoomType::BloodValley),
        opened_by: RoomOpener::Match,
        away_limit: Some(Duration::from_secs(60)),
        ..dungeon()
    }
}

fn hash() -> PasswordHash {
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
        .unwrap()
}

impl Fixture {
    /// The server after a stop: a new World and keeper over the same records and characters, once the
    /// boot's step has run.
    async fn restart(self) -> (Fixture, ReleasedRooms) {
        let released = release_rooms_of_last_run(&*self.ledger, &*self.clock)
            .await
            .unwrap();
        let next = start(
            self.clock,
            self.accounts,
            self.characters,
            self.ledger,
            RoomLimits::default(),
        );
        (next, released)
    }

    /// Opens a channel with a fake instance; returns its queue.
    async fn channel(
        &self,
        zone: ZoneId,
        number: u16,
        endpoint: EndpointId,
        capacity: u32,
    ) -> mpsc::Receiver<InstanceInput> {
        let (tx, rx) = mpsc::channel(QUEUE);
        let mut open = ChannelOpen::new(
            ChannelKey::new(zone, ChannelNo::new(number).unwrap()),
            "Zone",
            endpoint,
            InstanceHandle {
                id: InstanceId(endpoint.0),
                tx,
            },
        )
        .unwrap();
        open.address = Some(SocketAddr::V4(address(endpoint)));
        open.capacity = Some(capacity);
        self.world.open_channel(open).await.unwrap();
        rx
    }

    /// A new account whose character plays on Dorion's first channel with a seat, one entry in its purse.
    async fn player(&self, login: &str) -> Player {
        let account = self.accounts.create(login, &hash()).await.unwrap();
        let character = self
            .characters
            .create(&NewCharacter {
                account: account.id,
                name: format!("{login}_hero"),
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
                zone_id: DORION.0,
                position: OLD_PLACE,
                rotation_yaw: OLD_YAW,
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
                start: ro_db::StartGrant::default(),
                guessed_fields: vec![],
            })
            .await
            .unwrap()
            .id;
        self.ledger.fill_purse(character, 1);
        let key = self
            .world
            .open_session(SessionAccount::from(&account))
            .await
            .unwrap();
        let selection = self.select(&account, &key, character).await;
        assert_eq!(selection.zone, DORION);
        let held = self
            .login(selection.zone_endpoint, &key, character)
            .await
            .unwrap()
            .hand_over();
        Player {
            account,
            character,
            key,
            held,
        }
    }

    async fn select(
        &self,
        account: &AccountRow,
        key: &SessionKey,
        character: CharacterId,
    ) -> Selection {
        self.world.select(account.id, key, character).await.unwrap()
    }

    async fn login(
        &self,
        endpoint: EndpointId,
        key: &SessionKey,
        character: CharacterId,
    ) -> Result<TcpAdmission, WorldError> {
        self.world
            .resolve_tcp_login(endpoint, key.as_str(), character)
            .await
    }

    async fn teleport(
        &self,
        endpoint: EndpointId,
        key: &SessionKey,
        character: CharacterId,
        issued: &TransferIssued,
    ) -> Result<TcpAdmission, WorldError> {
        self.world
            .resolve_teleport_login_from(
                endpoint,
                key.as_str(),
                issued.hash.as_str(),
                character,
                None,
            )
            .await
    }

    async fn open(&self, plan: RoomPlan) -> OpenedRoom {
        self.keeper.open(plan).await.unwrap()
    }

    /// The queue of a room's instance.
    fn queue(&self, room: OpenedRoom) -> mpsc::Receiver<InstanceInput> {
        self.rooms.0.lock().unwrap().remove(&room.key.room).unwrap()
    }

    async fn enter(&self, room: OpenedRoom, members: &[&Player]) -> Result<(), EnterRoomError> {
        let members = members
            .iter()
            .map(|player| member(player.character))
            .collect();
        self.keeper.enter(room, members).await
    }

    /// The whole way into `room`: paid, ordered, saved, arrived.
    async fn arrive(
        &self,
        room: OpenedRoom,
        player: Player,
        old: &mut mpsc::Receiver<InstanceInput>,
    ) -> Player {
        self.enter(room, &[&player]).await.unwrap();
        self.follow(player, old).await
    }

    /// The way of a player whose entry is ordered.
    async fn follow(&self, player: Player, old: &mut mpsc::Receiver<InstanceInput>) -> Player {
        let step = order(old, player.character).await;
        self.take_order(player, step).await
    }

    /// [`Self::follow`] for two players of one room, whose orders come in either order.
    async fn follow_both(
        &self,
        first: Player,
        second: Player,
        old: &mut mpsc::Receiver<InstanceInput>,
    ) -> (Player, Player) {
        let mut steps = std::collections::BTreeMap::new();
        while steps.len() < 2 {
            match next(old).await {
                InstanceInput::Room(order) => {
                    assert!(
                        [first.character, second.character].contains(&order.character),
                        "an order for {:?}",
                        order.character
                    );
                    steps.insert(order.character, order.step);
                }
                InstanceInput::ChannelList(_)
                | InstanceInput::Transfer(_)
                | InstanceInput::Event(_)
                | InstanceInput::Bonuses(_) => {}
                other => panic!("expected a room order, got {other:?}"),
            }
        }
        let first_step = steps
            .remove(&first.character)
            .expect("the first one's order");
        let second_step = steps
            .remove(&second.character)
            .expect("the second one's order");
        let first = self.take_order(first, first_step).await;
        let second = self.take_order(second, second_step).await;
        (first, second)
    }

    /// The player takes its order `step`, which must be to enter.
    async fn take_order(&self, player: Player, step: RoomStep) -> Player {
        let RoomStep::Enter(issued) = step else {
            panic!("expected the order to enter");
        };
        let Player {
            account,
            character,
            key,
            held,
        } = player;
        held.leave.report(SaveCommitted::Saved);
        let held = self
            .teleport(ROOM_ENDPOINT, &key, character, &issued)
            .await
            .unwrap()
            .hand_over();
        Player {
            account,
            character,
            key,
            held,
        }
    }

    /// What the keeper's task does once a second.
    async fn settle(&mut self) {
        self.world.sweep_rooms().await.unwrap();
        while let Ok(notice) = self.notices.try_recv() {
            self.keeper.write(notice).await;
        }
    }

    async fn open_rooms(&self) -> usize {
        self.world.rooms().await.unwrap().len()
    }
}

fn member(character: CharacterId) -> RoomMember {
    RoomMember {
        entrant: RoomEntrant {
            character,
            team: NonZeroU8::new(2),
            start: RoomPlace {
                position: START,
                rotation_yaw: 180.0,
            },
            fallback: Some(HomePlace {
                zone: LUNASKAR,
                channel: None,
                place: RoomPlace {
                    position: FALLBACK,
                    rotation_yaw: 0.0,
                },
            }),
        },
        charge: COUNTED,
    }
}

/// The next input of `queue`, waiting for it.
async fn next(queue: &mut mpsc::Receiver<InstanceInput>) -> InstanceInput {
    tokio::time::timeout(Duration::from_secs(5), queue.recv())
        .await
        .expect("an input")
        .expect("an open queue")
}

/// The next room order in `queue` for `character`. The orders of the other players of the room may come
/// before it (who is told first is not fixed); they are passed over.
async fn order(queue: &mut mpsc::Receiver<InstanceInput>, character: CharacterId) -> RoomStep {
    loop {
        match next(queue).await {
            InstanceInput::Room(order) if order.character == character => return order.step,
            InstanceInput::Room(_) => {}
            InstanceInput::ChannelList(_)
            | InstanceInput::Transfer(_)
            | InstanceInput::Event(_)
            | InstanceInput::Bonuses(_) => {}
            other => panic!("expected a room order, got {other:?}"),
        }
    }
}

/// Lets every task World started finish, then says what of rooms waits in `queue`.
async fn waiting(queue: &mut mpsc::Receiver<InstanceInput>) -> Vec<InstanceInput> {
    for _ in 0..32 {
        tokio::task::yield_now().await;
    }
    let mut found = Vec::new();
    while let Ok(input) = queue.try_recv() {
        if matches!(input, InstanceInput::Room(_) | InstanceInput::Shutdown) {
            found.push(input);
        }
    }
    found
}
