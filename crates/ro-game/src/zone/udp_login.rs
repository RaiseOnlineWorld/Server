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
//!    endpoint resolves with World. The other options are parsed and ignored (K85, G-P1-09); the
//!    challenge response is not checked (the engine's default login does not check it either).
//!
//! The welcome (NMT_Welcome) and everything after it is the instance's (Task 33).

use super::options::UrlOptions;
use super::str_eq;
use crate::violation::{Severity, ViolationKind};
use rand::CryptoRng;
use ro_net_ue::{ConnError, Incoming, UeConnection};
use ro_protocol::FString;
use ro_protocol::facts;
use ro_protocol::nmt::{Challenge, Hello, Login, NmtMessage, Upgrade};
use ro_protocol::packet::{NETWORK_FEATURES, NETWORK_VERSION};
use ro_util::credential::GuidHash;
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

/// What the endpoint does after a datagram of a link in its login.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum LoginStep {
    /// Nothing more.
    Continue,
    /// Resolve this GuidHash with World. A credential: its `Debug` is redacted (R-SEC-1).
    Resolve(GuidHash),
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
}

impl LoginLink {
    pub(super) fn new(conn: Box<UeConnection>, now: Instant) -> Self {
        Self {
            conn,
            stage: LoginStage::AwaitingHello,
            since: now,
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
            Err(error) => return refused_datagram(&error),
        };
        let mut step = LoginStep::Continue;
        for item in incoming {
            // Bunches of other channels before the welcome are not ours to handle.
            let Incoming::Control(msg) = item else {
                continue;
            };
            step = self.on_control(msg, rng);
            if matches!(step, LoginStep::Close(_)) {
                break;
            }
        }
        step
    }

    fn on_control(&mut self, msg: NmtMessage, rng: &mut dyn CryptoRng) -> LoginStep {
        // The message itself is never logged: an NMT_Login carries the GuidHash.
        match (self.stage, msg) {
            (LoginStage::AwaitingHello, NmtMessage::Hello(hello)) => self.on_hello(&hello, rng),
            (LoginStage::AwaitingLogin, NmtMessage::Login(login)) => self.on_login(&login),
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
            tracing::info!(
                client_version = hello.local_network_version,
                client_features = hello.net_features,
                "client of another network version; sending NMT_Upgrade"
            );
            let upgrade = NmtMessage::Upgrade(Upgrade {
                remote_network_version: NETWORK_VERSION,
                net_features: NETWORK_FEATURES,
            });
            if let Err(error) = self.conn.send_control(&upgrade) {
                tracing::debug!(%error, "NMT_Upgrade not sent");
            }
            return LoginStep::Close(None);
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
        // K85 (G-P1-09): the other options are ignored; only their names are logged.
        for name in options
            .names()
            .filter(|name| *name != facts::UDP_TOKEN_LOGIN_OPTION)
        {
            tracing::debug!(option = name, "login URL option ignored");
        }
        self.stage = LoginStage::Resolving;
        LoginStep::Resolve(GuidHash::new(guid_hash.to_owned()))
    }
}

/// The step for a datagram the connection refused: every [`ConnError`] closes a UE connection
/// (the engine's `ENetCloseResult`); the client broke the protocol (R-SEC-3). The error itself is
/// logged at debug only: it never carries a credential.
fn refused_datagram(error: &ConnError) -> LoginStep {
    tracing::debug!(%error, "datagram refused during the login");
    LoginStep::Close(Some((
        ViolationKind::MalformedPacket,
        Severity::Medium,
        "datagram refused by the connection",
    )))
}

/// A challenge text: a random `u32` as 8 uppercase hex digits (`udp.nmt.challenge_format`). The
/// engine uses the CPU cycle counter; the value only has to differ between connections.
fn challenge_text(rng: &mut dyn CryptoRng) -> String {
    let mut text = String::with_capacity(8);
    // Writing into a String cannot fail.
    let _ = write!(text, "{:08X}", rng.next_u32());
    text
}
