//! One zone TCP connection: its login, the forwarding of its messages to the instance, its
//! refusals and its violation and error records.

use super::login::{LoginKind, LoginParseError, parse_login};
use super::{FLOOD_LOG_INTERVAL, LOGIN_RESULT_FRAMING, Shared, login_refused, login_teleport_wait};
use crate::instance::{InstanceInput, LeaveReason, PlayerJoin};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::world::{AdmissionId, WorldError, WorldHandle};
use crate::zone::metrics::as_f64;
use ro_net_tcp::{ConnError, OutboundTcp, PeerViolation, TcpReader, TcpSender, TcpWriter};
use ro_protocol::TcpMessage;
use ro_protocol::wire_dump::{Flow, Outcome, Peer, WireDump};
use ro_util::credential::SessionKey;
use ro_util::{CharacterId, Clock};
use std::future::Future;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc;

/// A login that reached its instance.
pub(super) struct Joined {
    pub(super) character: CharacterId,
    pub(super) admission: AdmissionId,
    pub(super) instance: mpsc::Sender<InstanceInput>,
}

/// One connection's task.
pub(super) struct Connection {
    pub(super) shared: Arc<Shared>,
    pub(super) world: WorldHandle,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) wire: WireDump,
    /// The client's address: World keeps it with the admission (the chat socket's development
    /// binding, Phase 2 Task 18).
    pub(super) peer: std::net::IpAddr,
}

/// Counts the open connections while it lives.
pub(super) struct OpenConnection(pub(super) ::metrics::Gauge);

impl OpenConnection {
    pub(super) fn new(gauge: &::metrics::Gauge) -> Self {
        gauge.increment(1.0);
        Self(gauge.clone())
    }
}

impl Drop for OpenConnection {
    fn drop(&mut self) {
        self.0.decrement(1.0);
    }
}

impl Connection {
    pub(super) async fn serve(
        self,
        accept: impl Future<Output = Result<(TcpReader, TcpWriter), ConnError>>,
    ) {
        let _open = OpenConnection::new(&self.shared.metrics.connections);
        let timeout = self.shared.limits.tcp_handshake_timeout();
        let (mut reader, writer) = match tokio::time::timeout(timeout, accept).await {
            Ok(Ok(halves)) => halves,
            Ok(Err(error)) => {
                self.record_conn_error(&error, None, &mut None);
                tracing::debug!(%error, "handshake failed");
                return;
            }
            Err(_) => {
                tracing::debug!("handshake timed out");
                return;
            }
        };
        let sender = writer.sender();
        let writing = tokio::spawn(writer.run());
        if let Some(joined) = self.login(&mut reader, &sender).await {
            self.forward(&mut reader, &sender, joined).await;
        }
        // Without a queued Close the writer ends when its last sender is gone.
        drop(sender);
        drop(reader);
        match writing.await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::debug!(%error, "writer ended with an error"),
            Err(error) => tracing::debug!(%error, "writer task failed"),
        }
    }

    /// Reads and resolves the first message. `None` when the connection is refused or closed.
    pub(super) async fn login(&self, reader: &mut TcpReader, sender: &TcpSender) -> Option<Joined> {
        let timeout = self.shared.limits.tcp_handshake_timeout();
        let first = match tokio::time::timeout(timeout, reader.next()).await {
            Ok(Some(Ok(msg))) => msg,
            Ok(Some(Err(error))) => {
                // A known message without codec is not the login either; the other errors
                // carry their own violation (or none, for an I/O error).
                if matches!(error, ConnError::NoCodec { .. }) {
                    self.violation(
                        ViolationKind::UnexpectedMessage,
                        Severity::Medium,
                        None,
                        "first message is not the login",
                    );
                }
                self.record_conn_error(&error, None, &mut None);
                sender.close();
                return None;
            }
            Ok(None) => return None,
            Err(_) => {
                tracing::debug!("no login message in time");
                sender.close();
                return None;
            }
        };
        let TcpMessage::LoginRequest(request) = first else {
            self.violation(
                ViolationKind::UnexpectedMessage,
                Severity::Medium,
                None,
                "first message is not the login",
            );
            sender.close();
            return None;
        };
        let login = match parse_login(&request) {
            Ok(login) => login,
            Err(LoginParseError::Malformed(detail)) => {
                self.violation(
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    None,
                    detail,
                );
                self.refuse(sender);
                return None;
            }
            Err(LoginParseError::UnsupportedType) => {
                tracing::info!("zone tcp login of a type this server does not serve refused");
                self.refuse(sender);
                return None;
            }
        };
        let resolved = match login.kind {
            LoginKind::First { .. } => {
                self.world
                    .resolve_tcp_login_from(
                        self.shared.endpoint,
                        login.session_key,
                        login.character,
                        Some(self.peer),
                    )
                    .await
            }
            LoginKind::Teleport { teleport_hash } => {
                self.world
                    .resolve_teleport_login_from(
                        self.shared.endpoint,
                        login.session_key,
                        teleport_hash,
                        login.character,
                        Some(self.peer),
                    )
                    .await
            }
        };
        let admission = match resolved {
            Ok(admission) => admission,
            Err(WorldError::TeleportWait) => {
                tracing::info!(
                    character_id = login.character.0,
                    "zone tcp teleport login refused: Teleport Wait"
                );
                self.refuse_with(sender, login_teleport_wait());
                return None;
            }
            Err(error) => {
                // WorldError never carries a credential value (R-SEC-1).
                tracing::info!(character_id = login.character.0, %error, "zone tcp login refused");
                self.refuse(sender);
                return None;
            }
        };
        // K94 P6: the client must not log in with another account's identity. The values are
        // not logged. The account lookup ignores ASCII case (ro-db), so the name compare does too;
        // the login after a transfer carries no account name.
        let name_matches = match login.kind {
            LoginKind::First { account_name } => {
                account_name.eq_ignore_ascii_case(&admission.account_name)
            }
            LoginKind::Teleport { .. } => true,
        };
        if login.user_id != admission.account || !name_matches {
            self.violation(
                ViolationKind::UnexpectedMessage,
                Severity::High,
                Some(admission.character),
                "login user id or account name is not the session's account",
            );
            self.refuse(sender);
            // Dropping the admission reports NotLoaded to World.
            return None;
        }
        let joined = Joined {
            character: admission.character,
            admission: admission.admission,
            instance: admission.instance.tx.clone(),
        };
        let instance_id = admission.instance.id;
        let join = InstanceInput::PlayerJoin(Box::new(PlayerJoin {
            admission,
            session_key: SessionKey::new(login.session_key.to_owned()),
            tcp_out: sender.clone(),
        }));
        if joined.instance.send(join).await.is_err() {
            // The returned input, and with it the admission, is dropped here: NotLoaded.
            tracing::info!(
                instance_id = instance_id.0,
                "zone tcp login refused: the instance has ended"
            );
            self.refuse(sender);
            return None;
        }
        self.shared.metrics.accepted.increment(1);
        tracing::info!(
            character_id = joined.character.0,
            instance_id = instance_id.0,
            admission = joined.admission.get(),
            "zone tcp login handed to the instance"
        );
        Some(joined)
    }

    /// Delivers the connection's messages to the instance until it ends, then reports the leave.
    async fn forward(&self, reader: &mut TcpReader, sender: &TcpSender, joined: Joined) {
        let character = Some(joined.character);
        // Only the logged-in connection's own messages; the login itself is never logged.
        let wire = self.wire.tap(Peer::Character(joined.character.0));
        let mut last_flood_log = None;
        let mut last_login_log = None;
        while let Some(next) = reader.next().await {
            match next {
                // A second login on the same connection: dropped, it would carry a credential
                // into the instance queue.
                Ok(TcpMessage::LoginRequest(_)) => {
                    self.repeated_login(character, &mut last_login_log)
                }
                Ok(msg) => {
                    wire.tcp(Flow::In, &msg, Outcome::Received);
                    self.shared
                        .metrics
                        .outbound_depth
                        .record(as_f64(sender.queued()));
                    let input = InstanceInput::Tcp {
                        character: joined.character,
                        admission: joined.admission,
                        msg,
                    };
                    if joined.instance.send(input).await.is_err() {
                        tracing::debug!("instance has ended; closing the connection");
                        break;
                    }
                }
                Err(error) => {
                    // G-Q-63: the plaintext of a frame that did not decode; the tap copies it
                    // only while the wire log is on.
                    if let Some(payload) = reader.refused_payload() {
                        wire.tcp_refused(payload);
                    }
                    self.record_conn_error(&error, character, &mut last_flood_log);
                    if error.is_fatal() {
                        break;
                    }
                }
            }
        }
        sender.close();
        let leave = InstanceInput::PlayerLeave {
            character: joined.character,
            admission: joined.admission,
            reason: LeaveReason::Disconnected,
        };
        // A closed queue means the instance has ended; its shutdown handles the player.
        let _ = joined.instance.send(leave).await;
        tracing::info!(
            character_id = joined.character.0,
            admission = joined.admission.get(),
            "zone tcp connection closed"
        );
    }

    /// Answers s2c 0x01 refused, then closes once it is written.
    fn refuse(&self, sender: &TcpSender) {
        self.refuse_with(sender, login_refused());
    }

    /// Answers `refusal` (an s2c 0x01 refused), then closes once it is written.
    fn refuse_with(&self, sender: &TcpSender, refusal: TcpMessage) {
        self.shared.metrics.refused.increment(1);
        let queued = sender
            .try_send(OutboundTcp::Message {
                msg: refusal,
                framing: LOGIN_RESULT_FRAMING,
            })
            .and_then(|()| sender.try_send(OutboundTcp::Close));
        if queued.is_err() {
            sender.close();
        }
    }

    /// A second login on the same connection: counted always, logged at most once per
    /// [`FLOOD_LOG_INTERVAL`] like FloodRate.
    fn repeated_login(&self, character: Option<CharacterId>, last_log: &mut Option<Instant>) {
        let violation = Violation {
            kind: ViolationKind::UnexpectedMessage,
            severity: Severity::Medium,
            context: ViolationContext {
                character,
                opcode: None,
                detail: "login message after the login",
            },
        };
        let now = self.clock.now();
        if last_log.is_some_and(|last| now.saturating_duration_since(last) < FLOOD_LOG_INTERVAL) {
            violation.count(&self.shared.violations);
        } else {
            *last_log = Some(now);
            violation.record(&self.shared.violations);
        }
    }

    pub(super) fn violation(
        &self,
        kind: ViolationKind,
        severity: Severity,
        character: Option<CharacterId>,
        detail: &'static str,
    ) {
        Violation {
            kind,
            severity,
            context: ViolationContext {
                character,
                opcode: None,
                detail,
            },
        }
        .record(&self.shared.violations);
    }

    /// Counts a refused frame and records the violation it stands for. FloodRate is logged at
    /// most once per [`FLOOD_LOG_INTERVAL`] per connection (`last_flood_log`).
    fn record_conn_error(
        &self,
        error: &ConnError,
        character: Option<CharacterId>,
        last_flood_log: &mut Option<Instant>,
    ) {
        let metrics = &self.shared.metrics;
        match error {
            ConnError::RateLimited => metrics.rate_limited.increment(1),
            ConnError::UnknownOpcode { .. } => metrics.unknown_opcode.increment(1),
            ConnError::NoCodec { .. } => metrics.no_codec.increment(1),
            _ => {}
        }
        let Some(peer) = error.violation() else {
            return;
        };
        let (kind, severity) = match peer {
            PeerViolation::MalformedPacket => (ViolationKind::MalformedPacket, Severity::Medium),
            // K91 (3): most likely our catalog gap, not a modified client.
            PeerViolation::UnknownOpcode => (ViolationKind::UnknownOpcode, Severity::Low),
            PeerViolation::FloodRate => (ViolationKind::FloodRate, Severity::Medium),
            PeerViolation::UnexpectedMessage => {
                (ViolationKind::UnexpectedMessage, Severity::Medium)
            }
        };
        let opcode = match error {
            ConnError::UnknownOpcode { opcode, .. } | ConnError::NoCodec { opcode, .. } => {
                Some(*opcode)
            }
            ConnError::Malformed { opcode, .. }
            | ConnError::HandshakeExpected { opcode }
            | ConnError::UnexpectedPlain { opcode } => *opcode,
            _ => None,
        };
        let violation = Violation {
            kind,
            severity,
            context: ViolationContext {
                character,
                opcode,
                detail: "refused c2s frame",
            },
        };
        if kind == ViolationKind::FloodRate {
            let now = self.clock.now();
            let recent = last_flood_log
                .is_some_and(|last| now.saturating_duration_since(last) < FLOOD_LOG_INTERVAL);
            if recent {
                violation.count(&self.shared.violations);
                return;
            }
            *last_flood_log = Some(now);
        }
        violation.record(&self.shared.violations);
    }
}
