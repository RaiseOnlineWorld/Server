//! One zone TCP connection: its login, the forwarding of its messages to the instance, its
//! refusals and its violation and error records.

use super::login::{LoginKind, LoginParseError, parse_login};
use super::{LOGIN_RESULT_FRAMING, Shared, login_refused, login_teleport_wait};
use crate::instance::{InstanceInput, LeaveReason, PlayerJoin, refused_violation};
use crate::refusal_log::RefusalLog;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::violation_log::ViolationLog;
use crate::world::{AdmissionId, ClaimedIdentity, WorldError, WorldHandle};
use crate::zone::metrics::as_f64;
use crate::zone::violation_report::ViolationReports;
use ro_net_tcp::{ConnError, OutboundTcp, PeerViolation, TcpReader, TcpSender, TcpWriter};
use ro_protocol::TcpMessage;
use ro_protocol::refusal::{Refusal, refused_message, refused_tcp};
use ro_protocol::wire_dump::{Flow, Outcome, Peer, WireDump};
use ro_util::credential::SessionKey;
use ro_util::{CharacterId, Clock};
use std::future::Future;
use std::sync::{Arc, PoisonError};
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
                let _ = self.record_conn_error(&error, None, None);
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
                let _ = self.record_conn_error(&error, None, None);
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
                if let Some(repeats) = self.line("type") {
                    tracing::info!(
                        repeats,
                        "zone tcp login of a type this server does not serve refused"
                    );
                }
                self.refuse(sender);
                return None;
            }
        };
        // K94 P6: the client must not log in with another account's identity. World compares it before
        // it uses the credential up (G-P8-15 (b)). The values are not logged; the login after a
        // transfer and the duplicate-kick login carry no account name.
        let claimed = |account_name: Option<&str>| ClaimedIdentity {
            account: login.user_id,
            account_name: account_name.map(str::to_owned),
        };
        let resolved = match login.kind {
            LoginKind::First { account_name } => {
                self.world
                    .resolve_tcp_login_as(
                        self.shared.endpoint,
                        login.session_key,
                        login.character,
                        claimed(Some(account_name)),
                        Some(self.peer),
                    )
                    .await
            }
            LoginKind::Kick => {
                // K368 (1): authenticated as type 1; a character of the account in the game is kicked
                // before the admission.
                self.world
                    .resolve_kick_login_as(
                        self.shared.endpoint,
                        login.session_key,
                        login.character,
                        claimed(None),
                        Some(self.peer),
                    )
                    .await
            }
            LoginKind::Teleport { teleport_hash } => {
                self.world
                    .resolve_teleport_login_as(
                        self.shared.endpoint,
                        login.session_key,
                        teleport_hash,
                        login.character,
                        claimed(None),
                        Some(self.peer),
                    )
                    .await
            }
        };
        let admission = match resolved {
            Ok(admission) => admission,
            Err(WorldError::TeleportWait) => {
                if let Some(repeats) = self.line("teleport wait") {
                    tracing::info!(
                        character_id = login.character.0,
                        repeats,
                        "zone tcp teleport login refused: Teleport Wait"
                    );
                }
                self.refuse_with(sender, login_teleport_wait());
                return None;
            }
            Err(WorldError::IdentityMismatch) => {
                self.violation(
                    ViolationKind::UnexpectedMessage,
                    Severity::High,
                    Some(login.character),
                    "login user id or account name is not the session's account",
                );
                self.refuse(sender);
                return None;
            }
            Err(error) => {
                // WorldError never carries a credential value (R-SEC-1).
                if let Some(repeats) = self.line("login") {
                    tracing::info!(character_id = login.character.0, %error, repeats, "zone tcp login refused");
                }
                self.refuse(sender);
                return None;
            }
        };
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
        let mut violations = ViolationLog::default();
        let mut refusals = RefusalLog::default();
        // What the login brought: without it nothing can be reported.
        let who = (joined.character, joined.admission);
        let mut reports = ViolationReports::default();
        while let Some(next) = reader.next().await {
            match next {
                // A second login on the same connection: dropped, it would carry a credential
                // into the instance queue.
                Ok(TcpMessage::LoginRequest(_)) => {
                    self.repeated_login(character, &mut violations);
                }
                Ok(msg) => {
                    // The dispatch point of zone TCP: a decided refusal (Phase 8 Task 2) is counted
                    // here, and one without an answer never reaches the instance's queue.
                    if let Some(refusal) = refused_message(&msg) {
                        self.record_refusal(&mut refusals, refusal, joined.character);
                        if let Some(violation) = refused_violation(refusal, joined.character) {
                            let now = self.clock.now();
                            reports.send(&joined.instance, who, &violation, now);
                        }
                        if refusal.is_silent() {
                            wire.tcp(Flow::In, &msg, Outcome::Refused);
                            continue;
                        }
                    }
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
                    if let ConnError::NoCodec { opcode, sub } = &error
                        && let Some(refusal) = refused_tcp(*opcode, *sub)
                    {
                        self.record_refusal(&mut refusals, refusal, joined.character);
                        if let Some(violation) = refused_violation(refusal, joined.character) {
                            let now = self.clock.now();
                            reports.send(&joined.instance, who, &violation, now);
                        }
                    }
                    if let Some(violation) =
                        self.record_conn_error(&error, character, Some(&mut violations))
                    {
                        reports.send(&joined.instance, who, &violation, self.clock.now());
                    }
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

    /// Counts a request the server refuses on purpose and logs what is due.
    fn record_refusal(
        &self,
        log: &mut RefusalLog,
        refusal: &'static Refusal,
        character: CharacterId,
    ) {
        log.record(
            refusal,
            character,
            self.clock.now(),
            &self.shared.violations,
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

    /// A second login on the same connection.
    fn repeated_login(&self, character: Option<CharacterId>, log: &mut ViolationLog) {
        let violation = Violation {
            kind: ViolationKind::UnexpectedMessage,
            severity: Severity::Medium,
            context: ViolationContext {
                character,
                opcode: None,
                detail: "login message after the login",
            },
        };
        log.record(&violation, self.clock.now(), &self.shared.violations);
    }

    /// The refusals for `reason` since the endpoint's last line about it, when a new one is due.
    fn line(&self, reason: &'static str) -> Option<u64> {
        self.shared.lines.due(reason, self.clock.now())
    }

    /// Records a violation of a connection that has not logged in.
    fn record_stranger(&self, violation: &Violation) {
        let now = self.clock.now();
        self.shared
            .strangers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .record(violation, now, &self.shared.violations);
    }

    /// A violation of the login itself.
    pub(super) fn violation(
        &self,
        kind: ViolationKind,
        severity: Severity,
        character: Option<CharacterId>,
        detail: &'static str,
    ) {
        self.record_stranger(&Violation {
            kind,
            severity,
            context: ViolationContext {
                character,
                opcode: None,
                detail,
            },
        });
    }

    /// Counts a refused frame and records the violation it stands for, in the connection's own log
    /// once it has logged in; gives the violation.
    fn record_conn_error(
        &self,
        error: &ConnError,
        character: Option<CharacterId>,
        log: Option<&mut ViolationLog>,
    ) -> Option<Violation> {
        let metrics = &self.shared.metrics;
        match error {
            ConnError::RateLimited => metrics.rate_limited.increment(1),
            ConnError::UnknownOpcode { .. } => metrics.unknown_opcode.increment(1),
            ConnError::NoCodec { .. } => metrics.no_codec.increment(1),
            _ => {}
        }
        let peer = error.violation()?;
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
        match log {
            Some(log) => log.record(&violation, self.clock.now(), &self.shared.violations),
            None => self.record_stranger(&violation),
        }
        Some(violation)
    }
}
