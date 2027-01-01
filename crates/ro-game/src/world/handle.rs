//! [`WorldHandle`]: the address of the World task. The login API, the zone endpoints, the
//! persistence layer and the server wiring talk to World only through it (R-ARCH-3). Every method
//! awaits World's answer, so it is called outside any instance tick (R-ARCH-1).

use super::channels::{ChannelKey, ChannelOpen};
use super::join::DuplicateLogin;
use super::overview::{InstancePlace, PeerCharacter, SessionCharacter, WorldOverview};
use super::party::PartyReply;
use super::room::{RoomEntrant, RoomOpen, RoomRefusal, RoomRoll, RoomView};
use super::routing::{EndpointId, Selection};
use super::session::{ClaimedIdentity, SessionAccount};
use super::session_home::SessionDoor;
use super::transfer::TransferRequest;
use super::{
    AdmissionId, LeaveNote, LeaveReport, PresenceUpdate, SaveCommitted, SessionEnded, TcpAdmission,
    UdpAdmission, WorldError,
};
use crate::instance::{InstanceHandle, InstanceId};
use crate::moderation::punishment::Punishments;
use crate::party::{PartyCommand, PartyId, PartyMember, PartyRefusal, PartyUpdate, PartyView};
use ro_db::EventRoomRunId;
use ro_util::credential::{GuidHash, SessionKey, TeleportHash};
use ro_util::{AccountId, CharacterId};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Semaphore, broadcast, mpsc, oneshot};

type Reply<T> = oneshot::Sender<Result<T, WorldError>>;

/// A request to World. Built only by [`WorldHandle`].
#[derive(Debug)]
pub struct WorldRequest(pub(super) Request);

#[derive(Debug)]
pub(super) enum Request {
    OpenChannel {
        open: ChannelOpen,
        reply: Reply<()>,
    },
    CloseChannel {
        key: ChannelKey,
        reply: Reply<()>,
    },
    ManageChannels {
        pools: crate::channel_load::ChannelPools,
        reply: Reply<()>,
    },
    ReviewChannels {
        reply: Reply<()>,
    },
    /// Phase 7 Task 4a: a running room.
    OpenRoom {
        open: Box<RoomOpen>,
        reply: Reply<Result<(), RoomRefusal>>,
    },
    EnterRoom {
        run: EventRoomRunId,
        entrants: Vec<RoomEntrant>,
        reply: Reply<Result<(), RoomRefusal>>,
    },
    LeaveRoom {
        character: CharacterId,
        /// Only out of this room; `None` = out of the one it is in.
        run: Option<EventRoomRunId>,
        reply: Reply<Result<(), RoomRefusal>>,
    },
    CloseRoom {
        run: EventRoomRunId,
        reply: Reply<bool>,
    },
    SettleRoom {
        run: EventRoomRunId,
        grace: Duration,
        reply: Reply<Option<RoomRoll>>,
    },
    SweepRooms {
        reply: Reply<()>,
    },
    StopRooms {
        reply: Reply<Vec<InstanceHandle>>,
    },
    Rooms {
        reply: Reply<Vec<RoomView>>,
    },
    OpenSession {
        account: SessionAccount,
        /// The address of the login, when the caller knows it (P9-288).
        from: Option<IpAddr>,
        /// The login waits for its 2FA code: the session is held, not opened (K414 (4), r2-gm-auth-1).
        awaits_code: bool,
        reply: Reply<SessionKey>,
    },
    ReleaseSession {
        key: SessionKey,
        /// The address of the request, when the caller knows it (P9-288).
        from: Option<IpAddr>,
        reply: Reply<()>,
    },
    Session {
        key: SessionKey,
        /// The address of the request, when the caller knows it (P9-288).
        from: Option<IpAddr>,
        /// Where the key was presented (the `kind` of a refusal from elsewhere).
        door: SessionDoor,
        reply: Reply<SessionAccount>,
    },
    Select {
        account: AccountId,
        key: SessionKey,
        character: CharacterId,
        reply: Reply<Selection>,
    },
    ResolveTcp {
        endpoint: EndpointId,
        key: SessionKey,
        character: CharacterId,
        claimed: Option<ClaimedIdentity>,
        peer: Option<IpAddr>,
        /// `LoginType=1` replaces a stay of the account in the game, `LoginType=3` kicks it.
        duplicate: DuplicateLogin,
        reply: Reply<TcpAdmission>,
    },
    ResolveUdp {
        endpoint: EndpointId,
        guid_hash: GuidHash,
        claimed: Option<ClaimedIdentity>,
        /// The source address of the login datagram, when the caller knows it (K309 (6)).
        from: Option<IpAddr>,
        reply: Reply<UdpAdmission>,
    },
    /// A zone TCP login with `LoginType=2` (Phase 2 Task 27).
    ResolveTeleport {
        endpoint: EndpointId,
        key: SessionKey,
        hash: TeleportHash,
        character: CharacterId,
        claimed: Option<ClaimedIdentity>,
        peer: Option<IpAddr>,
        reply: Reply<TcpAdmission>,
    },
    /// A zone transfer an instance asks for; World answers the player's instance (Task 27).
    Transfer {
        request: TransferRequest,
    },
    Logout {
        key: SessionKey,
    },
    /// The account and authority of every GM's session (P9-620).
    GmSessions {
        reply: Reply<Vec<(AccountId, i32)>>,
    },
    /// The account's password was changed (Phase 8 Task 12), or another reason ends it.
    EndAccount {
        account: AccountId,
        /// Why, for the log.
        cause: &'static str,
        reply: Reply<()>,
    },
    /// The clan of the account's character moved to the other nation (K391 (2), K423 (6)).
    EndAccountAfterClanNationChange {
        account: AccountId,
        reply: Reply<()>,
    },
    /// The account's newer login asks for the end of its stay in the game (K365).
    KickAccountCharacter {
        account: AccountId,
        reply: Reply<Option<CharacterId>>,
    },
    SessionCharacter {
        key: SessionKey,
        /// The address of the side service's client, when the caller knows it (K309 (6)).
        from: Option<IpAddr>,
        /// Where the key was presented (the `kind` of a refusal from elsewhere).
        door: SessionDoor,
        reply: Reply<Option<SessionCharacter>>,
    },
    Overview {
        reply: Reply<WorldOverview>,
    },
    InstanceOf {
        character: CharacterId,
        reply: Reply<Option<InstanceHandle>>,
    },
    PeerCharacters {
        peer: IpAddr,
        reply: Reply<Vec<PeerCharacter>>,
    },
    PlayingCharacter {
        character: CharacterId,
        reply: Reply<Option<PeerCharacter>>,
    },
    ChangeIdentity {
        change: ro_db::IdentityChange,
        reply: Reply<Result<Vec<ro_db::CharacterIdentity>, ro_db::IdentityError>>,
    },
    /// The punishments of an account changed in the database (Phase 6 Task 19).
    PunishmentsChanged {
        account: AccountId,
        reply: Reply<()>,
    },
    /// What a player in the game is punished with.
    PunishmentsOf {
        character: CharacterId,
        reply: Reply<Option<Arc<Punishments>>>,
    },
    PlayingByName {
        name: String,
        reply: Reply<Option<PeerCharacter>>,
    },
    Players {
        reply: Reply<Vec<PeerCharacter>>,
    },
    Instances {
        reply: Reply<Vec<InstanceHandle>>,
    },
    ChannelLoads {
        reply: Reply<Vec<super::ChannelLoad>>,
    },
    Places {
        reply: Reply<Vec<InstancePlace>>,
    },
    /// A capped drop of an instance (Phase 3 Task 30, R-ARCH-3): no reply; World answers every
    /// instance with the item's counts.
    DropLimit {
        /// The reporting instance.
        from: InstanceId,
        /// The capped drop.
        increment: crate::loot::DropLimitIncrement,
    },
    /// An account did a forbidden thing (Phase 8 Task 19); no reply.
    Cause {
        from: InstanceId,
        cause: crate::violation_policy::Signature,
        account: AccountId,
    },
    /// A violation a side service saw (P9-288); no reply.
    SideViolation {
        character: CharacterId,
        violation: crate::violation::Violation,
    },
    /// The ledgers of accounts from before the start.
    RestoreLedgers {
        ledgers: Vec<(AccountId, crate::violation_policy::Ledger)>,
        reply: Reply<()>,
    },
    HeldCharacters {
        reply: Reply<Vec<CharacterId>>,
    },
    ReleaseCharacter {
        character: CharacterId,
        reply: Reply<bool>,
    },
    /// A full GM's ban or its end goes to every open instance (K377 (2)).
    BanNotice {
        notice: crate::gm::BanNotice,
        reply: Reply<usize>,
    },
    /// The developer test shop opens or closes everywhere (Phase 8 Task 21).
    TestShop {
        is_open: bool,
        reply: Reply<usize>,
    },
    /// A database outage closes travel, or its end opens it (Phase 8 Task 11, G-P8-29).
    CloseTravel {
        closed: Option<super::TravelClosed>,
        reply: Reply<()>,
    },
    /// A character service changed what World knows of a player in the game (Phase 4 Task 34).
    PlayerChanged(super::PlayerChanged),
    /// Something of a social service for the player `to` (Phase 6 Task 4): no reply, what cannot be
    /// delivered answers by itself.
    Social {
        to: CharacterId,
        admission: Option<AdmissionId>,
        input: crate::social::SocialInput,
    },
    /// A party command (Phase 5 Task 7); without `reply` a refusal goes to the sender's instance.
    Party {
        by: PartyMember,
        command: PartyCommand,
        reply: Option<PartyReply>,
    },
    PartyOf {
        character: CharacterId,
        reply: Reply<Option<PartyView>>,
    },
    PartyById {
        id: PartyId,
        reply: Reply<Option<PartyView>>,
    },
    /// The clans' owner's roster when it has loaded (K298 (3)): no reply.
    ClanRoster {
        members: Vec<(CharacterId, ro_util::ClanId)>,
    },
}

/// The address of the World task.
#[derive(Debug, Clone)]
pub struct WorldHandle {
    tx: mpsc::Sender<WorldRequest>,
    /// Leave reports: unbounded, so a report is never lost and can be sent without awaiting
    /// (from a drop guard or a persistence callback). At most one report per admission.
    leaves: mpsc::UnboundedSender<LeaveNote>,
    /// World's presence announcements (Task 30); a handle only subscribes.
    presence: broadcast::Sender<PresenceUpdate>,
    /// The login sessions World ended against the player's will (Phase 8 Task 19); a handle only subscribes.
    session_ends: broadcast::Sender<SessionEnded>,
    /// The session lookups that may be in the queue at once ([`Self::look_up`]).
    lookups: Arc<Semaphore>,
    /// World's party changes for the services (Phase 5 Task 7); a handle only subscribes.
    parties: broadcast::Sender<PartyUpdate>,
}

/// The part of World's queue the session lookups may take. Guessed.
const LOOKUP_PART: usize = 8;

impl WorldHandle {
    pub(super) fn new(
        tx: mpsc::Sender<WorldRequest>,
        leaves: mpsc::UnboundedSender<LeaveNote>,
        presence: broadcast::Sender<PresenceUpdate>,
        parties: broadcast::Sender<PartyUpdate>,
    ) -> Self {
        let lookups = (tx.max_capacity() / LOOKUP_PART).max(1);
        // World's own channel replaces it ([`Self::with_session_ends`]); a handle without one announces nothing.
        let (session_ends, _) = broadcast::channel(1);
        Self {
            tx,
            leaves,
            presence,
            session_ends,
            lookups: Arc::new(Semaphore::new(lookups)),
            parties,
        }
    }

    /// This handle, whose subscribers hear the session ends World announces on `session_ends`.
    pub(super) fn with_session_ends(
        mut self,
        session_ends: broadcast::Sender<SessionEnded>,
    ) -> Self {
        self.session_ends = session_ends;
        self
    }

    /// A subscription to the login sessions World ends from now on against the player's will (Phase 8 Task
    /// 19): a kick, a changed password, a GM's key from another address, a ban. The server wiring closes
    /// each one's side-service sockets ([`SessionEnded`]). A subscriber that falls more than the World queue
    /// capacity behind gets `RecvError::Lagged`: the sockets of the ends it lost stay open.
    pub fn subscribe_session_ends(&self) -> broadcast::Receiver<SessionEnded> {
        self.session_ends.subscribe()
    }

    /// A subscription to World's presence updates from now on (Phase 2 Task 30): every admission
    /// to a channel ([`super::Presence::Online`]) and every leave ([`super::Presence::Offline`]).
    /// A subscriber that falls more than the World queue capacity behind gets
    /// `RecvError::Lagged` and must check its state again.
    pub fn subscribe_presence(&self) -> broadcast::Receiver<PresenceUpdate> {
        self.presence.subscribe()
    }

    /// Carries out a party command of `by` (Phase 5 Task 7) and returns the party's answer, for
    /// callers outside a tick. World itself knows where `by` plays: its `channel` is not read.
    pub async fn party_command(
        &self,
        by: PartyMember,
        command: PartyCommand,
    ) -> Result<Result<(), PartyRefusal>, WorldError> {
        self.ask(|reply| Request::Party {
            by,
            command,
            reply: Some(reply),
        })
        .await
    }

    /// A tick's party command ([`crate::party::PartyPort`]): never waits, keeps the order of the calls;
    /// `false` when a full or closed queue did not take it.
    pub(super) fn send_party_command(&self, by: PartyMember, command: PartyCommand) -> bool {
        self.tx
            .try_send(WorldRequest(Request::Party {
                by,
                command,
                reply: None,
            }))
            .is_ok()
    }

    /// The party of `character` now. Never called inside a tick: an instance holds its own copy
    /// ([`crate::instance::Instance::party_of`]).
    pub async fn party_of(&self, character: CharacterId) -> Result<Option<PartyView>, WorldError> {
        self.ask(|reply| Request::PartyOf { character, reply })
            .await
    }

    /// The party `id`; never called inside a tick.
    pub async fn party(&self, id: PartyId) -> Result<Option<PartyView>, WorldError> {
        self.ask(|reply| Request::PartyById { id, reply }).await
    }

    /// World's party changes from now on, for the services outside the tick (the party chat). A
    /// subscriber that falls more than the World queue capacity behind gets `RecvError::Lagged` and must
    /// ask [`Self::party_of`] again. An instance never uses it: its changes come as inputs.
    pub fn subscribe_party(&self) -> broadcast::Receiver<PartyUpdate> {
        self.parties.subscribe()
    }

    async fn send(&self, request: Request) -> Result<(), WorldError> {
        self.tx
            .send(WorldRequest(request))
            .await
            .map_err(|_| WorldError::Closed)
    }

    pub(super) async fn ask<T>(
        &self,
        request: impl FnOnce(Reply<T>) -> Request,
    ) -> Result<T, WorldError> {
        let (reply, answer) = oneshot::channel();
        self.send(request(reply)).await?;
        answer.await.map_err(|_| WorldError::Closed)?
    }

    /// [`Self::ask`] for the lookups a stranger can cause by naming a session: a shop page, a clan or chat
    /// socket, a token of the login API. They may take an eighth of the queue; the next one waits here,
    /// so that however many there are, the logins and leaves of the players find room (Phase 8 Task 4).
    async fn look_up<T>(&self, request: impl FnOnce(Reply<T>) -> Request) -> Result<T, WorldError> {
        let _place = self
            .lookups
            .acquire()
            .await
            .map_err(|_| WorldError::Closed)?;
        self.ask(request).await
    }

    /// Opens a channel: registers its running instance with the channel's number, endpoint and
    /// seats, then sends the zone's channel list to every instance of the zone. Phase 2 opens one
    /// channel per game-server row at boot (K113 Q3). `ChannelOpen` when the channel or
    /// `DuplicateInstance` when the instance is already registered.
    pub async fn open_channel(&self, open: ChannelOpen) -> Result<(), WorldError> {
        self.ask(|reply| Request::OpenChannel { open, reply }).await
    }

    /// Closes a channel: it leaves the registry and the zone's other instances get the new channel
    /// list. Refused with `ChannelBusy` while players are in it or seats are reserved there, with
    /// `ChannelNotOpen` for a channel that is not open. The instance itself keeps running until
    /// its owner stops it.
    pub async fn close_channel(&self, key: ChannelKey) -> Result<(), WorldError> {
        self.ask(|reply| Request::CloseChannel { key, reply }).await
    }

    /// From now on World opens and closes the channels of `pools`' zones by load (Phase 8 Task 25,
    /// [`crate::channel_load`]): the next channel of a zone's pool is started when every open one is at
    /// its limit, and one that stayed empty long enough closes, never the first. A zone without an open
    /// channel opens its first one at once. Zones not in `pools` keep their channels as they are.
    pub async fn manage_channels(
        &self,
        pools: crate::channel_load::ChannelPools,
    ) -> Result<(), WorldError> {
        self.ask(|reply| Request::ManageChannels { pools, reply })
            .await
    }

    /// Makes World look at the load of the managed zones now
    /// ([`crate::channel_load::spawn_channel_review`]); it does after every other message too.
    pub async fn review_channels(&self) -> Result<(), WorldError> {
        self.ask(|reply| Request::ReviewChannels { reply }).await
    }

    /// Registers a running room (Phase 7 Task 4a, [`super::room`]).
    ///
    /// # Errors
    /// [`RoomRefusal`]; the caller stops the instance then.
    pub async fn open_room(&self, open: RoomOpen) -> Result<(), RoomRefusal> {
        let open = Box::new(open);
        self.ask(|reply| Request::OpenRoom { open, reply }).await?
    }

    /// Moves a group into the room `run`, all or nobody. Their records and charges are committed before
    /// this call; on a refusal the caller releases them ([`super::event::RoomKeeper::enter`] does both).
    ///
    /// # Errors
    /// [`RoomRefusal`]; nobody was moved then.
    pub async fn enter_room(
        &self,
        run: EventRoomRunId,
        entrants: Vec<RoomEntrant>,
    ) -> Result<(), RoomRefusal> {
        self.ask(|reply| Request::EnterRoom {
            run,
            entrants,
            reply,
        })
        .await?
    }

    /// Takes `character` out of its room, home: it left on purpose, or it is no longer one of its group.
    ///
    /// # Errors
    /// [`RoomRefusal::NotInRoom`], or [`RoomRefusal::NoWayHome`] when no zone takes it: it stays then.
    pub async fn leave_room(&self, character: CharacterId) -> Result<(), RoomRefusal> {
        let run = None;
        self.ask(|reply| Request::LeaveRoom {
            character,
            run,
            reply,
        })
        .await?
    }

    /// [`Self::leave_room`], but only while `character` is in the room `run`: a decision about an older room
    /// takes nobody out of the next one.
    ///
    /// # Errors
    /// The same.
    pub async fn leave_this_room(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> Result<(), RoomRefusal> {
        let run = Some(run);
        self.ask(|reply| Request::LeaveRoom {
            character,
            run,
            reply,
        })
        .await?
    }

    /// The result of the room `run` is decided: who is inside, and who may still come back within `grace`
    /// ([`super::event::finish`]). Nobody enters it from now on. `None` = it is not open, or was settled.
    ///
    /// # Errors
    /// [`WorldError::Closed`].
    pub async fn settle_room(
        &self,
        run: EventRoomRunId,
        grace: Duration,
    ) -> Result<Option<RoomRoll>, WorldError> {
        self.ask(|reply| Request::SettleRoom { run, grace, reply })
            .await
    }

    /// Closes the room `run` and sends everybody home. `false` = it is not open or closes already.
    ///
    /// # Errors
    /// [`WorldError::Closed`].
    pub async fn close_room(&self, run: EventRoomRunId) -> Result<bool, WorldError> {
        self.ask(|reply| Request::CloseRoom { run, reply }).await
    }

    /// Ends what nobody finishes in the rooms: unused entries, places of players away for too long, empty
    /// rooms, closing rooms somebody does not leave. The keeper of the rooms calls it about once a second.
    ///
    /// # Errors
    /// [`WorldError::Closed`].
    pub async fn sweep_rooms(&self) -> Result<(), WorldError> {
        self.ask(|reply| Request::SweepRooms { reply }).await
    }

    /// The server stops: no room opens and nobody enters one any more, and no channel opens or closes by
    /// load (Phase 8 Task 25). Returns the instances of the open rooms and of the open channels opened by
    /// load, which the caller stops with the others.
    ///
    /// # Errors
    /// [`WorldError::Closed`].
    pub async fn stop_rooms(&self) -> Result<Vec<InstanceHandle>, WorldError> {
        self.ask(|reply| Request::StopRooms { reply }).await
    }

    /// The open rooms, by run.
    ///
    /// # Errors
    /// [`WorldError::Closed`].
    pub async fn rooms(&self) -> Result<Vec<RoomView>, WorldError> {
        self.ask(|reply| Request::Rooms { reply }).await
    }

    /// Opens the login session of an account (`/login`) and returns its new session key. A session
    /// the account already has ends: its key and its zone ticket are dead from now on.
    pub async fn open_session(&self, account: SessionAccount) -> Result<SessionKey, WorldError> {
        self.ask(|reply| Request::OpenSession {
            account,
            from: None,
            awaits_code: false,
            reply,
        })
        .await
    }

    /// [`Self::open_session`] of a login from `from` (P9-288): the session of a GM, full or limited, is
    /// bound to that address, and its key is refused from any other as a key that is not live
    /// (`world/session_home.rs`).
    pub async fn open_session_from(
        &self,
        account: SessionAccount,
        from: IpAddr,
    ) -> Result<SessionKey, WorldError> {
        self.ask(|reply| Request::OpenSession {
            account,
            from: Some(from),
            awaits_code: false,
            reply,
        })
        .await
    }

    /// [`Self::open_session_from`] of a login that waits for its 2FA code (K414 (4), r2-gm-auth-1): a banned
    /// account gets no key, as there; another gets a key that World holds. Until [`Self::release_session`] it
    /// names no account and no character at any door, it replaces no session of the account (the owner's stays)
    /// and no stay keeps it alive; a logout, its lifetime or the end of its account's sessions end it.
    pub async fn hold_session_from(
        &self,
        account: SessionAccount,
        from: IpAddr,
    ) -> Result<SessionKey, WorldError> {
        self.ask(|reply| Request::OpenSession {
            account,
            from: Some(from),
            awaits_code: true,
            reply,
        })
        .await
    }

    /// Opens the held session `session` once its login's 2FA code was taken, asked from `from`: from now on it
    /// is the account's session and replaces the one the account had, as a login does. `CredentialRejected {
    /// kind: SessionKey }` when World holds no such session (ended, expired, or a GM's asked from another address
    /// than its login's, which ends it).
    pub async fn release_session(
        &self,
        session: &SessionKey,
        from: Option<IpAddr>,
    ) -> Result<(), WorldError> {
        let key = session.clone();
        self.ask(|reply| Request::ReleaseSession { key, from, reply })
            .await
    }

    /// The account of a live login session (the login API's check of the session a request
    /// carries, `/characters`). `CredentialRejected { kind: SessionKey }` for a key that is unknown,
    /// ended (logout, a newer login) or expired.
    pub async fn session_account(
        &self,
        session: &SessionKey,
    ) -> Result<SessionAccount, WorldError> {
        let key = session.clone();
        self.look_up(|reply| Request::Session {
            key,
            from: None,
            door: SessionDoor::LoginApi,
            reply,
        })
        .await
    }

    /// [`Self::session_account`] of a request from `from` (P9-288): the session of a GM is
    /// `CredentialRejected` from another address than its login's.
    pub async fn session_account_from(
        &self,
        session: &SessionKey,
        from: IpAddr,
    ) -> Result<SessionAccount, WorldError> {
        self.session_account_at(session, from, SessionDoor::LoginApi)
            .await
    }

    /// [`Self::session_account_from`] of a request at `door` (K309 (6)): the web shop asks with
    /// [`SessionDoor::WebShop`]. A GM's key from another address than its login's is `CredentialRejected`
    /// and ends the GM's session.
    pub async fn session_account_at(
        &self,
        session: &SessionKey,
        from: IpAddr,
        door: SessionDoor,
    ) -> Result<SessionAccount, WorldError> {
        let key = session.clone();
        self.look_up(|reply| Request::Session {
            key,
            from: Some(from),
            door,
            reply,
        })
        .await
    }

    /// Selects a character for the game (`/select-character`): checks the session and the owner,
    /// picks the channel, reserves a seat there for the credential lifetime and binds the session
    /// key to `(account, character, instance)` for one zone TCP login. If the account is in the
    /// game, its player is told to leave (`LeaveReason::Replaced`).
    ///
    /// A session has one ticket: a new selection discards the previous ticket and its seat, also
    /// when the new selection is refused after the session and the character were checked
    /// (`ZoneNotServed`, `ChannelsFull`).
    pub async fn select(
        &self,
        account: AccountId,
        session: &SessionKey,
        character: CharacterId,
    ) -> Result<Selection, WorldError> {
        let key = session.clone();
        self.ask(|reply| Request::Select {
            account,
            key,
            character,
            reply,
        })
        .await
    }

    /// Resolves the first zone TCP login (`SessionKey`, `MyCharacterId`) that arrived at
    /// `endpoint`: uses the ticket up, waits for the final save of the account's previous player
    /// if there is one (handover barrier), then loads the character and issues the GuidHash for the
    /// UDP login. A ticket whose instance another endpoint serves is refused and stays usable.
    pub async fn resolve_tcp_login(
        &self,
        endpoint: EndpointId,
        session_key: &str,
        character: CharacterId,
    ) -> Result<TcpAdmission, WorldError> {
        self.resolve_tcp_login_from(endpoint, session_key, character, None)
            .await
    }

    /// [`Self::resolve_tcp_login`] of a connection from `peer`: World remembers the peer address of
    /// the admission for [`Self::peer_characters`] (the chat socket's binding, Phase 2 Task 18).
    pub async fn resolve_tcp_login_from(
        &self,
        endpoint: EndpointId,
        session_key: &str,
        character: CharacterId,
        peer: Option<IpAddr>,
    ) -> Result<TcpAdmission, WorldError> {
        self.resolve_tcp(
            endpoint,
            session_key,
            character,
            None,
            peer,
            DuplicateLogin::Replace,
        )
        .await
    }

    /// [`Self::resolve_tcp_login_from`] of a client that says who it is: what the zone endpoint calls.
    /// [`WorldError::IdentityMismatch`] when `claimed` is not the ticket's account; the ticket then
    /// stays usable and a player of the account stays in the game.
    pub async fn resolve_tcp_login_as(
        &self,
        endpoint: EndpointId,
        session_key: &str,
        character: CharacterId,
        claimed: ClaimedIdentity,
        peer: Option<IpAddr>,
    ) -> Result<TcpAdmission, WorldError> {
        self.resolve_tcp(
            endpoint,
            session_key,
            character,
            Some(claimed),
            peer,
            DuplicateLogin::Replace,
        )
        .await
    }

    /// Resolves a duplicate-kick zone TCP login (`LoginType=3`, K368 (1), `docs/phase-8/one-character.md`):
    /// the yes of the login screen's "Disconnect Other Player?". The credential and `claimed` are checked as
    /// in [`Self::resolve_tcp_login_as`] (the login carries no account name); a refused login touches
    /// nobody. When the account has a character in the game, that stay is kicked as by
    /// [`Self::kick_account_character`], and the login is admitted once the stay's leave, with its final
    /// save, is through World; without one it is admitted as a `LoginType=1` login.
    pub async fn resolve_kick_login_as(
        &self,
        endpoint: EndpointId,
        session_key: &str,
        character: CharacterId,
        claimed: ClaimedIdentity,
        peer: Option<IpAddr>,
    ) -> Result<TcpAdmission, WorldError> {
        self.resolve_tcp(
            endpoint,
            session_key,
            character,
            Some(claimed),
            peer,
            DuplicateLogin::Kick,
        )
        .await
    }

    async fn resolve_tcp(
        &self,
        endpoint: EndpointId,
        session_key: &str,
        character: CharacterId,
        claimed: Option<ClaimedIdentity>,
        peer: Option<IpAddr>,
        duplicate: DuplicateLogin,
    ) -> Result<TcpAdmission, WorldError> {
        let key = SessionKey::new(session_key.to_owned());
        self.ask(|reply| Request::ResolveTcp {
            endpoint,
            key,
            character,
            claimed,
            peer,
            duplicate,
            reply,
        })
        .await
    }

    /// Resolves a zone TCP login with `LoginType=2` at `endpoint` (Phase 2 Task 27): the
    /// `TeleportHash` a zone transfer issued for `character`, presented with the account's live
    /// `SessionKey`. [`WorldError::TeleportWait`] while the old zone still holds the player (the
    /// hash is not used up); `CredentialRejected` for a hash that is unknown, used up, expired,
    /// bound to another character or endpoint, or presented with another session's key.
    pub async fn resolve_teleport_login_from(
        &self,
        endpoint: EndpointId,
        session_key: &str,
        teleport_hash: &str,
        character: CharacterId,
        peer: Option<IpAddr>,
    ) -> Result<TcpAdmission, WorldError> {
        self.resolve_teleport(endpoint, session_key, teleport_hash, character, None, peer)
            .await
    }

    /// [`Self::resolve_teleport_login_from`] of a client that says who it is, as
    /// [`Self::resolve_tcp_login_as`].
    pub async fn resolve_teleport_login_as(
        &self,
        endpoint: EndpointId,
        session_key: &str,
        teleport_hash: &str,
        character: CharacterId,
        claimed: ClaimedIdentity,
        peer: Option<IpAddr>,
    ) -> Result<TcpAdmission, WorldError> {
        let claimed = Some(claimed);
        self.resolve_teleport(
            endpoint,
            session_key,
            teleport_hash,
            character,
            claimed,
            peer,
        )
        .await
    }

    async fn resolve_teleport(
        &self,
        endpoint: EndpointId,
        session_key: &str,
        teleport_hash: &str,
        character: CharacterId,
        claimed: Option<ClaimedIdentity>,
        peer: Option<IpAddr>,
    ) -> Result<TcpAdmission, WorldError> {
        let key = SessionKey::new(session_key.to_owned());
        let hash = TeleportHash::new(teleport_hash.to_owned());
        self.ask(|reply| Request::ResolveTeleport {
            endpoint,
            key,
            hash,
            character,
            claimed,
            peer,
            reply,
        })
        .await
    }

    /// Sends a zone transfer request to World (Phase 2 Task 27). World answers the player's
    /// instance with `InstanceInput::Transfer`, not the caller; a request of an admission that has
    /// ended is dropped. Instances call it through [`super::TransferPort`], never inside a tick.
    pub async fn request_transfer(&self, request: TransferRequest) -> Result<(), WorldError> {
        self.send(Request::Transfer { request }).await
    }

    /// The players in the game whose zone TCP connection was admitted from `peer`, in admission
    /// order (the chat socket's binding, Phase 2 Task 18; K128: more than one makes it ambiguous).
    /// Empty when no admission from the address is still in the game.
    pub async fn peer_characters(&self, peer: IpAddr) -> Result<Vec<PeerCharacter>, WorldError> {
        self.look_up(|reply| Request::PeerCharacters { peer, reply })
            .await
    }

    /// The chat view of `character` while it plays (the chat socket's binding by its verified clan
    /// socket, Phase 2 Task 18). `None` when the character is not in the game.
    pub async fn playing_character(
        &self,
        character: CharacterId,
    ) -> Result<Option<PeerCharacter>, WorldError> {
        self.ask(|reply| Request::PlayingCharacter { character, reply })
            .await
    }

    /// A GM's change of the identity of characters (Phase 3 Task 32 fix round 1, K163): one
    /// transaction of the character repository, outside World's loop; once a nation change is
    /// committed, World's view of the account's nation follows it. The write is ordered with the
    /// zone admissions' loads of the rows it changes (re-review m-A, `world::identity`). The inner
    /// result is the repository's.
    pub async fn change_identity(
        &self,
        change: ro_db::IdentityChange,
    ) -> Result<Result<Vec<ro_db::CharacterIdentity>, ro_db::IdentityError>, WorldError> {
        self.ask(|reply| Request::ChangeIdentity { change, reply })
            .await
    }

    /// The player in the game named `name` (exact match; the GM panel's commands name their target,
    /// Phase 2 Task 29). `None` when no player of that name plays.
    pub async fn playing_by_name(&self, name: &str) -> Result<Option<PeerCharacter>, WorldError> {
        let name = name.to_owned();
        self.ask(|reply| Request::PlayingByName { name, reply })
            .await
    }

    /// Every player in the game, in account order (the GM command `players`, Phase 2 Task 29).
    pub async fn players(&self) -> Result<Vec<PeerCharacter>, WorldError> {
        self.ask(|reply| Request::Players { reply }).await
    }

    /// The handles of every registered instance, in registration order (a global GM notice,
    /// Phase 2 Task 29).
    pub async fn instances(&self) -> Result<Vec<InstanceHandle>, WorldError> {
        self.ask(|reply| Request::Instances { reply }).await
    }

    /// The characters held back because their instance panicked over them (Phase 8 Task 11), by id.
    pub async fn held_characters(&self) -> Result<Vec<CharacterId>, WorldError> {
        self.ask(|reply| Request::HeldCharacters { reply }).await
    }

    /// Lets a held-back character play again; whether it was held back.
    pub async fn release_character(&self, character: CharacterId) -> Result<bool, WorldError> {
        self.ask(|reply| Request::ReleaseCharacter { character, reply })
            .await
    }

    /// Every open channel and room with its place: what the event service compares its runs with.
    pub async fn places(&self) -> Result<Vec<InstancePlace>, WorldError> {
        self.ask(|reply| Request::Places { reply }).await
    }

    /// Reports a capped drop of the instance `from` (Phase 3 Task 30, R-ARCH-3) without waiting:
    /// World adds it to the server-wide counters within its cap and sends the item's counts to
    /// every instance (`own` to `from`). Returns `false` when a full or closed queue dropped the
    /// report: the reporting instance then clears its pending item itself (fix round 1 of the task
    /// review, I-2).
    pub fn report_drop_limit(
        &self,
        from: InstanceId,
        increment: crate::loot::DropLimitIncrement,
    ) -> bool {
        self.tx
            .try_send(WorldRequest(Request::DropLimit { from, increment }))
            .is_ok()
    }

    /// Tells World that `account` in the instance `from` did the forbidden thing `cause`, without waiting:
    /// World counts over the whole server and answers with [`crate::instance::InstanceInput::SharedFault`]
    /// when too many do. `false` when a full or closed queue dropped it.
    pub fn report_cause(
        &self,
        from: InstanceId,
        cause: crate::violation_policy::Signature,
        account: AccountId,
    ) -> bool {
        let report = Request::Cause {
            from,
            cause,
            account,
        };
        self.tx.try_send(WorldRequest(report)).is_ok()
    }

    /// Tells World that a side service (the chat or the clan socket) saw `violation` of `character`, without
    /// waiting (P9-288): World hands it to the instance where the character plays, under its current
    /// admission, and the rules there judge it. A character that is not in the game is not judged. `false`
    /// when a full or closed queue dropped it.
    pub fn report_side_violation(
        &self,
        character: CharacterId,
        violation: crate::violation::Violation,
    ) -> bool {
        let report = Request::SideViolation {
            character,
            violation,
        };
        self.tx.try_send(WorldRequest(report)).is_ok()
    }

    /// Gives World what counted against accounts before the server started; before the first login.
    ///
    /// # Errors
    /// [`WorldError::Closed`].
    pub async fn restore_ledgers(
        &self,
        ledgers: Vec<(AccountId, crate::violation_policy::Ledger)>,
    ) -> Result<(), WorldError> {
        self.ask(|reply| Request::RestoreLedgers { ledgers, reply })
            .await
    }

    /// The punishments of `account` changed in the database (Phase 6 Task 19): **the one way** the server
    /// hears of it, called after the commit. World reads them once and gives them to the player's instance and,
    /// with a presence update, to whoever follows the players; the session of a banned account ends. Answers when
    /// that is done.
    ///
    /// # Errors
    /// [`WorldError`]: the rows could not be read. They count from the next entry of the player on.
    pub async fn punishments_changed(&self, account: AccountId) -> Result<(), WorldError> {
        self.ask(|reply| Request::PunishmentsChanged { account, reply })
            .await
    }

    /// What `character` is punished with while it is in the game; from memory.
    ///
    /// # Errors
    /// [`WorldError::Closed`].
    pub async fn punishments_of(
        &self,
        character: CharacterId,
    ) -> Result<Option<Arc<Punishments>>, WorldError> {
        self.ask(|reply| Request::PunishmentsOf { character, reply })
            .await
    }

    /// Passes `input` of a social service to the instance that plays `to` (Phase 6 Task 4,
    /// [`crate::social`]), only to the admission `admission` when it is named. Never waits: what does not
    /// get through is dropped, and its ticket or receipt tells the service.
    pub fn try_social(
        &self,
        to: CharacterId,
        admission: Option<AdmissionId>,
        input: crate::social::SocialInput,
    ) {
        let request = Request::Social {
            to,
            admission,
            input,
        };
        if self.tx.try_send(WorldRequest(request)).is_err() {
            tracing::warn!(
                character_id = to.0,
                "world queue full: social input dropped"
            );
        }
    }

    /// Who is in which clan, from the clans' owner once it has loaded and before its task starts: World places
    /// a player beside a member of its clan (K298 (3)). Every later change reaches World with the members'
    /// clan projections ([`Self::try_social`]), so this is sent once.
    pub async fn clan_roster(
        &self,
        members: Vec<(CharacterId, ro_util::ClanId)>,
    ) -> Result<(), WorldError> {
        self.send(Request::ClanRoster { members }).await
    }

    /// World's view of a player in the game follows its new name or nation (Phase 4 Task 34).
    pub async fn player_changed(&self, changed: super::PlayerChanged) {
        // A closed World (shutdown) keeps no view.
        let _ = self
            .tx
            .send(WorldRequest(Request::PlayerChanged(changed)))
            .await;
    }

    /// Resolves the zone UDP login (`GuidHash` of NMT_Login) that arrived at `endpoint`: uses the
    /// GuidHash up and returns the instance the session's TCP connection was admitted to. A
    /// GuidHash whose instance another endpoint serves is refused and stays usable.
    pub async fn resolve_udp_login(
        &self,
        endpoint: EndpointId,
        guid_hash: &str,
    ) -> Result<UdpAdmission, WorldError> {
        self.resolve_udp(endpoint, guid_hash, None, None).await
    }

    /// [`Self::resolve_udp_login`] of a datagram from `peer` (K309 (6)): the GuidHash of a GM's session
    /// from another address than the GM's login is refused, and the GM's session ends.
    pub async fn resolve_udp_login_from(
        &self,
        endpoint: EndpointId,
        guid_hash: &str,
        peer: Option<IpAddr>,
    ) -> Result<UdpAdmission, WorldError> {
        self.resolve_udp(endpoint, guid_hash, None, peer).await
    }

    /// [`Self::resolve_udp_login_from`] of a client that says who it is, as
    /// [`Self::resolve_tcp_login_as`] (G-P8-11 (a)): what the zone UDP endpoint calls, with the source
    /// address of the login datagram.
    pub async fn resolve_udp_login_as(
        &self,
        endpoint: EndpointId,
        guid_hash: &str,
        claimed: ClaimedIdentity,
        peer: Option<IpAddr>,
    ) -> Result<UdpAdmission, WorldError> {
        self.resolve_udp(endpoint, guid_hash, Some(claimed), peer)
            .await
    }

    async fn resolve_udp(
        &self,
        endpoint: EndpointId,
        guid_hash: &str,
        claimed: Option<ClaimedIdentity>,
        from: Option<IpAddr>,
    ) -> Result<UdpAdmission, WorldError> {
        let guid_hash = GuidHash::new(guid_hash.to_owned());
        self.ask(|reply| Request::ResolveUdp {
            endpoint,
            guid_hash,
            claimed,
            from,
            reply,
        })
        .await
    }

    /// Reports that the player of an admission has left its instance and how its final save ended:
    /// committed, never needed (never fully loaded, K94 P10) or failed (logged and counted). Opens
    /// the handover barrier of the account. A report for an older admission of the character than the current one changes
    /// nothing. Does not wait: callable from a tick or a drop guard.
    pub fn player_left(
        &self,
        character: CharacterId,
        admission: AdmissionId,
        final_save: SaveCommitted,
    ) -> Result<(), WorldError> {
        self.leaves
            .send(LeaveNote::Left(LeaveReport {
                character,
                admission,
                final_save,
                premium_switch: None,
                job_change: None,
                upgrades: None,
                gathered: None,
                captcha: None,
                ledger: None,
            }))
            .map_err(|_| WorldError::Closed)
    }

    /// The character of a live login session (the side services' acting character): the one in
    /// the game, else the one being admitted, else the one the session's zone ticket names. `None`
    /// for a key that names no live session or a session without a character yet.
    pub async fn session_character(
        &self,
        session: &SessionKey,
    ) -> Result<Option<SessionCharacter>, WorldError> {
        let key = session.clone();
        self.look_up(|reply| Request::SessionCharacter {
            key,
            from: None,
            door: SessionDoor::WebShop,
            reply,
        })
        .await
    }

    /// [`Self::session_character`] of a side service's client at `from` (K309 (6)): the web shop asks
    /// with [`SessionDoor::WebShop`], the clan socket with [`SessionDoor::Clan`]. A GM's key from another
    /// address than its login's names no character and ends the GM's session.
    pub async fn session_character_at(
        &self,
        session: &SessionKey,
        from: IpAddr,
        door: SessionDoor,
    ) -> Result<Option<SessionCharacter>, WorldError> {
        let key = session.clone();
        self.look_up(|reply| Request::SessionCharacter {
            key,
            from: Some(from),
            door,
            reply,
        })
        .await
    }

    /// World's sessions, players and instances at this moment (the admin API's views).
    pub async fn overview(&self) -> Result<WorldOverview, WorldError> {
        self.ask(|reply| Request::Overview { reply }).await
    }

    /// Every open channel with its players, in zone and channel order.
    pub async fn channel_loads(&self) -> Result<Vec<super::ChannelLoad>, WorldError> {
        self.ask(|reply| Request::ChannelLoads { reply }).await
    }

    /// The instance a character is in, if it is in the game here and its instance is still
    /// registered (the development commands reach a player through it, Task 37).
    pub async fn instance_of(
        &self,
        character: CharacterId,
    ) -> Result<Option<InstanceHandle>, WorldError> {
        self.ask(|reply| Request::InstanceOf { character, reply })
            .await
    }

    /// Ends whatever `account` holds here, because its password was changed (Phase 8 Task 12): its login
    /// session, its tickets, a zone login in progress, and its player in the game, which leaves with
    /// its final save. Answered once no session of before is good any more; the player may still be
    /// saving then.
    pub async fn end_account(&self, account: AccountId) -> Result<(), WorldError> {
        self.end_account_because(account, "its password was changed")
            .await
    }

    /// The account and the authority every GM's session (full or limited) began with (P9-620): a server task
    /// compares them with the stored ones now and then and ends a session whose authority was changed in
    /// the database.
    pub async fn gm_sessions(&self) -> Result<Vec<(AccountId, i32)>, WorldError> {
        self.ask(|reply| Request::GmSessions { reply }).await
    }

    /// [`Self::end_account`] for another reason, which `cause` names for the log (a GM switched the account's 2FA off,
    /// its authority was changed in the database). A clan's nation change has its own call,
    /// [`Self::end_account_after_clan_nation_change`].
    pub async fn end_account_because(
        &self,
        account: AccountId,
        cause: &'static str,
    ) -> Result<(), WorldError> {
        self.ask(|reply| Request::EndAccount {
            account,
            cause,
            reply,
        })
        .await
    }

    /// [`Self::end_account`] because the clan of the account's character moved to the other nation (K391 (2)), so its
    /// next entry loads the new identity; its player leaves with its final save in Dorion when it stands on a map of
    /// the nation left, as the database put the clan's other characters there (K423 (6)). Answered once no session of
    /// before is good any more; the player may still be saving then.
    pub async fn end_account_after_clan_nation_change(
        &self,
        account: AccountId,
    ) -> Result<(), WorldError> {
        self.ask(|reply| Request::EndAccountAfterClanNationChange { account, reply })
            .await
    }

    /// Ends the stay of `account`'s character in the game (K365: one account, one character in the game; the
    /// login screen's "disconnect it?" answered yes): the instance removes the player as a kick, its zone links
    /// close, the stay's login session ends unless a newer login of the account replaced it, and the stay's
    /// side-service sockets close. Answered with the character once its leave, with the final save, is through
    /// World, so a login of the account that waits at the handover barrier goes on; `None` at once, touching
    /// nothing, when the account has no character in the game.
    pub async fn kick_account_character(
        &self,
        account: AccountId,
    ) -> Result<Option<CharacterId>, WorldError> {
        self.ask(|reply| Request::KickAccountCharacter { account, reply })
            .await
    }

    /// Ends a login session (`/logout`): its key and its zone ticket are dead from now on.
    pub async fn logout(&self, session: &SessionKey) -> Result<(), WorldError> {
        self.send(Request::Logout {
            key: session.clone(),
        })
        .await
    }
}

/// The server's [`crate::instance::DropLimitPort`]: World (Phase 3 Task 30).
#[derive(Debug, Clone)]
pub struct WorldDropLimits {
    world: WorldHandle,
}

impl WorldDropLimits {
    /// The port to `world`.
    pub fn new(world: WorldHandle) -> Self {
        Self { world }
    }
}

impl crate::instance::DropLimitPort for WorldDropLimits {
    fn report(&self, from: InstanceId, increment: crate::loot::DropLimitIncrement) -> bool {
        self.world.report_drop_limit(from, increment)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    /// A World that does not answer: a thousand lookups of invented sessions leave seven eighths of its
    /// queue to everybody else.
    #[tokio::test]
    async fn session_lookups_cannot_fill_the_queue() {
        const QUEUE: usize = 64;
        let (tx, mut requests) = mpsc::channel(QUEUE);
        let (leaves, _) = mpsc::unbounded_channel();
        let (presence, _) = broadcast::channel(1);
        let (parties, _) = broadcast::channel(1);
        let world = WorldHandle::new(tx, leaves, presence, parties);
        for n in 0..1_000 {
            let world = world.clone();
            tokio::spawn(async move {
                let _ = world
                    .session_character(&SessionKey::new(n.to_string()))
                    .await;
            });
        }
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert_eq!(requests.len(), QUEUE / LOOKUP_PART);
        // One is answered (its asker is dropped): exactly one more comes.
        drop(requests.recv().await.unwrap());
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert_eq!(requests.len(), QUEUE / LOOKUP_PART);
    }
}
