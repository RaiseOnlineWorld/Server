//! What the login API needs from World. `ro-login` does not import `ro-game` (R-ARCH-5): the server
//! wiring (Task 34) implements [`WorldGateway`] over `ro_game::world::WorldHandle`, the tests use a
//! fake. World owns the login sessions and their lifetime; the login API only asks.

use ro_db::AccountRow;
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, ZoneId};
use std::future::Future;
use std::net::IpAddr;

/// Where a selected character enters the game (`/select-character`, Task 28).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneTicket {
    /// Address of the zone endpoint the client connects to (`ZoneIP`; the client takes an IPv4
    /// address).
    pub zone_ip: IpAddr,
    /// UDP port of the zone endpoint (`ZonePort`; the TCP port is this plus `tcp.port_offset`).
    pub zone_port: u16,
    /// The main zone of the channel World picked (with the content it gives `ZoneName` and
    /// `ZoneNamePacket`).
    pub zone: ZoneId,
    /// The channel's number, from 1 (its game-server row's, K113 Q2); the suffix of `ZoneName`
    /// (`Dorion 2`).
    pub channel: u32,
    /// The channel's wire zone number, `zone + channel - 1` (`m_nZoneNumber`: 7001 for Dorion 2,
    /// so the response names one channel throughout; guessed for channel ≥ 2, the official
    /// `/select-character` of a channel-2 character was not recorded).
    pub wire_zone: ZoneId,
}

/// Why World refused a request. Never carries a credential value (R-SEC-1).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GatewayError {
    /// The session key is unknown, ended (logout, a newer login) or expired.
    #[error("the session is not live")]
    SessionRejected,
    /// The account, or the character that was selected, is banned (Phase 6 Task 19).
    #[error("banned")]
    Punished,
    /// The character does not exist or belongs to another account.
    #[error("the character is not a character of this account")]
    CharacterNotOwned,
    /// No open channel here serves the character's zone.
    #[error("the character's zone is not served here")]
    ZoneNotServed,
    /// Every channel of the character's zone is full.
    #[error("every channel of the zone is full")]
    ChannelsFull,
    /// World cannot answer (shut down, or a database failure behind it).
    #[error("world is unavailable")]
    Unavailable,
}

/// The login API's view of World.
pub trait WorldGateway: Send + Sync + 'static {
    /// Opens the login session of an account (`/login`); a session the account already had ends.
    /// World keeps the login name and the authority of the row (K94 P4, P6). A banned account gets no session
    /// and keeps the one it had until that ends by itself ([`GatewayError::Punished`]).
    fn open_session(
        &self,
        account: &AccountRow,
    ) -> impl Future<Output = Result<SessionKey, GatewayError>> + Send;

    /// The account of a live session: every request after `/login` is checked with it. The session
    /// token is signed with this process's key (K123), but the session may have ended since (logout,
    /// a newer login, its lifetime), which only World knows.
    fn session(
        &self,
        session: &SessionKey,
    ) -> impl Future<Output = Result<AccountId, GatewayError>> + Send;

    /// Selects a character for the game (`/select-character`, Task 28).
    fn select(
        &self,
        account: AccountId,
        session: &SessionKey,
        character: CharacterId,
    ) -> impl Future<Output = Result<ZoneTicket, GatewayError>> + Send;

    /// Every open channel of this process: (zone, channel number), for the `ZoneName` of
    /// `/characters` (a character's stored channel names its entry while it is open, K127).
    fn open_channels(
        &self,
    ) -> impl Future<Output = Result<Vec<(ZoneId, u16)>, GatewayError>> + Send;

    /// Ends a login session (`/logout`).
    fn logout(&self, session: &SessionKey)
    -> impl Future<Output = Result<(), GatewayError>> + Send;
}
