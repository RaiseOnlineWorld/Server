//! World: the owner of login sessions, zone credentials and the instance registry (spec 8, 11.4).
//!
//! World is one tokio task that owns all of its state (R-ARCH-3); everything else reaches it through
//! a [`WorldHandle`]. It never awaits inside a request: database loads run in spawned tasks whose
//! results come back to World as messages, and inputs to instances are sent from spawned tasks, so
//! one slow load or one full instance queue never stalls the other requests.
//!
//! The rules it enforces:
//! - **Login sessions** (`session.rs`): one per account; a session ends at logout, at the next login
//!   of the account, or `session_ttl_s` after `/login` (World owns this lifetime; Task 19's
//!   `LoginConfig::session_ttl_s` is the value passed in as [`WorldConfig::session_ttl_s`]).
//! - **Credentials** (`credential.rs`): the session key admits one zone TCP login per selection, the
//!   GuidHash one UDP login; both are bound to `(account, character, instance)`, single-use and live
//!   `credential_ttl_ms` (K91 (5), guessed).
//! - **Channels** (`channels.rs`, `routing.rs`): every instance is one channel of its zone, opened
//!   with its game-server row's number, endpoint and seats; a selection takes the first channel, in
//!   channel-number order, with a free seat and reserves one there; the reservation ends with the
//!   credential (K34, K91 (5)). A session has one ticket: a new selection discards the previous
//!   one, even when it is refused. When a channel opens or closes, every instance of its zone gets
//!   the zone's channel list (`zoneChannelInfo`); a channel with players or reserved seats is not
//!   closed. The zones World is given pools of open and close their channels by load
//!   (`channel_pool.rs`, Phase 8 Task 25).
//! - **Single active session** (spec 8): every selection or zone TCP login of an account that is in
//!   the game tells the old instance to drop its player (`LeaveReason::Replaced`; the instance
//!   ignores a leave for a player it no longer has). The new admission loads the character only
//!   after the old player's leave is reported with its final save committed (handover barrier,
//!   spec 11.4).
//! - **One account, one character in the game** (K365, `kick_account.rs`): World keeps one stay per account;
//!   [`WorldHandle::kick_account_character`] ends it through the kick path when the account's newer login
//!   asks for it.
//! - **Exactly one leave report per admission**: every [`TcpAdmission`] carries an [`AdmissionId`]
//!   and a drop guard. The instance that takes the player calls [`TcpAdmission::hand_over`] and
//!   later reports the leave with the [`LeaveReporter`] it got; an admission dropped before that
//!   (identity check refused, connection lost before the join, failed send) reports
//!   [`SaveCommitted::NotLoaded`] itself. There is no barrier timeout: opening the barrier without
//!   the final save could load a stale row into a second instance.
//! - **A final save that failed** ([`SaveCommitted::Failed`]: the database refused it for good,
//!   the shutdown drain deadline passed, or the persistence writer is gone) opens the barrier as
//!   well, with an `error` line and `ro_world_failed_final_saves_total`: no later write of the
//!   character can land (the writer keeps one order per character, the failed final save was the
//!   character's last job, and the next admission has not started), so the next admission loads
//!   the last committed state; waiting would lock the account until a restart.
//! - **A player its instance lost** (a panic drops the instance task with the player inside) has
//!   no final save, and its item transactions may still wait in the writer's queue. Its
//!   [`LeaveReporter`] reports `Failed` only after a fence job
//!   ([`crate::persist::PersistJob::Barrier`]) queued behind them has been answered, so the next
//!   admission's load comes after every write the lost instance queued (final review B I-1).
//! - **A character that breaks its instance again** (`hold.rs`, Phase 8 Task 11) is held back: its
//!   selections and entries are refused until a GM releases it.
//! - **A database outage closes travel** (`travel.rs`, Phase 8 Task 11): while the server's outage
//!   rule says so, every zone transfer and channel change is refused before anything moves.
//! - **Rooms** (`room.rs`, `room_moves.rs`, Phase 7 Task 4a): instances of event and dungeon zones,
//!   opened and closed while the server runs. They are no channels; World keeps their members, leads a
//!   member back after a lost connection and home at the end. The records in the database are kept by
//!   [`event::RoomKeeper`], which World tells what happened ([`RoomNotice`]).
//! - **Presence** (`presence.rs`, Phase 2 Task 30): every admission to a channel and every leave is
//!   announced on a broadcast channel ([`WorldHandle::subscribe_presence`]) without waiting.
//! - **Parties** (`party.rs`, Phase 5 Task 7): World owns every party of the server and tells each
//!   change to the instances that hold a member ([`crate::party`]).
//! - **Placement** (`placement.rs`, K298 (3)): a login or a zone transfer goes beside a party member,
//!   then a clan member, when that channel has a free seat; then the stored channel and fill-first.

mod admission;
mod ban_notice;
pub mod channel_change;
mod channel_pool;
mod channels;
mod credential;
mod end_account;
pub mod event;
mod faults;
mod handle;
mod hold;
mod identity;
mod join;
mod kick_account;
mod lifecycle;
mod overview;
mod party;
mod placement;
mod presence;
mod punished;
pub mod ranking;
mod requests;
pub mod room;
mod room_moves;
mod routing;
mod select;
mod session;
mod session_end;
mod session_home;
mod side_reports;
mod social;
mod test_shop;
mod transfer;
mod travel;
mod zone_moves;

pub use channels::{
    ChannelEntry, ChannelKey, ChannelListUpdate, ChannelNo, ChannelOpen, ChannelRules,
    channel_name, room_name, wire_zone_number,
};
pub use credential::CredentialKind;
pub use handle::{WorldDropLimits, WorldHandle, WorldRequest};
pub use hold::{HELD_AFTER_PANICS, PANIC_WINDOW};
pub use overview::{
    ChannelLoad, InstancePlace, InstanceView, PeerCharacter, SessionCharacter, SessionView,
    WorldOverview,
};
pub use presence::{Presence, PresenceUpdate};
pub use room::{
    HomePlace, RoomEntrant, RoomKey, RoomLimits, RoomNotice, RoomOpen, RoomOrder, RoomPlace,
    RoomRefusal, RoomRoll, RoomSeat, RoomStep, RoomView, TEAM_A, TEAM_B, side_of_team,
};
pub use routing::{EndpointId, Selection};
pub use session::{ClaimedIdentity, SessionAccount};
pub use session_end::SessionEnded;
pub use session_home::SessionDoor;
pub use transfer::{
    NoTransfers, TransferAnswer, TransferIssued, TransferKind, TransferPort, TransferRefusal,
    TransferRequest, WorldTransfers,
};
pub use travel::TravelClosed;

use self::credential::{CredentialStore, Ticket};
use self::routing::Registry;
use self::session::{InGame, Sessions};
use crate::instance::{InstanceClosed, InstanceId};
use crate::moderation::punishment::Punishments;
use crate::party::{PartyBook, PartyRules, PartyUpdate};
use rand::CryptoRng;
use ro_db::moderation::PunishmentRow;
use ro_db::{CharacterEntry, CharacterRepo, CharacterRow, DbError};
use ro_util::credential::{GuidHash, SessionKey, TeleportHash};
use ro_util::{AccountId, CharacterId, ClanId, Clock, ZoneId};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::IpAddr;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use admission::LeaveGuard;
pub use admission::{
    AdmissionId, HandedOver, LeaveReporter, SaveCommitted, TcpAdmission, UdpAdmission,
};
pub(super) use admission::{LeaveNote, LeaveReport};

/// World settings from the server configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldConfig {
    /// Lifetime of a zone credential and of the seat a selection reserves, in milliseconds.
    /// 60 000 per K91 (5), status `guessed` (docs/phase-1/guessed-values.md).
    pub credential_ttl_ms: u64,
    /// Lifetime of a login session (its session key) from `/login`, in seconds: the login API's
    /// `LoginConfig::session_ttl_s`, passed to World, which owns the session. 7200 by default,
    /// status `guessed`: it is the lifetime (`exp - iat`) of the official `/login` JWT and of the
    /// prototype's (`server/components/login-http-api.js:533`); whether the official session key
    /// ends with it is not observable (docs/phase-1/guessed-values.md).
    pub session_ttl_s: u64,
    /// Seats of a channel whose opening names none (`ChannelOpen::capacity`); a full channel sends
    /// the next player to the next channel (K34).
    pub instance_capacity: u32,
    /// Capacity of World's request queue and of its internal queues.
    pub queue_capacity: NonZeroUsize,
}

/// What World needs from outside (R-ARCH-8).
pub struct WorldDeps<C> {
    /// The clock credential lifetimes are measured with.
    pub clock: Arc<dyn Clock>,
    /// The source of session keys and GuidHashes. A cryptographically secure generator: the
    /// credentials are secrets.
    pub rng: Box<dyn CryptoRng + Send>,
    /// Where admissions load the character from.
    pub characters: Arc<C>,
}

/// Why World refused a request. Never carries a credential value (R-SEC-1).
#[derive(Debug, thiserror::Error)]
pub enum WorldError {
    /// The credential is unknown, used up, expired, or bound to something else.
    #[error("{} rejected", .kind.as_str())]
    CredentialRejected {
        /// Which credential.
        kind: CredentialKind,
    },
    /// The login names another account than the credential's; the credential stays usable and nothing
    /// changed (K94 P6).
    #[error("the login names another account than its credential")]
    IdentityMismatch,
    /// The account or the character is banned (Phase 6 Task 19).
    #[error("banned")]
    Punished,
    /// The character does not exist or belongs to another account.
    #[error("character {} is not a character of this account", .0.0)]
    CharacterNotOwned(CharacterId),
    /// No channel of the zone is open here (HDKO `game/world/ZoneServerMap.h`: a zone no server
    /// serves).
    #[error("zone {} is not served here", .zone.0)]
    ZoneNotServed {
        /// The zone.
        zone: ZoneId,
    },
    /// Every channel of the zone is full.
    #[error("every channel of zone {} is full", .zone.0)]
    ChannelsFull {
        /// The character's zone.
        zone: ZoneId,
    },
    /// The character's saved zone changed between the selection and the zone login.
    #[error("character {} is no longer saved in the selected instance's zone", .0.0)]
    ZoneChanged(CharacterId),
    /// A newer zone login of the same account took this one's place before it completed.
    #[error("replaced by a newer login of the account")]
    Replaced,
    /// A zone transfer's login came while the old zone still holds the player (its final save
    /// is not committed yet): refused with "Teleport Wait", the TeleportHash is not used up
    /// (Phase 2 Task 27).
    #[error("the old zone still holds the player")]
    TeleportWait,
    /// The character made its instance panic more than once and is held back (Phase 8 Task 11).
    #[error("character {} is held back: it made its instance panic", .0.0)]
    HeldBack(CharacterId),
    /// The instance the credential was bound to has ended.
    #[error("the instance has ended")]
    InstanceGone,
    /// An instance with this id is already registered.
    #[error("instance {} is already registered", .0.0)]
    DuplicateInstance(InstanceId),
    /// The channel is already open.
    #[error("channel {channel} of zone {} is already open", .zone.0)]
    ChannelOpen {
        /// The zone.
        zone: ZoneId,
        /// The channel.
        channel: ChannelNo,
    },
    /// The channel is not open.
    #[error("channel {channel} of zone {} is not open", .zone.0)]
    ChannelNotOpen {
        /// The zone.
        zone: ZoneId,
        /// The channel.
        channel: ChannelNo,
    },
    /// The channel still has players or reserved seats, so it is not closed.
    #[error("channel {channel} of zone {} has players or reserved seats", .zone.0)]
    ChannelBusy {
        /// The zone.
        zone: ZoneId,
        /// The channel.
        channel: ChannelNo,
    },
    /// The RNG kept producing values that are already in use.
    #[error("no unused {} could be drawn", .kind.as_str())]
    CredentialCollision {
        /// Which credential.
        kind: CredentialKind,
    },
    /// Loading the character failed.
    #[error(transparent)]
    Db(#[from] DbError),
    /// The World task has ended.
    #[error("world is shut down")]
    Closed,
}

/// The World task and the ends other components hold.
pub struct SpawnedWorld {
    /// The address of World.
    pub handle: WorldHandle,
    /// Where instance supervisors report a closed instance (wrap it in
    /// [`crate::instance::WorldNotifier::new`] for `InstanceDeps::world`).
    pub instance_closed: mpsc::Sender<InstanceClosed>,
    /// The World task; it ends when every [`WorldHandle`] is dropped.
    pub task: JoinHandle<()>,
}

/// Metric of the leaves whose final save failed (R-RUST-8: `ro_` prefix).
const FAILED_FINAL_SAVES: &str = "ro_world_failed_final_saves_total";

/// What World's rooms need (Phase 7 Task 4a).
pub struct RoomDeps {
    /// Their limits.
    pub limits: RoomLimits,
    /// Where an arrival is written before the room gets the player.
    pub ledger: Arc<dyn event::RoomLedger>,
}

/// Starts the World task with the default party rules and without rooms.
pub fn spawn_world<C>(config: WorldConfig, deps: WorldDeps<C>) -> SpawnedWorld
where
    C: CharacterRepo + 'static,
{
    spawn_world_with(config, deps, PartyRules::default())
}

/// Starts the World task without rooms: a room opened there admits nobody ([`event::NoRooms`]).
pub fn spawn_world_with<C>(
    config: WorldConfig,
    deps: WorldDeps<C>,
    party_rules: PartyRules,
) -> SpawnedWorld
where
    C: CharacterRepo + 'static,
{
    let rooms = RoomDeps {
        limits: RoomLimits::default(),
        ledger: Arc::new(event::NoRooms),
    };
    spawn_world_with_rooms(config, deps, party_rules, rooms).0
}

/// Starts the World task. The receiver is the keeper's ([`event::RoomKeeper::serve`]): what happened to
/// the members and the rooms, in order. Unbounded, since World never waits; at most a few notices come per
/// member and room.
pub fn spawn_world_with_rooms<C>(
    config: WorldConfig,
    deps: WorldDeps<C>,
    party_rules: PartyRules,
    rooms: RoomDeps,
) -> (SpawnedWorld, mpsc::UnboundedReceiver<RoomNotice>)
where
    C: CharacterRepo + 'static,
{
    let (notices, room_notices) = mpsc::unbounded_channel();
    let capacity = config.queue_capacity.get();
    let (tx, requests) = mpsc::channel(capacity);
    let (instance_closed, closed) = mpsc::channel(capacity);
    let (loads_tx, loads) = mpsc::channel(capacity);
    let (leaves_tx, leaves) = mpsc::unbounded_channel();
    let (presence, _) = broadcast::channel(capacity);
    let (session_ends, _) = broadcast::channel(capacity);
    let (party_updates, _) = broadcast::channel(capacity);
    let credential_ttl = Duration::from_millis(config.credential_ttl_ms);
    session_home::register();
    let world = World {
        capacity: config.instance_capacity,
        channel_generation: 0,
        drop_limits: crate::loot::limits::DropLimitCounters::default(),
        held_back: hold::HeldBack::default(),
        ledgers: crate::violation_policy::LedgerShelf::default(),
        faults: faults::Faults::default(),
        test_shop: None,
        travel_closed: None,
        clock: deps.clock,
        rng: deps.rng,
        characters: deps.characters,
        sessions: Sessions::new(Duration::from_secs(config.session_ttl_s)),
        tickets: CredentialStore::new(credential_ttl),
        guid_hashes: CredentialStore::new(credential_ttl),
        teleport_hashes: CredentialStore::new(credential_ttl),
        registry: Registry::default(),
        rooms: room_moves::Rooms::new(rooms.limits, rooms.ledger, notices),
        in_game: HashMap::new(),
        account_kicks: kick_account::AccountKicks::default(),
        joining: HashMap::new(),
        punishment_readings: HashMap::new(),
        player_facts: HashMap::new(),
        identities: identity::IdentityWrites::default(),
        zone_peers: HashMap::new(),
        next_admission: 0,
        loads_tx,
        leaves_tx: leaves_tx.clone(),
        failed_final_saves: ::metrics::counter!(FAILED_FINAL_SAVES),
        presence: presence.clone(),
        session_ends: session_ends.clone(),
        managed_channels: None,
        parties: PartyBook::new(party_rules),
        party_behind: BTreeMap::new(),
        party_updates: party_updates.clone(),
        clan_hints: HashMap::new(),
    };
    let task = tokio::spawn(world.run(requests, closed, loads, leaves));
    let spawned = SpawnedWorld {
        handle: WorldHandle::new(tx, leaves_tx, presence, party_updates)
            .with_session_ends(session_ends),
        instance_closed,
        task,
    };
    (spawned, room_notices)
}

/// A fresh credential value is drawn again while it collides with a live one. With 80 or 128 random
/// bits a collision does not happen in practice; the bound only keeps a broken RNG from looping
/// forever.
const DRAW_ATTEMPTS: usize = 4;

/// A database load World started, coming back as a message.
enum Loaded {
    /// The punishments of an account that logs in (Phase 6 Task 19).
    Session {
        account: SessionAccount,
        /// Where the login came from, when the login API knows it (a GM's session is bound to it).
        from: Option<std::net::IpAddr>,
        /// The login waits for its 2FA code: the session is held (K414 (4), r2-gm-auth-1).
        awaits_code: bool,
        punishments: Result<Vec<PunishmentRow>, DbError>,
        reply: oneshot::Sender<Result<SessionKey, WorldError>>,
    },
    /// The load of a selection.
    Select {
        account: AccountId,
        key: SessionKey,
        character: CharacterId,
        row: Box<Result<Option<CharacterRow>, DbError>>,
        /// What the account and the character are punished with.
        punishments: Result<Vec<PunishmentRow>, DbError>,
        reply: oneshot::Sender<Result<Selection, WorldError>>,
    },
    /// The load of a zone TCP admission: the character with its account's bank money.
    Join {
        account: AccountId,
        admission: AdmissionId,
        entry: Box<Result<Option<CharacterEntry>, DbError>>,
    },
    /// The arrival of a room member was written (Phase 7 Task 4a); always sent before the
    /// [`Self::Join`] of the same admission.
    RoomArrival {
        character: CharacterId,
        run: ro_db::EventRoomRunId,
        result: Result<bool, DbError>,
    },
    /// The punishments of an account after a GM's change (Phase 6 Task 19).
    Punishments {
        account: AccountId,
        /// Which reading it is; only the last one started counts.
        reading: u64,
        rows: Result<Vec<PunishmentRow>, DbError>,
        reply: oneshot::Sender<Result<(), WorldError>>,
    },
    /// A GM's identity change, written (Phase 3 Task 32 fix round 1).
    Identity {
        change: ro_db::IdentityChange,
        result: Result<Vec<ro_db::CharacterIdentity>, ro_db::IdentityError>,
        reply: identity::IdentityReply,
    },
    /// The start of a channel opened by load (Phase 8 Task 25).
    Channel {
        key: ChannelKey,
        started: Box<Result<ChannelOpen, crate::instance::ChannelStartError>>,
    },
}

/// Where a zone TCP admission stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Waiting for the account's previous player to leave with its final save.
    Barrier,
    /// The character is being loaded.
    Loading,
    /// Waiting for an identity write of the account (Phase 3 Task 32, review m-A): the load reads
    /// the identity the GM's change wrote.
    IdentityWait,
}

/// The name and nation of a player in the game after a character service (Phase 4 Task 34).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerChanged {
    /// The character.
    pub character: CharacterId,
    /// Its name.
    pub name: String,
    /// Its nation (catalog enum `Nation`).
    pub nation: i32,
}

/// What the chat binding needs of an admitted player (Phase 2 Task 18): kept per account while the
/// admission is in the game.
#[derive(Debug, Clone)]
struct PlayerFacts {
    account: AccountId,
    admission: AdmissionId,
    authority: i32,
    character: CharacterId,
    name: String,
    nation: i32,
    /// What it is punished with; replaced after a GM's change (`punished.rs`).
    punishments: Arc<Punishments>,
}

/// A zone TCP admission in progress. It holds the seat its ticket reserved.
struct Joining {
    /// The id the admission gets; distinguishes it from a later one of the same account.
    admission: AdmissionId,
    ticket: Ticket,
    /// The login session the zone login presented; the admitted player keeps it ([`InGame::session`]).
    session: SessionKey,
    /// The address the zone TCP login came from, when the endpoint gave it.
    peer: Option<IpAddr>,
    stage: Stage,
    reply: oneshot::Sender<Result<TcpAdmission, WorldError>>,
}

struct World<C> {
    capacity: u32,
    /// The generation of the last channel list sent (`ChannelListUpdate::generation`).
    channel_generation: u64,
    /// The server-wide drop counters of the capped items (Phase 3 Task 30, R-ARCH-3).
    drop_limits: crate::loot::limits::DropLimitCounters,
    /// The characters that broke their instance (Phase 8 Task 11).
    held_back: hold::HeldBack,
    /// What counts against the accounts that are not in an instance (Phase 8 Task 19).
    ledgers: crate::violation_policy::LedgerShelf,
    /// Violations that players of the whole server share.
    faults: faults::Faults,
    /// Whether the developer test shop is open, once it was changed in the running server.
    test_shop: Option<bool>,
    /// Set while a database outage closes travel (`travel.rs`, G-P8-29).
    travel_closed: Option<travel::TravelClosed>,
    clock: Arc<dyn Clock>,
    rng: Box<dyn CryptoRng + Send>,
    characters: Arc<C>,
    sessions: Sessions,
    /// Zone tickets, keyed by the session key they were issued to; one per session.
    tickets: CredentialStore<SessionKey>,
    guid_hashes: CredentialStore<GuidHash>,
    /// The TeleportHashes of zone transfers (Phase 2 Task 27), each holding a seat in its
    /// destination instance; one per account.
    teleport_hashes: CredentialStore<TeleportHash>,
    registry: Registry,
    /// The open rooms and their members (Phase 7 Task 4a).
    rooms: room_moves::Rooms,
    in_game: HashMap<AccountId, InGame>,
    /// The kicks by account that wait for their stay's leave (K365, `kick_account.rs`).
    account_kicks: kick_account::AccountKicks,
    joining: HashMap<AccountId, Joining>,
    /// The last reading of an account's punishments that was started, by account.
    punishment_readings: HashMap<AccountId, u64>,
    /// The identity of each admitted player, until its leave (the chat binding, Phase 2 Task 18).
    player_facts: HashMap<AccountId, PlayerFacts>,
    /// The admissions from each peer address that are still in the game, one per account (the
    /// chat socket's binding, Phase 2 Task 18, K128: several players behind one address make the
    /// binding ambiguous). Client addresses: std `HashMap` (SipHash, R-SEC-4).
    zone_peers: HashMap<IpAddr, Vec<(AccountId, AdmissionId)>>,
    next_admission: u64,
    /// The GM identity writes in flight and the join loads they made stale (Phase 3 Task 32,
    /// review m-A).
    identities: identity::IdentityWrites,
    loads_tx: mpsc::Sender<Loaded>,
    leaves_tx: mpsc::UnboundedSender<LeaveNote>,
    /// `ro_world_failed_final_saves_total`: leaves whose final save failed.
    failed_final_saves: ::metrics::Counter,
    /// Where admissions and leaves are announced (Task 30); sending never waits.
    presence: broadcast::Sender<PresenceUpdate>,
    /// Where the login sessions World ends against the player's will are announced (Phase 8 Task 19); sending
    /// never waits.
    session_ends: broadcast::Sender<SessionEnded>,
    /// The zones whose channels open and close by load (Phase 8 Task 25); `None`: every channel stays
    /// as it was opened.
    managed_channels: Option<channel_pool::ManagedChannels>,
    /// Every party of the server (Phase 5 Task 7).
    parties: PartyBook,
    /// The instances whose full queue lost a party change, with the characters it was about.
    party_behind: BTreeMap<InstanceId, BTreeSet<CharacterId>>,
    /// Where party changes are announced to the services; sending never waits.
    party_updates: broadcast::Sender<PartyUpdate>,
    /// Who is in which clan, for the channel placement (K298 (3), `placement.rs`): the clans' owner's
    /// roster, then the clan projections that pass World.
    clan_hints: HashMap<CharacterId, ClanId>,
}

impl<C: CharacterRepo + 'static> World<C> {
    async fn run(
        mut self,
        mut requests: mpsc::Receiver<WorldRequest>,
        mut closed: mpsc::Receiver<InstanceClosed>,
        mut loads: mpsc::Receiver<Loaded>,
        mut leaves: mpsc::UnboundedReceiver<LeaveNote>,
    ) {
        tracing::info!("world started");
        let mut party_clock = tokio::time::interval(party::PARTY_CLOCK);
        party_clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            // Leave reports before requests: a report sent before a request is applied first.
            tokio::select! {
                biased;
                Some(loaded) = loads.recv() => self.on_loaded(loaded),
                Some(closed) = closed.recv() => self.on_instance_closed(closed),
                Some(note) = leaves.recv() => match note {
                    LeaveNote::Kicked { character, admission } => self.on_kicked(character, admission),
                    LeaveNote::Left(leave) => self.on_leave(leave),
                },
                _ = party_clock.tick(), if self.party_clock_runs() => self.on_party_clock(),
                request = requests.recv() => match request {
                    Some(WorldRequest(request)) => self.on_request(request),
                    None => break,
                },
            }
            // Whatever the message changed may ask for a channel to open or close (Phase 8 Task 25).
            let now = self.clock.now();
            self.review_channels(now);
        }
        tracing::info!("world stopped: every handle is dropped");
    }

    /// Ends what has expired or been abandoned, before every message. The sessions of the accounts
    /// in the game are kept alive first, so whatever this message removes, its stay has been
    /// stamped at this message's `now`.
    fn maintain(&mut self) -> Instant {
        let now = self.clock.now();
        self.keep_in_game_sessions(now);
        self.expire_faults(now);
        self.tickets.purge(now);
        self.guid_hashes.purge(now);
        self.teleport_hashes.purge(now);
        for key in self.sessions.purge(now) {
            self.tickets.remove(&key);
            tracing::info!(session = %key, "session expired");
        }
        // An admission whose zone login stopped waiting gives its seat back; a load still running
        // for it is dropped when it returns.
        self.joining.retain(|account, joining| {
            let open = !joining.reply.is_closed();
            if !open {
                tracing::debug!(
                    account_id = account.0,
                    "zone TCP login abandoned before its admission"
                );
            }
            open
        });
        now
    }

    /// The one place the session lifetime rule is applied (review C-1, controller ruling R1-I-1):
    /// an account is in the game while World holds an admitted player of it (`in_game`), a zone
    /// login of it in progress (`joining`) or a TeleportHash of its pending zone transfer. Nothing
    /// tracks that separately; it is read from these records here, before every message
    /// ([`World::maintain`]). The account's session lifetime counts from the last moment it was in
    /// the game: `now` for a record still present, since every record is removed inside a message;
    /// for a TeleportHash the end of its lifetime once it has expired. So the session never expires
    /// while the account is in the game, and whatever ends the stay (a leave, a logout, a new login,
    /// a new selection, a closed instance, an abandoned or failed admission, an unused hash), the
    /// `session_ttl_s` counts from there.
    fn keep_in_game_sessions(&mut self, now: Instant) {
        for account in self.in_game.keys().chain(self.joining.keys()) {
            self.sessions.keep_alive(*account, now);
        }
        for (account, until) in self.teleport_hashes.holders(now) {
            self.sessions.keep_alive(account, until);
        }
    }
}
