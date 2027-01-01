//! Zone transfers in World (plan Phase 2 Task 27; spec 8 "Network routing", 11.4): World picks
//! the destination channel, reserves its seat and issues a single-use TeleportHash; the login with
//! `LoginType=2` at the destination waits for the old zone's final save ("Teleport Wait") without
//! using the hash up; a hash that is never used frees its seat; a new selection discards it.
//!
//! No database: the repositories are the in-memory ones of `ro-db`. Instances are fake handles
//! whose inbound queue the test reads; the test plays the old instance (it asks for the transfer,
//! writes the final save, reports the leave). Time comes from a `ManualClock` (R-ARCH-8).
//!
//! Also here, since it needs the same gated repository: the order of a GM's identity write and a
//! zone admission's load of the same account (Phase 3 Task 32, review m-A).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_arguments
)]

use glam::Vec3;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_db::{
    AccountRepo, AccountRow, Appearance, CharacterEntry, CharacterRepo, CharacterRow,
    CharacterSnapshot, CreateCharacterError, DbError, IdentityChange, MORPH_ARRAY_LEN,
    MemAccountRepo, MemCharacterRepo, NewCharacter, PasswordHash, RaceMapping,
};
use ro_game::instance::{InstanceClosed, InstanceHandle, InstanceId, InstanceInput};
use ro_game::world::channel_change::ChannelChangeRefusal;
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, CredentialKind, EndpointId, HandedOver, SaveCommitted,
    SessionAccount, TcpAdmission, TransferIssued, TransferRefusal, TransferRequest, WorldConfig,
    WorldDeps, WorldError, WorldHandle, spawn_world,
};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, Clock, ManualClock, ZoneId};
use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, watch};

#[path = "transfer/channels.rs"]
mod channels;
#[path = "transfer/gm_session.rs"]
mod gm_session;
#[path = "transfer/identity.rs"]
mod identity;
#[path = "transfer/ledger.rs"]
mod ledger;
#[path = "transfer/outage.rs"]
mod outage;
#[path = "transfer/punished.rs"]
mod punished;
#[path = "transfer/side_reports.rs"]
mod side_reports;
#[path = "transfer/stay.rs"]
mod stay;
#[path = "transfer/teleport.rs"]
mod teleport;

/// K91 (5): credentials live 60 s (guessed); the TeleportHash shares the lifetime.
const TTL_MS: u64 = 60_000;
const SESSION_TTL_S: u64 = 7_200;
const START_MILLIS: i64 = 1_765_000_000_000;
const DORION: ZoneId = ZoneId(7000);
const LUNASKAR: ZoneId = ZoneId(2000);
/// A zone no channel serves.
const PROTEAN: ZoneId = ZoneId(1000);
const DORION_ENDPOINT: EndpointId = EndpointId(1);
const LUNASKAR_ENDPOINT: EndpointId = EndpointId(2);
const QUEUE: usize = 16;
/// The destination's advertised address (RFC 5737 documentation range).
const LUNASKAR_ADDRESS: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 42), 2000);
const LUNASKAR_2_ADDRESS: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 42), 2001);
/// Where the old zone's final save puts the arriving character.
const ARRIVAL: Vec3 = Vec3::new(178_000.0, 13_000.0, 2_100.0);

struct Fixture {
    world: WorldHandle,
    clock: Arc<ManualClock>,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
    /// World's character repository: `characters` behind a gate on the zone admission's load.
    loads: Arc<GatedLoads>,
    /// Where the supervisors report a closed instance; the test plays them.
    closed: mpsc::Sender<InstanceClosed>,
}

/// The in-memory repository with a gate in front of the zone admission's load (`load_entry`):
/// while the gate is closed an admission stays in progress. It is open unless a test closes it.
/// The identity tests (Phase 3 Task 32) also gate the load between its read and its answer, and a
/// GM's identity write before it writes; every gate is open unless a test closes it.
struct GatedLoads {
    inner: Arc<MemCharacterRepo>,
    open: watch::Sender<bool>,
    /// Closed: a load has read its row and waits to answer.
    answer: watch::Sender<bool>,
    /// The rows the admissions' loads read.
    reads: watch::Sender<u32>,
    /// Closed: an identity write has reached the repository and waits to write.
    writes: watch::Sender<bool>,
    /// The identity writes that reached the repository.
    write_calls: watch::Sender<u32>,
}

impl CharacterRepo for GatedLoads {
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
        let mut gate = self.open.subscribe();
        let mut answer = self.answer.subscribe();
        let reads = &self.reads;
        let inner = &self.inner;
        async move {
            gate.wait_for(|open| *open).await.unwrap();
            let entry = inner.load_entry(id).await;
            reads.send_modify(|n| *n += 1);
            answer.wait_for(|open| *open).await.unwrap();
            entry
        }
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
        self.inner.save_snapshot(snapshot)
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
        let mut gate = self.writes.subscribe();
        let calls = &self.write_calls;
        let inner = &self.inner;
        async move {
            calls.send_modify(|n| *n += 1);
            gate.wait_for(|open| *open).await.unwrap();
            inner.change_identity(change).await
        }
    }
}

/// Waits until `counter` reaches `n`.
async fn at_least(counter: &watch::Sender<u32>, n: u32) {
    counter.subscribe().wait_for(|c| *c >= n).await.unwrap();
}

fn fixture(instance_capacity: u32) -> Fixture {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let loads = Arc::new(GatedLoads {
        inner: characters.clone(),
        open: watch::Sender::new(true),
        answer: watch::Sender::new(true),
        reads: watch::Sender::new(0),
        writes: watch::Sender::new(true),
        write_calls: watch::Sender::new(0),
    });
    let spawned = spawn_world(
        WorldConfig {
            credential_ttl_ms: TTL_MS,
            session_ttl_s: SESSION_TTL_S,
            instance_capacity,
            queue_capacity: NonZeroUsize::new(QUEUE).unwrap(),
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(27)),
            characters: loads.clone(),
        },
    );
    Fixture {
        world: spawned.handle,
        clock,
        accounts,
        characters,
        loads,
        closed: spawned.instance_closed,
    }
}

fn hash() -> PasswordHash {
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
        .unwrap()
}

fn appearance() -> Appearance {
    Appearance {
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
    }
}

impl Fixture {
    async fn account_with_character(&self, login: &str) -> (AccountRow, CharacterId) {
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
                position: Vec3::new(100.0, -200.0, 300.0),
                rotation_yaw: 90.0,
                appearance: appearance(),
                start: ro_db::StartGrant::default(),
                guessed_fields: vec![],
            })
            .await
            .unwrap()
            .id;
        (account, character)
    }

    /// Opens channel `channel` of `zone` with a fake instance; returns its inbound receiver.
    async fn channel(
        &self,
        id: u32,
        zone: ZoneId,
        name: &str,
        channel: u16,
        endpoint: EndpointId,
        address: Option<SocketAddrV4>,
        capacity: Option<u32>,
    ) -> mpsc::Receiver<InstanceInput> {
        let (tx, rx) = mpsc::channel(QUEUE);
        let mut open = ChannelOpen::new(
            ChannelKey::new(zone, ChannelNo::new(channel).unwrap()),
            name,
            endpoint,
            InstanceHandle {
                id: InstanceId(id),
                tx,
            },
        )
        .unwrap();
        open.address = address.map(SocketAddr::V4);
        open.capacity = capacity;
        self.world.open_channel(open).await.unwrap();
        rx
    }

    async fn session(&self, account: &AccountRow) -> SessionKey {
        self.world
            .open_session(SessionAccount::from(account))
            .await
            .unwrap()
    }

    /// Selects and logs in over TCP at Dorion; the test then plays the instance that took it.
    async fn enter(
        &self,
        account: &AccountRow,
        key: &SessionKey,
        character: CharacterId,
    ) -> HandedOver {
        self.world.select(account.id, key, character).await.unwrap();
        self.world
            .resolve_tcp_login(DORION_ENDPOINT, key.as_str(), character)
            .await
            .unwrap()
            .hand_over()
    }

    /// Asks World for the transfer of `player` to `zone` and reads its answer from the old
    /// instance's queue.
    async fn transfer(
        &self,
        player: &HandedOver,
        zone: ZoneId,
        old: &mut mpsc::Receiver<InstanceInput>,
    ) -> Result<TransferIssued, TransferRefusal> {
        let request = TransferRequest {
            character: player.character,
            admission: player.admission,
            zone,
            channel: None,
            kind: ro_game::world::TransferKind::Zone,
        };
        self.answer(request, player, old).await
    }

    /// Asks World for the channel change of `player` to Dorion channel `channel` (Phase 2 Task
    /// 28: the strict channel) and reads its answer from the player's instance queue.
    async fn change_channel(
        &self,
        player: &HandedOver,
        channel: u16,
        old: &mut mpsc::Receiver<InstanceInput>,
    ) -> Result<TransferIssued, TransferRefusal> {
        let request = TransferRequest {
            character: player.character,
            admission: player.admission,
            zone: DORION,
            channel: Some(ChannelNo::new(channel).unwrap()),
            kind: ro_game::world::TransferKind::ChannelChange,
        };
        self.answer(request, player, old).await
    }

    /// Sends `request` to World and reads its answer from the player's instance queue.
    async fn answer(
        &self,
        request: TransferRequest,
        player: &HandedOver,
        old: &mut mpsc::Receiver<InstanceInput>,
    ) -> Result<TransferIssued, TransferRefusal> {
        self.world.request_transfer(request).await.unwrap();
        loop {
            match tokio::time::timeout(Duration::from_secs(5), old.recv())
                .await
                .unwrap()
                .unwrap()
            {
                InstanceInput::Transfer(answer) => {
                    assert_eq!(answer.character, player.character);
                    assert_eq!(answer.admission, player.admission);
                    return answer.outcome;
                }
                other => {
                    // The zone's channel list and the like are not the answer.
                    if !matches!(other, InstanceInput::ChannelList(_)) {
                        panic!("unexpected input {other:?}");
                    }
                }
            }
        }
    }

    /// The old instance's final save at the destination, then its leave report.
    async fn leave_for(&self, player: HandedOver, zone: ZoneId, channel: u16) {
        let saved = self
            .characters
            .load(player.character)
            .await
            .unwrap()
            .unwrap();
        self.characters
            .save_snapshot(&CharacterSnapshot {
                id: saved.id,
                zone_id: zone.0,
                channel: Some(channel),
                position: ARRIVAL,
                rotation_yaw: saved.rotation_yaw,
                level: saved.level,
                experience: saved.experience,
                writes_level_and_experience: true,
                health: saved.health,
                mana: saved.mana,
                appearance: saved.appearance.clone(),
                game_total_seconds: saved.game_total_seconds,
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
            .await
            .unwrap();
        player.leave.report(SaveCommitted::Saved);
        // Let World take the report before the next request (leave reports go first).
        tokio::task::yield_now().await;
    }

    async fn teleport_login(
        &self,
        key: &SessionKey,
        hash: &str,
        character: CharacterId,
    ) -> Result<ro_game::world::TcpAdmission, WorldError> {
        self.world
            .resolve_teleport_login_from(LUNASKAR_ENDPOINT, key.as_str(), hash, character, None)
            .await
    }

    fn advance_ms(&self, ms: u64) {
        self.clock.advance(Duration::from_millis(ms));
    }
}

fn rejected<T: std::fmt::Debug>(result: Result<T, WorldError>) {
    match result {
        Err(WorldError::CredentialRejected { kind }) => {
            assert_eq!(kind, CredentialKind::TeleportHash);
        }
        other => panic!("expected a rejected TeleportHash, got {other:?}"),
    }
}

/// Two zones: Dorion (where the players enter) and Lunaskar (one channel, with an address).
async fn two_zones(f: &Fixture) -> (mpsc::Receiver<InstanceInput>, mpsc::Receiver<InstanceInput>) {
    let dorion = f
        .channel(1, DORION, "Dorion", 1, DORION_ENDPOINT, None, None)
        .await;
    let lunaskar = f
        .channel(
            2,
            LUNASKAR,
            "Lunaskar Kingdom",
            1,
            LUNASKAR_ENDPOINT,
            Some(LUNASKAR_ADDRESS),
            None,
        )
        .await;
    (dorion, lunaskar)
}

impl Fixture {
    /// Saves `character` in `zone` (it was never in the game).
    async fn leave_for_zone_of(&self, character: CharacterId, zone: ZoneId) {
        let saved = self.characters.load(character).await.unwrap().unwrap();
        self.characters
            .save_snapshot(&CharacterSnapshot {
                id: saved.id,
                zone_id: zone.0,
                channel: Some(1),
                position: ARRIVAL,
                rotation_yaw: saved.rotation_yaw,
                level: saved.level,
                experience: saved.experience,
                writes_level_and_experience: true,
                health: saved.health,
                mana: saved.mana,
                appearance: saved.appearance.clone(),
                game_total_seconds: saved.game_total_seconds,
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
            .await
            .unwrap();
    }
}

impl Fixture {
    /// A request round trip: every message sent before it (a leave report, a closed instance) has
    /// been applied at the current time when it returns.
    async fn settle(&self) {
        self.world.overview().await.unwrap();
    }

    /// The session lives one `SESSION_TTL_S` from now and no longer: live one millisecond before
    /// the end, refused at the end (review R1-I-1).
    async fn session_lives_one_ttl_from_now(&self, key: &SessionKey) {
        self.settle().await;
        self.advance_ms(SESSION_TTL_S * 1000 - 1);
        assert!(
            self.world.session_account(key).await.is_ok(),
            "live one millisecond before the end of its lifetime"
        );
        self.advance_ms(1);
        assert!(
            matches!(
                self.world.session_account(key).await,
                Err(WorldError::CredentialRejected {
                    kind: CredentialKind::SessionKey
                })
            ),
            "refused at the end of its lifetime"
        );
    }

    /// A player in the game for longer than a session's lifetime takes a gate to Lunaskar; the
    /// old zone leaves with its final save, so only the transfer's TeleportHash keeps the account
    /// in the game.
    async fn pending_transfer(
        &self,
        login: &str,
        dorion: &mut mpsc::Receiver<InstanceInput>,
    ) -> (AccountRow, CharacterId, SessionKey, TransferIssued) {
        let (account, character) = self.account_with_character(login).await;
        let key = self.session(&account).await;
        let player = self.enter(&account, &key, character).await;
        self.advance_ms(SESSION_TTL_S * 1000 + 1);
        let issued = self.transfer(&player, LUNASKAR, dorion).await.unwrap();
        self.leave_for(player, LUNASKAR, 1).await;
        // The hash alone keeps the session: it is live past its lifetime from /login.
        self.settle().await;
        assert!(self.world.session_account(&key).await.is_ok());
        (account, character, key, issued)
    }
}
