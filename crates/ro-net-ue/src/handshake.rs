//! The server side of the stateless connect handshake (`StatelessConnectHandlerComponent`,
//! Engine/Private/PacketHandlers/StatelessConnectHandlerComponent.cpp; prototype
//! `docs/zone-udp-handshake.md`, `server/components/zone-udp-server.js`).
//!
//! The server keeps no state per client until a handshake completes:
//!
//! 1. The client sends an `InitialPacket` (timestamp 0). The server answers with a `Challenge`
//!    carrying the time and a cookie: HMAC-SHA1 over the time and the client address, keyed with
//!    the active one of two secrets (`GenerateCookie`).
//! 2. The client echoes secret id, time and cookie in a `Response`. The server regenerates the
//!    cookie; if it matches and is younger than [`MAX_COOKIE_LIFETIME_S`], the handshake is
//!    accepted and answered with an `Ack` carrying the cookie. The first four cookie bytes give
//!    the initial packet sequences of both sides ([`initial_sequences`]).
//! 3. A connection packet from an address without connection is answered with a
//!    `RestartHandshake` (decision K107, as the engine, cpp:1343-1356; rate limited to
//!    [`HANDSHAKE_RESTART_MESSAGES_PER_PERIOD`] per [`HANDSHAKE_RESTART_MESSAGE_PERIOD_S`],
//!    guessed): a known client whose address changed (NAT rebinding, port change) then redoes the
//!    handshake and sends its original cookie in a `RestartResponse`; the accepted outcome then
//!    carries that cookie, so the caller can move the existing connection to the new address.
//!    Malformed packets get no reply. The caller names the client ids of its connections that wait for
//!    such a move ([`StatelessHandshake::on_packet_awaiting`]); their packets are counted in a budget of their
//!    own of the same size, so spoofed packets of many addresses, which use up the common budget, never
//!    starve a real client whose address changed (P9-597).
//!
//! **No amplification (Phase 8 Task 4).** Until a client has echoed a cookie its address may be forged,
//! so an answer must not be worth more than the request: a `Challenge` and a `VersionUpgrade` carry at
//! most as much padding as the request, and a `RestartHandshake` the least there is. It is then
//! [`RESTART_REPLY_BYTES`] long; a connection packet can be a few bytes shorter (the client's smallest is
//! 13), and those are answered all the same, because a client with a new address sends little else.
//!
//! The secrets rotate every [`SECRET_UPDATE_TIME_S`] plus a random 0 to
//! [`SECRET_UPDATE_TIME_VARIANCE_S`] seconds (`Tick`, cpp:1879-1894); a cookie stays valid
//! across one rotation. Secrets, cookies and padding come from the injected CSPRNG and the time
//! from the injected clock (R-ARCH-8). No secret or cookie is ever logged (R-SEC-1).

use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use hmac::{Hmac, KeyInit, Mac};
use rand::{CryptoRng, RngExt};
use ro_bitstream::BitWriter;
use ro_protocol::Dir;
use ro_protocol::enums::EHandshakePacketType;
use ro_protocol::facts::UDP_PACKET_SERVER_SESSION_ID;
use ro_protocol::packet::{
    COOKIE_BYTES, HANDSHAKE_ACK_SECRET_ID, HANDSHAKE_ACK_TIMESTAMP_S, HANDSHAKE_CURRENT_VERSION,
    HANDSHAKE_INITIAL_TIMESTAMP_S, HANDSHAKE_MIN_VERSION, HANDSHAKE_NET_CL_UPGRADE_MESSAGE_VERSION,
    HANDSHAKE_RESTART_MESSAGE_PERIOD_S, HANDSHAKE_RESTART_MESSAGES_PER_PERIOD,
    HANDSHAKE_UPGRADE_MESSAGE_PERIOD_S, HANDSHAKE_UPGRADE_MESSAGES_PER_PERIOD, HandshakePacket,
    MAX_COOKIE_LIFETIME_S, NETWORK_FEATURES, NETWORK_VERSION, RANDOM_DATA_BASE_BYTES,
    RANDOM_DATA_VARIANCE_BYTES, SECRET_BYTES, SECRET_COUNT, SECRET_UPDATE_TIME_S,
    SECRET_UPDATE_TIME_VARIANCE_S, SEQUENCE_BITS, StatelessHeader,
};
use ro_util::Clock;
use sha1::Sha1;
use subtle::ConstantTimeEq;

use crate::fact_u8;
use crate::packet::{Datagram, read_datagram, write_handshake_datagram};

/// Bytes of a handshake cookie.
const COOKIE_LEN: usize = COOKIE_BYTES as usize;
/// Bytes of one server secret.
const SECRET_LEN: usize = SECRET_BYTES as usize;
/// The session id the server writes and expects (fact `udp.packet.server_session_id`).
const SERVER_SESSION_ID: u8 = fact_u8(UDP_PACKET_SERVER_SESSION_ID);
/// Mask of a packet sequence number (`MAX_PACKETID - 1`).
const SEQ_MASK: u16 = (1u16 << SEQUENCE_BITS) - 1;
/// Timestamp an `Ack` carries (catalog `HANDSHAKE_ACK_TIMESTAMP_S`, the f64 -1.0).
const ACK_TIMESTAMP: f64 = HANDSHAKE_ACK_TIMESTAMP_S as f64;
/// Timestamp of an `InitialPacket`; it marks an initial connect (catalog, the f64 0.0).
const INITIAL_TIMESTAMP: f64 = HANDSHAKE_INITIAL_TIMESTAMP_S as f64;
/// The least padding of a handshake packet (`CapHandshakePacket`).
const MIN_PADDING: u32 = RANDOM_DATA_BASE_BYTES - RANDOM_DATA_VARIANCE_BYTES;
/// Bytes of a RestartHandshake: the stateless header's 5 bits in front of the handshake bit, the 82
/// bits from there to the network features, the least padding and the termination bit.
pub const RESTART_REPLY_BYTES: usize = 19;
/// Milliseconds per second.
const MS_PER_S: u32 = 1000;

const _: () = assert!(
    SECRET_COUNT == 2,
    "two secrets, selected by a one-bit secret id"
);
const _: () = assert!(RANDOM_DATA_VARIANCE_BYTES <= RANDOM_DATA_BASE_BYTES);

/// HMAC-SHA1, the cookie function.
type HmacSha1 = Hmac<Sha1>;

/// What to do with a datagram from an address without connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandshakeOutcome {
    /// Send this datagram back to the sender (`Challenge`, `RestartHandshake` or
    /// `VersionUpgrade`); nothing else happens.
    Reply(Vec<u8>),
    /// The handshake is complete: send `ack` to the sender and open (or, when `restarted`, move)
    /// the connection.
    Accepted {
        /// Client id of the handshake; every connection packet carries it in its stateless header.
        client_id: u8,
        /// The initial packet sequences of a new connection; `None` for a restarted handshake,
        /// whose connection keeps the sequences it has (the engine derives none, cpp:1458-1460).
        sequences: Option<InitialSequences>,
        /// The authorised cookie: the challenge cookie, or the original cookie of a restarted
        /// handshake, which identifies the existing connection.
        cookie: [u8; COOKIE_LEN],
        /// The client redid the handshake from a new address (`RestartResponse`): the caller
        /// moves the connection whose cookie equals `cookie` instead of opening a new one.
        restarted: bool,
        /// The `Ack` datagram.
        ack: Vec<u8>,
    },
    /// Drop the datagram.
    Ignore,
}

/// The initial packet sequences of a connection, from its handshake cookie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InitialSequences {
    /// Sequence of the server's first connection packet.
    pub server: u16,
    /// Sequence of the client's first connection packet.
    pub client: u16,
}

/// Initial packet sequences from a handshake cookie: the first two bytes (an `int16`, little
/// endian) masked to the sequence width are the server's, the next two the client's
/// (`IncomingConnectionless` cpp:1453-1456, `UIpNetDriver::ProcessConnectionlessPacket`).
pub fn initial_sequences(cookie: &[u8; COOKIE_LEN]) -> InitialSequences {
    let [s0, s1, c0, c1, ..] = *cookie;
    InitialSequences {
        server: u16::from_le_bytes([s0, s1]) & SEQ_MASK,
        client: u16::from_le_bytes([c0, c1]) & SEQ_MASK,
    }
}

/// A counter of replies per period (the engine's VersionUpgrade limit, cpp:1413-1426): the
/// period restarts when it is over; within it the replies are counted.
#[derive(Debug, Clone, Copy)]
struct ReplyLimit {
    /// Replies allowed per period.
    per_period: u32,
    /// Length of a period in seconds.
    period_s: f64,
    /// Start of the current period (`LastUpgradeMessagePeriodStart`).
    start_s: f64,
    /// Replies of the current period (`UpgradeMessageCounter`).
    count: u32,
}

impl ReplyLimit {
    fn new(per_period: u32, period_s: u32) -> Self {
        Self {
            per_period,
            period_s: f64::from(period_s),
            start_s: 0.0,
            count: 0,
        }
    }

    /// Counts a reply at `now_s`; `true` if it may be sent.
    fn allow(&mut self, now_s: f64) -> bool {
        if now_s - self.start_s >= self.period_s {
            self.start_s = now_s;
            self.count = 0;
        } else {
            self.count = self.count.saturating_add(1);
        }
        self.count < self.per_period
    }
}

/// The connectionless handshake handler of the server (one per UDP socket).
pub struct StatelessHandshake {
    /// The two secrets the cookies are keyed with (`HandshakeSecret`).
    secret: [[u8; SECRET_LEN]; 2],
    /// Index of the secret new cookies use (`ActiveSecret`).
    active_secret: u8,
    /// Elapsed seconds of the last rotation (`LastSecretUpdateTimestamp`).
    last_secret_update_s: f64,
    /// Seconds after the last rotation when the next is due (15 plus the random variance).
    rotation_interval_s: f64,
    /// Handshake packets the server sent; written in RestartHandshake and VersionUpgrade
    /// (`SentHandshakePacketCount`), wrapping.
    sent_count: u8,
    /// Limit of the VersionUpgrade replies (engine).
    upgrade_limit: ReplyLimit,
    /// Limit of the RestartHandshake replies (K107, guessed values).
    restart_limit: ReplyLimit,
    /// Limit of the RestartHandshake replies to the client ids the caller awaits (P9-597): the same values,
    /// apart from [`Self::restart_limit`].
    awaited_limit: ReplyLimit,
    /// Time zero of the elapsed time (`UNetDriver::GetElapsedTime`).
    start: Instant,
    clock: Arc<dyn Clock>,
    rng: Box<dyn CryptoRng + Send>,
}

impl fmt::Debug for StatelessHandshake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The secrets are never printed (R-SEC-1).
        f.debug_struct("StatelessHandshake")
            .field("active_secret", &self.active_secret)
            .field("last_secret_update_s", &self.last_secret_update_s)
            .field("rotation_interval_s", &self.rotation_interval_s)
            .field("sent_count", &self.sent_count)
            .finish_non_exhaustive()
    }
}

impl StatelessHandshake {
    /// Creates the handler with two fresh secrets, the first active (`UpdateSecret` on first use).
    /// `rng` must be a CSPRNG in production: the secrets make cookies unforgeable.
    pub fn new(rng: Box<dyn CryptoRng + Send>, clock: Arc<dyn Clock>) -> Self {
        let start = clock.now();
        let mut handshake = Self {
            secret: [[0; SECRET_LEN]; 2],
            active_secret: 0,
            last_secret_update_s: 0.0,
            rotation_interval_s: 0.0,
            sent_count: 0,
            upgrade_limit: ReplyLimit::new(
                HANDSHAKE_UPGRADE_MESSAGES_PER_PERIOD,
                HANDSHAKE_UPGRADE_MESSAGE_PERIOD_S,
            ),
            restart_limit: ReplyLimit::new(
                HANDSHAKE_RESTART_MESSAGES_PER_PERIOD,
                HANDSHAKE_RESTART_MESSAGE_PERIOD_S,
            ),
            awaited_limit: ReplyLimit::new(
                HANDSHAKE_RESTART_MESSAGES_PER_PERIOD,
                HANDSHAKE_RESTART_MESSAGE_PERIOD_S,
            ),
            start,
            clock,
            rng,
        };
        for secret in &mut handshake.secret {
            handshake.rng.fill_bytes(secret);
        }
        handshake.rotation_interval_s = handshake.draw_rotation_interval();
        handshake
    }

    /// Index of the secret new cookies are made with.
    pub fn active_secret(&self) -> u8 {
        self.active_secret
    }

    /// Seconds since the handler was created; the timestamp of a challenge.
    pub fn elapsed_s(&self) -> f64 {
        self.clock
            .now()
            .saturating_duration_since(self.start)
            .as_secs_f64()
    }

    /// Switches to the other secret and gives it a new value (`UpdateSecret`). Cookies of the
    /// previous secret stay valid until they expire.
    pub fn rotate(&mut self) {
        self.last_secret_update_s = self.elapsed_s();
        self.active_secret = u8::from(self.active_secret == 0);
        let index = usize::from(self.active_secret);
        if let Some(secret) = self.secret.get_mut(index) {
            self.rng.fill_bytes(secret);
        }
        self.rotation_interval_s = self.draw_rotation_interval();
    }

    /// Rotates the secrets when the interval has passed (`Tick` of the server). [`Self::on_packet`]
    /// calls it first, so a caller that only feeds packets still rotates.
    pub fn tick(&mut self) {
        if self.elapsed_s() - self.last_secret_update_s - self.rotation_interval_s > 0.0 {
            self.rotate();
        }
    }

    fn draw_rotation_interval(&mut self) -> f64 {
        let variance_ms = self
            .rng
            .random_range(0..=SECRET_UPDATE_TIME_VARIANCE_S.saturating_mul(MS_PER_S));
        f64::from(SECRET_UPDATE_TIME_S) + f64::from(variance_ms) / f64::from(MS_PER_S)
    }

    /// Handles one datagram from `from`, an address without connection (`IncomingConnectionless`).
    /// `bits` is the whole datagram. Never panics on untrusted input (R-PROTO-7).
    ///
    /// A well-formed connection packet with our session id is answered with a rate-limited
    /// `RestartHandshake` (K107). Like the engine (`bFromRecentlyDisconnected`, cpp:1349), the
    /// caller must not pass late packets of a connection it has just closed: their address would
    /// otherwise be asked to restart a handshake for a connection that no longer exists.
    pub fn on_packet(&mut self, from: SocketAddr, bits: &[u8]) -> HandshakeOutcome {
        self.on_packet_awaiting(from, bits, |_| false)
    }

    /// [`Self::on_packet`], where `awaited` names the client ids of the caller's connections that wait for a
    /// move (their address went quiet): a connection packet with such a client id is counted in a budget of its
    /// own (P9-597), so spoofed packets that use up the common budget never starve it. A forger that names such
    /// an id gets one RestartHandshake, the shortest answer there is, from that budget only.
    pub fn on_packet_awaiting(
        &mut self,
        from: SocketAddr,
        bits: &[u8],
        awaited: impl Fn(u8) -> bool,
    ) -> HandshakeOutcome {
        self.tick();
        let datagram = match read_datagram(bits, Dir::C2S) {
            Ok(datagram) => datagram,
            Err(error) => {
                tracing::debug!(%from, %error, "handshake: malformed datagram dropped");
                return HandshakeOutcome::Ignore;
            }
        };
        match datagram {
            Datagram::Connection { header, .. } => {
                if header.session_id != SERVER_SESSION_ID {
                    return HandshakeOutcome::Ignore;
                }
                // A connection packet from an unknown address: maybe a known client whose
                // address changed. Ask it to redo the handshake (cpp:1349-1356, K107).
                let now_s = self.elapsed_s();
                let limit = if awaited(header.client_id) {
                    &mut self.awaited_limit
                } else {
                    &mut self.restart_limit
                };
                if !limit.allow(now_s) {
                    return HandshakeOutcome::Ignore;
                }
                tracing::debug!(%from, "handshake: restart requested from an unknown address");
                self.reply(
                    header.client_id,
                    HANDSHAKE_MIN_VERSION,
                    EHandshakePacketType::RestartHandshake,
                    true,
                    None,
                    None,
                    MIN_PADDING,
                )
            }
            Datagram::Handshake { header, packet } => self.on_handshake(from, &header, &packet),
        }
    }

    fn on_handshake(
        &mut self,
        from: SocketAddr,
        header: &StatelessHeader,
        packet: &HandshakePacket,
    ) -> HandshakeOutcome {
        // Only a server sends these types; a server ignores them (ParseHandshakePacket accepts
        // them in client mode only).
        if matches!(
            packet.packet_type,
            EHandshakePacketType::RestartHandshake | EHandshakePacketType::VersionUpgrade
        ) {
            return HandshakeOutcome::Ignore;
        }
        let session_ok = header.session_id == SERVER_SESSION_ID;
        let target_version = check_version(packet);
        let initial = packet.packet_type == EHandshakePacketType::InitialPacket
            && packet.timestamp == Some(INITIAL_TIMESTAMP);

        // The request's own padding bounds the answer's: both have the same length without it.
        let padding = u32::try_from(packet.random_padding.len()).unwrap_or(MIN_PADDING);
        let Some(version) = target_version.filter(|_| session_ok || initial) else {
            if target_version.is_none()
                && initial
                && packet.cur_version >= HANDSHAKE_NET_CL_UPGRADE_MESSAGE_VERSION
            {
                return self.version_upgrade(header.client_id, padding);
            }
            tracing::debug!(%from, session_ok, "handshake: packet with a wrong version or session dropped");
            return HandshakeOutcome::Ignore;
        };

        if initial {
            return self.challenge(from, header.client_id, packet.sent_count, version, padding);
        }
        self.challenge_response(from, header.client_id, packet, version)
    }

    /// `SendConnectChallenge`.
    fn challenge(
        &mut self,
        from: SocketAddr,
        client_id: u8,
        client_sent_count: u8,
        version: u8,
        max_padding: u32,
    ) -> HandshakeOutcome {
        let timestamp = self.elapsed_s();
        let Some(cookie) = self.generate_cookie(from, self.active_secret, timestamp) else {
            return HandshakeOutcome::Ignore;
        };
        tracing::debug!(%from, "handshake: challenge sent");
        self.reply(
            client_id,
            version,
            EHandshakePacketType::Challenge,
            false,
            Some(client_sent_count),
            Some((self.active_secret, timestamp, cookie)),
            max_padding,
        )
    }

    /// The challenge response branch of `IncomingConnectionless` (cpp:1430-1486).
    fn challenge_response(
        &mut self,
        from: SocketAddr,
        client_id: u8,
        packet: &HandshakePacket,
        version: u8,
    ) -> HandshakeOutcome {
        let (Some(secret_id), Some(timestamp), Some(cookie)) =
            (packet.secret_id, packet.timestamp, packet.cookie)
        else {
            return HandshakeOutcome::Ignore;
        };
        let now = self.elapsed_s();
        let cookie_age = now - timestamp;
        let secret_age = timestamp - self.last_secret_update_s;
        // NaN fails every comparison, so a NaN timestamp is never valid.
        let lifetime_ok = cookie_age >= 0.0 && f64::from(MAX_COOKIE_LIFETIME_S) - cookie_age > 0.0;
        let secret_ok = if secret_id == self.active_secret {
            secret_age >= 0.0
        } else {
            secret_age <= 0.0
        };
        if !(lifetime_ok && secret_ok) {
            tracing::debug!(%from, "handshake: expired cookie dropped");
            return HandshakeOutcome::Ignore;
        }
        let Some(expected) = self.generate_cookie(from, secret_id, timestamp) else {
            return HandshakeOutcome::Ignore;
        };
        if !bool::from(expected.ct_eq(&cookie)) {
            tracing::debug!(%from, "handshake: cookie mismatch");
            return HandshakeOutcome::Ignore;
        }
        let restarted = packet.restart_handshake;
        let authorised = if restarted {
            // A restarted handshake carries the cookie of the original connection; without it
            // there is no connection to move.
            match packet.orig_cookie {
                Some(orig) => orig,
                None => return HandshakeOutcome::Ignore,
            }
        } else {
            cookie
        };
        let ack = match self.reply(
            client_id,
            version,
            EHandshakePacketType::Ack,
            false,
            Some(packet.sent_count),
            Some((HANDSHAKE_ACK_SECRET_ID, ACK_TIMESTAMP, authorised)),
            // The cookie proves the address: nothing to hold back.
            RANDOM_DATA_BASE_BYTES,
        ) {
            HandshakeOutcome::Reply(bytes) => bytes,
            _ => return HandshakeOutcome::Ignore,
        };
        let sequences = (!restarted).then(|| initial_sequences(&authorised));
        tracing::debug!(%from, restarted, "handshake: accepted");
        HandshakeOutcome::Accepted {
            client_id,
            sequences,
            cookie: authorised,
            restarted,
            ack,
        }
    }

    /// `SendVersionUpgradeMessage`, rate limited like the engine (cpp:1404-1426).
    fn version_upgrade(&mut self, client_id: u8, max_padding: u32) -> HandshakeOutcome {
        if !self.upgrade_limit.allow(self.elapsed_s()) {
            return HandshakeOutcome::Ignore;
        }
        self.reply(
            client_id,
            HANDSHAKE_CURRENT_VERSION,
            EHandshakePacketType::VersionUpgrade,
            false,
            None,
            None,
            max_padding,
        )
    }

    /// Writes one handshake packet to the client (`BeginHandshakePacket`, the body,
    /// `CapHandshakePacket`). `echo_count` is the client's packet count for Challenge and Ack;
    /// the other types carry the server's own count. `cookie_part` is secret id, timestamp and
    /// cookie for the types that have them. The padding is at most `max_padding` bytes.
    #[expect(
        clippy::too_many_arguments,
        reason = "the fields that differ between the server's five handshake packets"
    )]
    fn reply(
        &mut self,
        client_id: u8,
        version: u8,
        packet_type: EHandshakePacketType,
        restart_handshake: bool,
        echo_count: Option<u8>,
        cookie_part: Option<(u8, f64, [u8; COOKIE_LEN])>,
        max_padding: u32,
    ) -> HandshakeOutcome {
        let header = StatelessHeader {
            session_id: SERVER_SESSION_ID,
            client_id,
            is_handshake: true,
        };
        let packet = HandshakePacket {
            restart_handshake,
            min_version: HANDSHAKE_MIN_VERSION,
            cur_version: version,
            packet_type,
            sent_count: echo_count.unwrap_or(self.sent_count),
            network_version: Some(NETWORK_VERSION),
            network_features: Some(NETWORK_FEATURES),
            secret_id: cookie_part.map(|(id, _, _)| id),
            timestamp: cookie_part.map(|(_, ts, _)| ts),
            cookie: cookie_part.map(|(_, _, cookie)| cookie),
            orig_cookie: None,
            random_padding: self.random_padding(max_padding),
        };
        match write_handshake_datagram(&header, &packet) {
            Ok(bytes) => {
                self.sent_count = self.sent_count.wrapping_add(1);
                HandshakeOutcome::Reply(bytes)
            }
            Err(error) => {
                tracing::warn!(%error, "handshake: reply could not be written");
                HandshakeOutcome::Ignore
            }
        }
    }

    /// `CapHandshakePacket`'s random data: `RANDOM_DATA_BASE_BYTES - RandRange(0,
    /// RANDOM_DATA_VARIANCE_BYTES)` bytes, each `Rand() % 255`; cut to `max` bytes, never below the
    /// least the engine writes.
    fn random_padding(&mut self, max: u32) -> Vec<u8> {
        let shorter = self.rng.random_range(0..=RANDOM_DATA_VARIANCE_BYTES);
        let len = RANDOM_DATA_BASE_BYTES
            .saturating_sub(shorter)
            .min(max.max(MIN_PADDING));
        (0..len)
            .map(|_| {
                let value = self.rng.next_u32() % u32::from(u8::MAX);
                u8::try_from(value).unwrap_or(0)
            })
            .collect()
    }

    /// `GenerateCookie`: HMAC-SHA1 over the timestamp (f64 little endian) and the address string
    /// `ip:port` as an FString archive, keyed with secret `secret_id`.
    fn generate_cookie(
        &self,
        from: SocketAddr,
        secret_id: u8,
        timestamp: f64,
    ) -> Option<[u8; COOKIE_LEN]> {
        let secret = self.secret.get(usize::from(secret_id != 0))?;
        let mut data = BitWriter::new();
        data.write_f64_le(timestamp);
        data.write_fstring(&from.to_string()).ok()?;
        let mut mac = <HmacSha1 as KeyInit>::new_from_slice(secret).ok()?;
        mac.update(&data.finish(false));
        <[u8; COOKIE_LEN]>::try_from(mac.finalize().into_bytes().as_slice()).ok()
    }
}

/// `CheckVersion` of the server: the handshake version both sides speak, or `None` when the
/// client's range does not overlap ours or its runtime features differ. A shipping server does
/// not compare the network version here (net.HandshakeEnforceNetworkCLVersion = 0); NMT_Hello
/// does.
fn check_version(packet: &HandshakePacket) -> Option<u8> {
    let range_ok = packet.min_version >= HANDSHAKE_MIN_VERSION
        && packet.min_version <= HANDSHAKE_CURRENT_VERSION
        && packet.min_version <= packet.cur_version;
    let features_ok = packet.network_features == Some(NETWORK_FEATURES);
    (range_ok && features_ok).then(|| packet.cur_version.min(HANDSHAKE_CURRENT_VERSION))
}
