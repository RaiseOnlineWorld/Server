//! The inbound side of the UDP session: datagrams, control messages, the join start and actor
//! bunches.

use super::{
    ActorKey, ClientRefs, GS_CLASS, PAWN_CLASS, PC_CLASS, PS_CLASS, PlayerActors, Received, Reply,
    SessionError, Stage, UdpSession, clamp_net_speed, take_bits, violation,
};
use crate::instance::InboundRpc;
use crate::player::{Player, PlayerActorIds, PlayerReplicated};
use crate::unit::PlayerId;
use crate::violation::{Severity, ViolationKind};
use crate::zone::world_actors::{ZoneNet, archetype, class_object, fact_class};
use ro_net_ue::netguid::NetworkChecksum;
use ro_net_ue::replication::{ChangeVersions, ContentObject, read_content_block_header};
use ro_net_ue::{Bits, ChannelIndex, ConnError, Incoming};
use ro_protocol::enums::EGmModeType;
use ro_protocol::facts;
use ro_protocol::nmt::NmtMessage;
use ro_protocol::refusal::{control_name, refused_control};
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp;
use ro_protocol::wire_dump::{Flow, Outcome};
use std::time::Instant;

/// Actors the server opened and a client could not build, by class, once for each connection: an error of
/// ours, and the player misses that actor.
const ACTOR_FAILURES: &str = "ro_actor_channel_failures_total";

impl UdpSession {
    /// Apply phase: reads one datagram of the client and acts on it.
    ///
    /// # Errors
    /// [`SessionError`] when the connection must close.
    pub fn on_datagram(
        &mut self,
        datagram: &[u8],
        now: Instant,
        player: &Player,
        zone: &mut ZoneNet,
    ) -> Result<Received, SessionError> {
        let mut received = Received::default();
        let incoming = match self.conn.on_datagram(datagram, now) {
            Ok(incoming) => incoming,
            Err(error) => {
                // A control message that did not decode goes to the wire log before the link
                // closes (G-Q-64).
                if let ConnError::ControlDecode { message, .. } = &error {
                    let bits = message.bits();
                    self.wire.nmt_refused(bits.len(), bits.as_bytes());
                }
                return Err(error.into());
            }
        };
        for item in incoming {
            match item {
                Incoming::Delivered(packet) => {
                    self.package_map.on_delivered(packet);
                    for channel in self.channels.values_mut() {
                        channel.shadow.on_delivered(packet);
                    }
                }
                Incoming::Lost(packet) => {
                    self.package_map.on_lost(packet);
                    for channel in self.channels.values_mut() {
                        channel.shadow.on_lost(packet);
                    }
                }
                Incoming::Control(msg) => self.on_control(msg, player, zone, &mut received)?,
                Incoming::ActorBunch { channel, bunch } => {
                    self.on_actor_bunch(channel, &bunch.data, zone, now, &mut received);
                }
                Incoming::ChannelClosed(channel) if channel == ChannelIndex::CONTROL => {
                    return Err(SessionError::ClosedByClient);
                }
                Incoming::ChannelClosed(channel) => self.on_client_close(channel),
            }
        }
        if self.conn.is_closed() {
            return Err(SessionError::ClosedByClient);
        }
        if received.enter_game_authorized
            && let Some(actors) = self.actors.as_mut()
            && actors.social.is_none()
        {
            actors.social = Some(zone.cache.assign_dynamic_subobject(
                actors.ids.controller,
                facts::UDP_PC_SOCIAL_COMPONENT_NAME,
                NetworkChecksum::Class(&udp::SOCIAL_SYSTEM_COMPONENT_C),
            )?);
        }
        if received
            .rpcs
            .iter()
            .any(|rpc| matches!(rpc, InboundRpc::Helper(_)))
            && let Some(actors) = self.actors.as_mut()
            && actors.helper.is_none()
        {
            actors.helper = Some(zone.cache.assign_dynamic_subobject(
                actors.ids.controller,
                facts::UDP_PC_HELPER_COMPONENT_NAME,
                NetworkChecksum::Class(&udp::CHARACTER_HELPER_COMPONENT_C),
            )?);
        }
        Ok(received)
    }

    /// The client closed an actor channel: the connection freed its index, so the session forgets
    /// the channel (nothing more is written to it, and a later open that gets the index belongs to
    /// another actor only). A shown subject is not opened again until it disappears and appears anew.
    fn on_client_close(&mut self, channel: ChannelIndex) {
        let Some(key) = self
            .channels
            .iter()
            .find(|(_, c)| c.channel == channel)
            .map(|(key, _)| *key)
        else {
            tracing::debug!(
                character_id = self.character.0,
                channel = channel.get(),
                "client closed an actor channel without actor"
            );
            return;
        };
        self.channels.remove(&key);
        self.to_close.retain(|(k, _)| *k != key);
        if let Some(subject) = key.subject() {
            self.shown.retain(|s| *s != subject);
        }
        tracing::debug!(
            character_id = self.character.0,
            channel = channel.get(),
            actor = ?key,
            "client closed an actor channel; the session forgets it"
        );
    }

    fn on_control(
        &mut self,
        msg: NmtMessage,
        player: &Player,
        zone: &mut ZoneNet,
        received: &mut Received,
    ) -> Result<(), SessionError> {
        // The third dispatch point of the decided refusals (Phase 8 Task 14).
        let refusal = refused_control(&msg);
        let outcome = match msg {
            NmtMessage::Netspeed(_)
            | NmtMessage::Join(_)
            | NmtMessage::ActorChannelFailure(_)
            | NmtMessage::Abort(_)
            | NmtMessage::Failure(_)
            | NmtMessage::SecurityViolation(_)
            | NmtMessage::CloseReason(_) => Outcome::Handled,
            _ if refusal.is_some() => Outcome::Refused,
            _ => Outcome::NotServed,
        };
        self.wire.nmt(Flow::In, &msg, outcome);
        if let Some(refusal) = refusal {
            received.refusals.push(refusal);
            return Ok(());
        }
        match (self.stage, msg) {
            (_, NmtMessage::Netspeed(netspeed)) => {
                self.net_speed = clamp_net_speed(netspeed.rate);
            }
            (Stage::Welcomed, NmtMessage::Join(_)) => self.begin_join(player, zone)?,
            (_, NmtMessage::Join(_)) => received.violations.push(violation(
                self.character,
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "NMT_Join after the join",
            )),
            (_, NmtMessage::ActorChannelFailure(failure)) => {
                self.on_actor_failure(failure.channel_index)?;
            }
            // The link ends; the player leaves with its final save unless a new link comes in time
            // (`endpoint_udp/links.rs`).
            (
                _,
                msg @ (NmtMessage::Abort(_)
                | NmtMessage::Failure(_)
                | NmtMessage::SecurityViolation(_)),
            ) => return Err(SessionError::GivenUp(control_name(&msg))),
            // The engine sends it right before it closes the control channel, which ends the link. Its
            // text is the client's own and stays out of the log.
            (_, NmtMessage::CloseReason(_)) => tracing::debug!(
                character_id = self.character.0,
                "the client says why it closes"
            ),
            (_, other) => tracing::debug!(
                character_id = self.character.0,
                message = control_name(&other),
                "control message ignored after the login"
            ),
        }
        Ok(())
    }

    /// The client could not build the actor of `index` (`UControlChannel::ReceivedBunch`): without its
    /// controller the connection is broken; any other actor is missing on its screen.
    fn on_actor_failure(&mut self, index: i32) -> Result<(), SessionError> {
        let failed = self
            .channels
            .iter()
            .find(|(_, c)| i64::from(c.channel.get()) == i64::from(index))
            .map(|(key, c)| (*key, c.class.name));
        let Some((key, class)) = failed else {
            tracing::debug!(
                character_id = self.character.0,
                channel = index,
                "client names a failed channel without an actor"
            );
            return Ok(());
        };
        // Once for each class, so a client cannot fill the log or the counter.
        if !self.failed_classes.contains(&class) {
            self.failed_classes.push(class);
            metrics::counter!(ACTOR_FAILURES, "class" => class).increment(1);
            tracing::error!(
                character_id = self.character.0,
                class,
                actor = key.kind(),
                "a client could not build an actor of the server: it is missing on its screen"
            );
        }
        if key == ActorKey::Controller {
            return Err(SessionError::GivenUp("ActorChannelFailure"));
        }
        Ok(())
    }

    /// NMT_Join: assigns the NetGUIDs of the player's actors and of the classes the join exports,
    /// in the order of the official server's first use, and projects the player (apply phase).
    fn begin_join(&mut self, player: &Player, zone: &mut ZoneNet) -> Result<(), SessionError> {
        let cache = &mut zone.cache;
        let controller = cache.assign_dynamic()?;
        let state = cache.assign_dynamic()?;
        let pawn_guid = cache.assign_dynamic()?;
        let pc_archetype = cache.assign_static(&archetype(PC_CLASS)?)?;
        let hud = cache.assign_static(&class_object(fact_class(facts::UDP_JOIN_HUD_CLASS)?)?)?;
        let ps_archetype = cache.assign_static(&archetype(PS_CLASS)?)?;
        let pawn_archetype = cache.assign_static(&archetype(PAWN_CLASS)?)?;
        let gs_archetype = cache.assign_static(&archetype(GS_CLASS)?)?;
        let ids = PlayerActorIds {
            controller,
            pawn: pawn_guid,
            state,
        };
        let mut actors = PlayerActors {
            ids,
            rep: PlayerReplicated::default(),
            controller: ChangeVersions::new(PC_CLASS),
            pawn: ChangeVersions::new(PAWN_CLASS),
            state: ChangeVersions::new(PS_CLASS),
            hud,
            social: None,
            helper: None,
            archetypes: [pc_archetype, ps_archetype, pawn_archetype, gs_archetype],
        };
        player.replicate_into(&ids, &mut actors.rep);
        self.actors = Some(actors);
        self.stage = Stage::Joining;
        Ok(())
    }

    /// Apply phase: projects the player into its actors (R-ARCH-4).
    pub fn project(&mut self, player: &Player) {
        if let Some(actors) = &mut self.actors {
            player.replicate_into(&actors.ids, &mut actors.rep);
        }
    }

    /// The actor of `channel` and its class, if the connection has it open.
    fn actor_of_channel(&self, channel: ChannelIndex) -> Option<(ActorKey, &'static ClassInfo)> {
        self.channels
            .iter()
            .find(|(_, c)| c.channel == channel)
            .map(|(key, c)| (*key, c.class))
    }

    fn on_actor_bunch(
        &mut self,
        channel: ChannelIndex,
        data: &Bits,
        zone: &ZoneNet,
        now: Instant,
        received: &mut Received,
    ) {
        let Some((actor, class)) = self.actor_of_channel(channel) else {
            tracing::debug!(
                character_id = self.character.0,
                channel = channel.get(),
                "client bunch on a channel without actor"
            );
            return;
        };
        let mut r = data.reader();
        while r.remaining() > 0 {
            let header = match read_content_block_header(&mut r, false, &mut ClientRefs) {
                Ok(header) => header,
                Err(error) => {
                    tracing::debug!(%error, "client content block header refused");
                    received.violations.push(violation(
                        self.character,
                        ViolationKind::MalformedPacket,
                        Severity::Medium,
                        "client content block header",
                    ));
                    return;
                }
            };
            let payload = match take_bits(&mut r, header.payload_bits) {
                Ok(payload) => payload,
                Err(_) => {
                    received.violations.push(violation(
                        self.character,
                        ViolationKind::MalformedPacket,
                        Severity::Medium,
                        "client content block beyond its bunch",
                    ));
                    return;
                }
            };
            if header.has_rep_layout {
                received.violations.push(violation(
                    self.character,
                    ViolationKind::UnexpectedMessage,
                    Severity::Medium,
                    "client sent replicated properties",
                ));
                continue;
            }
            if header.object != ContentObject::Actor {
                // A sub-object the server does not replicate (SocialSystemComponent_C): the GM
                // panel's calls are served (Phase 2 Task 29), the others are not. The wire log
                // reads their fields (Task 41).
                self.on_sub_object(actor, &header.object, &payload, now, received);
                continue;
            }
            self.on_fields((actor, class), &payload, zone, now, received);
        }
    }

    /// Apply phase (Phase 2 Task 29): queues `MulticatNewGmMode` with `mode` on the pawn channel of
    /// `subject` (another player whose pawn this connection has open) or, for `None`, on the
    /// connection's own pawn. Nothing when that channel is not open.
    pub(crate) fn queue_gm_mode(&mut self, subject: Option<PlayerId>, mode: EGmModeType) {
        let open = match subject {
            None => self.actors.is_some(),
            Some(id) => self.channels.contains_key(&ActorKey::Remote(id)),
        };
        if open {
            self.replies.push(Reply::GmMode(subject, mode));
        }
    }
}
