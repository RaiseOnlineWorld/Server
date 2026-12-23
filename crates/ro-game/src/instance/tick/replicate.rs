//! Replicate phase of the tick (module `tick`): the outboxes and the UDP sessions are written with
//! `try_send` only (R-ARCH-1).

use crate::instance::Instance;
use crate::zone::tcp_session::{self};
use crate::zone::udp_join::UdpSession;
use ro_net_tcp::{OutboundTcp, TcpSender};
use ro_protocol::TcpMessage;
use ro_protocol::wire_dump::{Flow, Outcome, Peer, WireDump};
use ro_util::CharacterId;
use std::time::Instant;

impl Instance {
    /// Replicate phase: writes each connection's queued messages to its outbound queue with
    /// `try_send`, in order. A full queue closes that connection (`ro-net-tcp`, spec 10); its
    /// reader then reports the leave. Then the world's changes are folded once and every UDP
    /// session writes its join, replies and property updates (`zone::udp_join`); a session whose
    /// bunch cannot be written is closed.
    pub(super) fn replicate(&mut self, now: Instant) {
        let wire = &self.session.wire;
        for player in self.players.values_mut() {
            let character = player.player.character;
            if let Some(conn) = player.conn.as_mut() {
                write_outbox(character, &conn.tcp, &mut conn.outbox, wire);
            }
        }
        for mut closing in self.closing.drain(..) {
            write_outbox(closing.character, &closing.tcp, &mut closing.outbox, wire);
            // What is queued is written first; a full queue closes the connection at once.
            if closing.close && closing.tcp.try_send(OutboundTcp::Close).is_err() {
                closing.tcp.close();
            }
        }
        self.replicate_udp(now);
    }

    fn replicate_udp(&mut self, now: Instant) {
        let Some(zone) = self.zone.as_deref_mut() else {
            return;
        };
        zone.fold();
        let zone: &crate::zone::world_actors::ZoneNet = zone;
        let unix_millis = self.clock.unix_millis();
        let mut closed: Vec<UdpSession> = Vec::new();
        for record in self.players.values_mut() {
            let character = record.player.character;
            let Some(conn) = record.conn.as_mut() else {
                continue;
            };
            let Some(session) = conn.udp.as_mut() else {
                continue;
            };
            if let Err(error) = session.replicate(&record.player, zone, now, unix_millis) {
                if error.is_overflow() {
                    // The client is too far behind with its acknowledgements; the engine closes such a
                    // connection too. Other players fill the buffer as well: no violation.
                    self.metrics.record_udp_overflow();
                    tracing::info!(character_id = character.0, %error, "udp session closed: the client is too far behind");
                } else {
                    tracing::error!(character_id = character.0, %error, "udp session closed while writing");
                }
                if let Some(session) = conn.udp.take() {
                    closed.push(*session);
                }
            }
        }
        for session in closed {
            self.end_session(&session, true);
        }
    }
}

/// Writes the queued messages of one connection to its outbound queue with `try_send`, in order,
/// and empties the outbox. The rest is dropped once the connection does not take a message. A
/// message whose matrix record is not `implemented` goes to the development wire log too
/// (Task 41; nothing when it is off).
fn write_outbox(
    character: CharacterId,
    tcp: &TcpSender,
    outbox: &mut Vec<TcpMessage>,
    wire: &WireDump,
) {
    let tap = wire.is_on().then(|| wire.tap(Peer::Character(character.0)));
    for msg in outbox.drain(..) {
        // The wire log line is written once the outcome is known (a copy only while it logs).
        let logged = tap
            .as_ref()
            .filter(|t| t.wants_tcp(&msg))
            .map(|t| (t, msg.clone()));
        let Some(framing) = tcp_session::framing(&msg) else {
            tracing::error!(
                character_id = character.0,
                "tcp message without a frame kind not sent"
            );
            if let Some((tap, copy)) = &logged {
                tap.tcp(Flow::Out, copy, Outcome::Dropped);
            }
            continue;
        };
        let sent = tcp.try_send(OutboundTcp::Message { msg, framing });
        if let Some((tap, copy)) = &logged {
            let outcome = if sent.is_ok() {
                Outcome::Sent
            } else {
                Outcome::Dropped
            };
            tap.tcp(Flow::Out, copy, outcome);
        }
        if let Err(error) = sent {
            tracing::debug!(character_id = character.0, %error, "connection not writable");
            break;
        }
    }
}
