//! Zone transfers (Phase 2 Task 27; spec 8 "Network routing", 11.4): a player leaves its zone
//! instance for a channel of another zone, as a gate into another zone or a GM teleport does.
//!
//! **The flow.**
//! 1. The player's instance asks World with a [`TransferRequest`] (the destination zone and,
//!    optionally, a channel). It never waits for the answer inside its tick: the request goes out
//!    through the [`TransferPort`], and World answers the instance with
//!    [`InstanceInput::Transfer`](crate::instance::InstanceInput::Transfer).
//! 2. World picks the channel (the one asked for if it has a seat, else fill-first, K34), reserves
//!    the seat and issues a single-use [`TeleportHash`] bound to `(account, character, destination
//!    instance)` that lives `credential_ttl_ms`, like the other zone credentials. Its answer,
//!    [`TransferIssued`], names the destination channel, its wire zone number and its endpoint's
//!    advertised address: what the old instance writes into `BeaconTeleportUser`.
//! 3. The old instance sends `TeleportUserSucces`, then removes the player with a final save that
//!    writes the destination zone, channel and position, so a client that never arrives logs in at
//!    the destination.
//! 4. The client connects to the destination endpoint and sends c2s 0x01 with `LoginType=2`, its
//!    `SessionKey` and the `TeleportHash`. While the old instance still holds the player (its final
//!    save is not committed), World refuses with [`WorldError::TeleportWait`] and does not use the
//!    hash up: the client answers the "Teleport Wait" refusal by logging in again with the same hash
//!    (`tcp.login.refusal_teleport_wait`, `tcp.teleport_token.survives_refused_login`). After the
//!    save the login is admitted like a first login, loading the saved row.
//!
//! A hash that is never used expires and frees its seat; a new character selection of the account
//! discards it (one ticket per session).

use super::AdmissionId;
use super::WorldHandle;
use super::channel_change::ChannelChangeRefusal;
use super::channels::ChannelNo;
use ro_util::credential::TeleportHash;
use ro_util::{CharacterId, ZoneId};
use std::collections::BTreeSet;
use std::net::SocketAddrV4;

/// A player's instance asks World to move the player into another zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferRequest {
    /// The moving character.
    pub character: CharacterId,
    /// Its admission: World refuses a request of an admission that has ended.
    pub admission: AdmissionId,
    /// The destination zone (its main number).
    pub zone: ZoneId,
    /// The channel asked for; for a [`TransferKind::Zone`] transfer `None` (or a channel without a
    /// seat) is fill-first.
    pub channel: Option<ChannelNo>,
    /// What the move is: a zone transfer, or a channel change of the player or of a GM.
    pub kind: TransferKind,
}

/// What kind of move a [`TransferRequest`] is (Phase 2 Tasks 27 and 28).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferKind {
    /// A move into another zone (a gate, a GM's move into another zone): the asked channel if it
    /// has a seat, else fill-first (K34).
    Zone,
    /// The player's channel change (Task 28, [`super::channel_change`]): the asked channel of the
    /// player's own zone or nothing, never fill-first. World checks the change's rules (unknown,
    /// same, cooldown, full), answers a refusal with [`TransferRefusal::ChannelChange`] and starts
    /// the character's cooldown when it issues the change.
    ChannelChange,
    /// A GM's move of the player into another channel of its zone (a summon, a go-to, a position
    /// update; Task 28 fix round 1, guessed and registered): the change's rules without the
    /// cooldown, which it neither checks nor starts (the GM's action, not the player's); the asked
    /// channel still needs a seat.
    GmChannelMove,
    /// Into a room (Phase 7 Task 4a): ordered by World, never asked for. The final save keeps the place
    /// the player leaves, so a client that never arrives is still there.
    RoomEntry,
    /// Home from a room: ordered by World, never asked for. Saved at the destination, like a zone
    /// transfer.
    RoomReturn,
}

impl TransferKind {
    /// Whether the move goes into exactly the asked channel of the player's own zone.
    pub const fn strict_channel(self) -> bool {
        matches!(self, Self::ChannelChange | Self::GmChannelMove)
    }
}

/// What World answers a [`TransferRequest`], delivered to the player's instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferAnswer {
    /// The moving character.
    pub character: CharacterId,
    /// The admission the request named.
    pub admission: AdmissionId,
    /// The destination zone the request named: the instance applies the answer only to a pending
    /// transfer to this zone, never to a newer one (Task 27 review R1-M-3).
    pub zone: ZoneId,
    /// The transfer World issued, or why it did not.
    pub outcome: Result<TransferIssued, TransferRefusal>,
}

/// A transfer World issued: where the client goes and the credential it logs in there with.
#[derive(Clone, PartialEq, Eq)]
pub struct TransferIssued {
    /// The single-use credential of the login at the destination (`TeleportGuid`). A secret: never
    /// logged (R-SEC-1).
    pub hash: TeleportHash,
    /// The destination zone (its main number).
    pub zone: ZoneId,
    /// The destination channel.
    pub channel: ChannelNo,
    /// The destination channel's wire zone number, `zone + channel - 1` (K113 Q2): `ZoneID`.
    pub wire_zone: ZoneId,
    /// The destination endpoint's advertised UDP address: `ZoneAdress` and `ZonePort` (the TCP
    /// port is this plus `tcp.port_offset`).
    pub address: SocketAddrV4,
}

impl std::fmt::Debug for TransferIssued {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The hash's own `Debug` prints only a fingerprint.
        f.debug_struct("TransferIssued")
            .field("hash", &self.hash)
            .field("zone", &self.zone)
            .field("channel", &self.channel)
            .field("wire_zone", &self.wire_zone)
            .field("address", &self.address)
            .finish()
    }
}

/// Why World did not issue a transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TransferRefusal {
    /// No channel of the destination zone is open here.
    #[error("the destination zone is not served here")]
    ZoneNotServed,
    /// Every channel of the destination zone is full.
    #[error("every channel of the destination zone is full")]
    ChannelsFull,
    /// The account has no live login session to bind the hash to (the destination login
    /// presents the session key).
    #[error("the account has no live session")]
    NoSession,
    /// The destination channel's endpoint has no advertised IPv4 address.
    #[error("the destination endpoint has no advertised IPv4 address")]
    NoAddress,
    /// The RNG kept producing values that are already in use.
    #[error("no unused TeleportHash could be drawn")]
    CredentialCollision,
    /// A channel change ([`TransferKind::strict_channel`]) broke one of its rules.
    #[error("channel change refused: {0}")]
    ChannelChange(ChannelChangeRefusal),
    /// A database outage closed travel (Phase 8 Task 11, G-P8-29, [`super::TravelClosed`]): an
    /// issued move would end the old zone with a final save the database cannot take, and the client
    /// would wait at "Teleport Wait" until it can.
    #[error("a database outage closed travel")]
    DatabaseOutage,
}

impl TransferRefusal {
    /// The log value of the refusal.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ZoneNotServed => "zone_not_served",
            Self::ChannelsFull => "channels_full",
            Self::NoSession => "no_session",
            Self::NoAddress => "no_address",
            Self::CredentialCollision => "credential_collision",
            Self::ChannelChange(refusal) => refusal.as_str(),
            Self::DatabaseOutage => "database_outage",
        }
    }
}

/// Where an instance sends its transfer requests (R-ARCH-8): World in the server, a recorder in
/// tests. [`TransferPort::request`] never waits, so the instance calls it in its apply phase; the
/// answer comes back as an instance input.
pub trait TransferPort: Send + Sync + std::fmt::Debug {
    /// Whether this server serves `zone` (K122 G4: a gate into a zone the server does not serve is
    /// refused before the other checks). World still refuses a transfer when no channel of the zone
    /// is open at that moment.
    fn serves(&self, zone: ZoneId) -> bool;

    /// Sends `request` to World.
    fn request(&self, request: TransferRequest);

    /// Where the instance reports its capped drops (Phase 3 Task 30, R-ARCH-3): World's port, or
    /// `None` without World (the instance then keeps its own counters).
    fn drop_limits(&self) -> Option<std::sync::Arc<dyn crate::instance::DropLimitPort>> {
        None
    }

    /// Tells World a player's new name or nation (Phase 4 Task 34) without waiting; nothing without
    /// World.
    fn player_changed(&self, changed: super::PlayerChanged) {
        let _ = changed;
    }

    /// Where the instance sends its party commands (Phase 5 Task 7): World, or `None` without it (the
    /// players of the instance are in no party then).
    fn parties(&self) -> Option<&dyn crate::party::PartyPort> {
        None
    }

    /// The ways to the social services (Phase 6 Task 4, [`crate::social`]); `None` where none runs.
    fn social(&self) -> Option<&crate::social::ActorPorts> {
        None
    }

    /// Where the players' reports about chat go (Phase 6 Task 19); `None` where nobody keeps them.
    fn reports(&self) -> Option<&crate::moderation::report::ReportPort> {
        None
    }

    /// The friends and the party board (Phase 6 Tasks 8 and 14); `None` where none runs.
    fn companions(&self) -> Option<&crate::social::companions::Companions> {
        None
    }
}

/// The server's [`TransferPort`]: World, and the zones the server's configuration opens channels
/// of.
#[derive(Debug, Clone)]
pub struct WorldTransfers {
    world: WorldHandle,
    served: BTreeSet<ZoneId>,
    social: Option<crate::social::ActorPorts>,
    companions: Option<crate::social::companions::Companions>,
    reports: Option<crate::moderation::report::ReportPort>,
}

impl WorldTransfers {
    /// The port to `world` for a server that opens channels of `served`.
    pub fn new(world: WorldHandle, served: impl IntoIterator<Item = ZoneId>) -> Self {
        Self {
            world,
            served: served.into_iter().collect(),
            social: None,
            companions: None,
            reports: None,
        }
    }

    /// The same with the friends and the party board (Phase 6 Tasks 8 and 14).
    #[must_use]
    pub fn with_companions(self, companions: crate::social::companions::Companions) -> Self {
        Self {
            companions: Some(companions),
            ..self
        }
    }

    /// The same with the task that keeps the reports about chat (Phase 6 Task 19).
    #[must_use]
    pub fn with_reports(self, reports: crate::moderation::report::ReportPort) -> Self {
        Self {
            reports: Some(reports),
            ..self
        }
    }

    /// The same with the ways to the social services (Phase 6 Task 4).
    #[must_use]
    pub fn with_social(self, ports: crate::social::ActorPorts) -> Self {
        Self {
            social: Some(ports),
            ..self
        }
    }

    /// World (the GM's zone transfer finds the character's instance through it, `crate::gm`).
    pub(crate) fn world(&self) -> &WorldHandle {
        &self.world
    }
}

impl crate::party::PartyPort for WorldTransfers {
    fn send(&self, by: crate::party::PartyMember, command: crate::party::PartyCommand) -> bool {
        self.world.send_party_command(by, command)
    }
}

impl TransferPort for WorldTransfers {
    fn parties(&self) -> Option<&dyn crate::party::PartyPort> {
        Some(self)
    }

    fn serves(&self, zone: ZoneId) -> bool {
        self.served.contains(&zone)
    }

    fn social(&self) -> Option<&crate::social::ActorPorts> {
        self.social.as_ref()
    }

    fn companions(&self) -> Option<&crate::social::companions::Companions> {
        self.companions.as_ref()
    }

    fn reports(&self) -> Option<&crate::moderation::report::ReportPort> {
        self.reports.as_ref()
    }

    fn drop_limits(&self) -> Option<std::sync::Arc<dyn crate::instance::DropLimitPort>> {
        Some(std::sync::Arc::new(super::WorldDropLimits::new(
            self.world.clone(),
        )))
    }

    fn player_changed(&self, changed: super::PlayerChanged) {
        let world = self.world.clone();
        // A spawned send, as a transfer's (R-ARCH-1).
        tokio::spawn(async move { world.player_changed(changed).await });
    }

    fn request(&self, request: TransferRequest) {
        let world = self.world.clone();
        // A spawned send: the tick never awaits World's queue (R-ARCH-1). A closed World
        // (shutdown) drops the request; the instance's shutdown ends the player.
        tokio::spawn(async move {
            let _ = world.request_transfer(request).await;
        });
    }
}

/// The [`TransferPort`] of an instance without World (tests, tools): it serves no zone, so every
/// transfer is refused before a request is made.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoTransfers;

impl TransferPort for NoTransfers {
    fn serves(&self, _zone: ZoneId) -> bool {
        false
    }

    fn request(&self, request: TransferRequest) {
        tracing::warn!(
            character_id = request.character.0,
            zone_id = request.zone.0,
            "transfer request without World dropped"
        );
    }
}
