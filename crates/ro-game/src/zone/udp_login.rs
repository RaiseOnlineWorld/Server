//! The NMT login of a UDP link at the endpoint (spec 8: "the handshake until the token arrives
//! runs at the endpoint"; prototype `docs/zone-nmt-handshake.md`).
//!
//! The server side of the engine's login (`UWorld::NotifyControlMessage` with
//! `UNetConnection::IsClientMsgTypeValid`): while a client logs in, only the message the server
//! expects next is valid, anything else closes the connection.
//!
//! 1. NMT_Hello: a client whose network version or runtime features differ from ours gets
//!    NMT_Upgrade and is closed (it cannot speak this build); a client that asks for packet
//!    encryption is closed (the server has none). Otherwise the server sends NMT_Challenge with a
//!    fresh challenge text (`udp.nmt.challenge_format`).
//! 2. NMT_Login: the URL option `GuidHash` (`udp.token.login_option`) is the credential the
//!    endpoint resolves with World, together with `MyUserId`, which must be the account the credential
//!    was issued to (G-P8-11 (a); the client writes it in every captured login, under the name of the
//!    zone TCP login's option). The other options are parsed and ignored (K85, G-P1-09); the
//!    challenge response is not checked (the engine's default login does not check it either).
//!
//! The welcome (NMT_Welcome) and everything after it is the instance's (Task 33).

use super::options::UrlOptions;
use super::str_eq;
use crate::violation::{Severity, ViolationKind};
use crate::world::ClaimedIdentity;
use rand::CryptoRng;
use ro_net_ue::{ConnError, Incoming, UeConnection};
use ro_protocol::FString;
use ro_protocol::facts;
use ro_protocol::nmt::{Challenge, Hello, Login, NmtMessage, Upgrade};
use ro_protocol::packet::{NETWORK_FEATURES, NETWORK_VERSION};
use ro_protocol::refusal::refused_control;
use ro_protocol::wire_dump::{Flow, Outcome, WireTap};
use ro_util::AccountId;
use ro_util::credential::GuidHash;
use ro_util::source_places::Place;
use std::fmt::Write as _;
use std::time::Instant;

const _: () = assert!(
    str_eq(facts::UDP_NMT_CHALLENGE_FORMAT, "upper-hex-u32"),
    "the challenge below is a u32 as 8 uppercase hex digits"
);
const _: () = assert!(
    str_eq(facts::UDP_TOKEN_WIRE, "nmt-login-url-option"),
    "the GuidHash is read from the URL options of NMT_Login"
);

/// The memory the received bunches of a link may take while it logs in: its two messages, Hello and
/// Login, are 278 bytes in the captures. With the full limit of a connection the links of
/// `udp_max_pending` could hold gigabytes. 16 KiB, guessed.
pub(super) const LOGIN_RECEIVE_BYTES: usize = 16 * 1024;

/// Where the NMT login of a link stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LoginStage {
    /// The handshake is accepted; NMT_Hello comes next.
    AwaitingHello,
    /// NMT_Challenge was sent; NMT_Login comes next.
    AwaitingLogin,
    /// The GuidHash is being resolved by World; no control message is valid.
    Resolving,
}

/// A violation that closes a link: kind, severity and a fixed description.
pub(super) type LinkViolation = (ViolationKind, Severity, &'static str);

/// What the client presents in its NMT_Login. The GuidHash's `Debug` is redacted (R-SEC-1).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct UdpCredential {
    pub guid_hash: GuidHash,
    pub claimed: ClaimedIdentity,
}

/// What the endpoint does after a datagram of a link in its login.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum LoginStep {
    /// Nothing more.
    Continue,
    /// Resolve this credential with World.
    Resolve(UdpCredential),
    /// The client speaks another build: it was told so, close the link.
    WrongVersion { version: u32, features: u16 },
    /// Close the link, recording the violation if there is one.
    Close(Option<LinkViolation>),
}

/// A link in its NMT login.
#[derive(Debug)]
pub(super) struct LoginLink {
    pub conn: Box<UeConnection>,
    pub stage: LoginStage,
    /// When the handshake was accepted (for `udp_login_timeout_ms`).
    pub since: Instant,
    /// Its place among the links in their login, free again when the login ends either way.
    _place: Place,
    /// The development wire log of this link (Task 41, G-Q-64; off in production).
    wire: WireTap,
}

impl LoginLink {
    pub(super) fn new(conn: Box<UeConnection>, now: Instant, place: Place, wire: WireTap) -> Self {
        Self {
            conn,
            stage: LoginStage::AwaitingHello,
            since: now,
            _place: place,
            wire,
        }
    }

    /// Feeds one connection datagram and runs the control messages it carried.
    pub(super) fn on_datagram(
        &mut self,
        datagram: &[u8],
        now: Instant,
        rng: &mut dyn CryptoRng,
    ) -> LoginStep {
        let incoming = match self.conn.on_datagram(datagram, now) {
            Ok(incoming) => incoming,
            Err(error) => return refused_datagram(&error, &self.wire),
        };
        let mut step = LoginStep::Continue;
        for item in incoming {
            // Bunches of other channels before the welcome are not ours to handle.
            let Incoming::Control(msg) = item else {
                continue;
            };
            step = self.on_control(msg, rng);
            if matches!(step, LoginStep::Close(_) | LoginStep::WrongVersion { .. }) {
                break;
            }
        }
        step
    }

    fn on_control(&mut self, msg: NmtMessage, rng: &mut dyn CryptoRng) -> LoginStep {
        // The message itself is never logged by `tracing`: an NMT_Login carries the GuidHash. The
        // wire log writes only records that are not implemented (the handshake's four are), and
        // never the bytes of a record with a secret field.
        let outcome = match (self.stage, &msg) {
            (LoginStage::AwaitingHello, NmtMessage::Hello(_))
            | (LoginStage::AwaitingLogin, NmtMessage::Login(_))
            | (
                _,
                NmtMessage::Abort(_)
                | NmtMessage::Failure(_)
                | NmtMessage::SecurityViolation(_)
                | NmtMessage::CloseReason(_),
            ) => Outcome::Handled,
            (_, msg) if refused_control(msg).is_some() => Outcome::Refused,
            _ => Outcome::NotServed,
        };
        self.wire.nmt(Flow::In, &msg, outcome);
        match (self.stage, msg) {
            (LoginStage::AwaitingHello, NmtMessage::Hello(hello)) => self.on_hello(&hello, rng),
            (LoginStage::AwaitingLogin, NmtMessage::Login(login)) => self.on_login(&login),
            // The client gives up or says why it closes: no violation.
            (
                _,
                NmtMessage::Abort(_)
                | NmtMessage::Failure(_)
                | NmtMessage::SecurityViolation(_)
                | NmtMessage::CloseReason(_),
            ) => LoginStep::Close(None),
            // The engine takes only the message it waits for, so a refused one ends the login too.
            (_, msg) if refused_control(&msg).is_some() => LoginStep::Close(Some((
                ViolationKind::RefusedCall,
                Severity::Low,
                "refused control message during the login",
            ))),
            _ => LoginStep::Close(Some((
                ViolationKind::UnexpectedMessage,
                Severity::Medium,
                "control message out of the login order",
            ))),
        }
    }

    fn on_hello(&mut self, hello: &Hello, rng: &mut dyn CryptoRng) -> LoginStep {
        if hello.local_network_version != NETWORK_VERSION || hello.net_features != NETWORK_FEATURES
        {
            let upgrade = NmtMessage::Upgrade(Upgrade {
                remote_network_version: NETWORK_VERSION,
                net_features: NETWORK_FEATURES,
            });
            match self.conn.send_control(&upgrade) {
                Ok(()) => self.wire.nmt(Flow::Out, &upgrade, Outcome::Sent),
                Err(error) => tracing::debug!(%error, "NMT_Upgrade not sent"),
            }
            return LoginStep::WrongVersion {
                version: hello.local_network_version,
                features: hello.net_features,
            };
        }
        let token_empty = hello
            .encryption_token
            .to_text()
            .is_ok_and(|token| token.is_empty());
        if !token_empty {
            return LoginStep::Close(Some((
                ViolationKind::UnexpectedMessage,
                Severity::Medium,
                "client asks for packet encryption",
            )));
        }
        let challenge = NmtMessage::Challenge(Challenge {
            challenge: FString::new(&challenge_text(rng)),
        });
        if let Err(error) = self.conn.send_control(&challenge) {
            tracing::debug!(%error, "NMT_Challenge not sent");
            return LoginStep::Close(None);
        }
        self.wire.nmt(Flow::Out, &challenge, Outcome::Sent);
        self.stage = LoginStage::AwaitingLogin;
        LoginStep::Continue
    }

    fn on_login(&mut self, login: &Login) -> LoginStep {
        let malformed = |detail| {
            LoginStep::Close(Some((
                ViolationKind::MalformedPacket,
                Severity::Medium,
                detail,
            )))
        };
        let Ok(url) = login.url.to_text() else {
            return malformed("login URL is not text");
        };
        let Ok(options) = UrlOptions::parse(&url) else {
            return malformed("login URL options are malformed");
        };
        let Some(guid_hash) = options
            .value(facts::UDP_TOKEN_LOGIN_OPTION)
            .filter(|v| !v.is_empty())
        else {
            return malformed("login URL has no GuidHash");
        };
        let user_id = options
            .value(facts::TCP_LOGIN_USER_ID_OPTION)
            .and_then(|v| v.parse::<i64>().ok());
        let Some(user_id) = user_id else {
            return malformed("login URL has no user id");
        };
        // K85 (G-P1-09): the other options are ignored; only their names are logged.
        for name in options.names().filter(|name| {
            ![
                facts::UDP_TOKEN_LOGIN_OPTION,
                facts::TCP_LOGIN_USER_ID_OPTION,
            ]
            .contains(name)
        }) {
            tracing::debug!(option = name, "login URL option ignored");
        }
        self.stage = LoginStage::Resolving;
        LoginStep::Resolve(UdpCredential {
            guid_hash: GuidHash::new(guid_hash.to_owned()),
            claimed: ClaimedIdentity {
                account: AccountId(user_id),
                account_name: None,
            },
        })
    }
}

/// The violation of a datagram the connection refused: too much that waits is a flood, everything else
/// broke the protocol. Also the instance's, for an attached connection.
pub(crate) fn conn_violation(error: &ConnError) -> (ViolationKind, &'static str) {
    match error {
        ConnError::ReceiveBudgetExceeded { .. } => (
            ViolationKind::FloodRate,
            "too many received bunches wait for a missing one",
        ),
        _ => (
            ViolationKind::MalformedPacket,
            "udp datagram refused by the connection",
        ),
    }
}

/// The step for a datagram the connection refused: every [`ConnError`] closes a UE connection
/// (the engine's `ENetCloseResult`); the client broke the protocol (R-SEC-3). The error itself is
/// logged at debug only: it never carries a credential. A control message that did not decode goes
/// to the wire log with its bits (G-Q-64; a record with a secret field without them).
fn refused_datagram(error: &ConnError, wire: &WireTap) -> LoginStep {
    tracing::debug!(%error, "datagram refused during the login");
    if let ConnError::ControlDecode { message, .. } = error {
        let bits = message.bits();
        wire.nmt_refused(bits.len(), bits.as_bytes());
    }
    let (kind, detail) = conn_violation(error);
    LoginStep::Close(Some((kind, Severity::Medium, detail)))
}

/// A challenge text: a random `u32` as 8 uppercase hex digits (`udp.nmt.challenge_format`). The
/// engine uses the CPU cycle counter; the value only has to differ between connections.
fn challenge_text(rng: &mut dyn CryptoRng) -> String {
    let mut text = String::with_capacity(8);
    // Writing into a String cannot fail.
    let _ = write!(text, "{:08X}", rng.next_u32());
    text
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

    use super::*;
    use ro_util::source_limit::Sources;
    use ro_util::source_places::{PlaceLimits, SourcePlaces};
    use std::time::Duration;

    #[test]
    fn a_connection_that_holds_too_much_is_a_flood_and_the_rest_is_malformed() {
        let budget = ConnError::ReceiveBudgetExceeded { bytes: 5_000_000 };
        assert_eq!(conn_violation(&budget).0, ViolationKind::FloodRate);
        let other = ConnError::BadChannelIndex(40_000);
        assert_eq!(conn_violation(&other).0, ViolationKind::MalformedPacket);
    }

    fn link() -> LoginLink {
        link_with(WireTap::off())
    }

    fn link_with(wire: WireTap) -> LoginLink {
        let places = SourcePlaces::new(
            PlaceLimits::shared(1, 1, 1),
            Sources::default(),
            Duration::from_secs(60),
        );
        let now = Instant::now();
        let place = places.enter([127, 0, 0, 1].into(), now).unwrap();
        let sequences = ro_net_ue::InitialSequences {
            server: 0,
            client: 0,
        };
        let conn = Box::new(UeConnection::new(0, sequences, now));
        LoginLink::new(conn, now, place, wire)
    }

    fn step(url: &str) -> LoginStep {
        link().on_login(&Login {
            client_response: FString::new("0"),
            url: FString::new(url),
            unique_id: ro_protocol::ue::UniqueNetId::empty(),
            online_platform_name: FString::new(""),
        })
    }

    /// Phase 8 Task 14: before the welcome the engine takes only the message it waits for. A client that
    /// gives up has done nothing wrong; a refused message is a violation of its own kind.
    #[test]
    fn a_message_out_of_the_login_order_ends_the_login() {
        use rand::SeedableRng as _;
        use ro_protocol::nmt::{DebugText, EncryptionAck, Failure, Join};
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let text = || FString::new("x");
        for (msg, kind) in [
            (NmtMessage::Failure(Failure { error_msg: text() }), None),
            (
                NmtMessage::EncryptionAck(EncryptionAck {}),
                Some(ViolationKind::RefusedCall),
            ),
            (
                NmtMessage::DebugText(DebugText { text: text() }),
                Some(ViolationKind::RefusedCall),
            ),
            (
                NmtMessage::Join(Join {}),
                Some(ViolationKind::UnexpectedMessage),
            ),
        ] {
            let LoginStep::Close(violation) = link().on_control(msg.clone(), &mut rng) else {
                panic!("{msg:?} is taken");
            };
            assert_eq!(violation.map(|(kind, ..)| kind), kind, "{msg:?}");
        }
    }

    /// G-Q-64: a link in its login writes to the wire log, under its link id, a control message
    /// that did not decode (refused, with its bits) and a received message whose record is not
    /// implemented; other refused datagrams and implemented messages write nothing.
    #[test]
    fn a_link_in_its_login_writes_to_the_wire_log() {
        use rand::SeedableRng as _;
        use ro_net_ue::{Bits, NmtError, RefusedControl};
        use ro_protocol::DecodeError;
        use ro_protocol::nmt::{Failure, Join};
        use ro_protocol::wire_dump::{Body, Peer, WireDump};
        /// `NMT_DestructionInfo` (22): no codec.
        const NO_CODEC: u8 = 22;
        const LINK: u64 = 3;
        let (dump, rx) = WireDump::channel(8);
        let undecoded = ConnError::ControlDecode {
            error: NmtError::Decode(DecodeError::NmtNoCodec { index: NO_CODEC }),
            message: RefusedControl::new(Bits::from_bytes(&[NO_CODEC, 0xab], 16)),
        };
        let step = refused_datagram(&undecoded, &dump.tap(Peer::Link(LINK)));
        assert_eq!(
            step,
            LoginStep::Close(Some((
                ViolationKind::MalformedPacket,
                Severity::Medium,
                "udp datagram refused by the connection"
            )))
        );
        // The refused message is written.
        let event = rx.try_recv().unwrap();
        assert_eq!(event.peer, Peer::Link(LINK));
        assert_eq!(event.flow, Flow::In);
        assert_eq!(event.outcome, Outcome::Refused);
        assert_eq!(event.record_id(), "nmt:DestructionInfo");
        assert_eq!(
            event.body,
            Body::Nmt {
                index: NO_CODEC,
                bits: 16,
                data: vec![NO_CODEC, 0xab]
            }
        );
        refused_datagram(
            &ConnError::BadChannelIndex(40_000),
            &dump.tap(Peer::Link(LINK)),
        );
        assert!(rx.try_recv().is_none(), "no control bits, no line");

        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        // NMT_Failure is a stub: written as handled. NMT_Join is implemented: not written.
        let failure = NmtMessage::Failure(Failure {
            error_msg: FString::new("x"),
        });
        link_with(dump.tap(Peer::Link(LINK))).on_control(failure, &mut rng);
        // The stub message is written.
        let event = rx.try_recv().unwrap();
        assert_eq!(event.record_id(), "nmt:Failure");
        assert_eq!(event.outcome, Outcome::Handled);
        assert_eq!(event.peer, Peer::Link(LINK));
        link_with(dump.tap(Peer::Link(LINK))).on_control(NmtMessage::Join(Join {}), &mut rng);
        assert!(
            rx.try_recv().is_none(),
            "an implemented record is not written"
        );
    }

    /// G-P8-11 (a): the client writes its user id into every login; one without it is refused, or the
    /// check could be left out by leaving the option out.
    #[test]
    fn a_login_without_a_user_id_is_refused() {
        let LoginStep::Resolve(credential) = step("?MyUserId=7?GuidHash=ABC") else {
            panic!("a complete login is resolved");
        };
        assert_eq!(credential.claimed.account, AccountId(7));
        assert_eq!(credential.guid_hash.as_str(), "ABC");
        for url in ["?GuidHash=ABC", "?MyUserId=x?GuidHash=ABC", "?MyUserId=7"] {
            assert!(
                matches!(
                    step(url),
                    LoginStep::Close(Some((ViolationKind::MalformedPacket, _, _)))
                ),
                "{url}"
            );
        }
    }
}
