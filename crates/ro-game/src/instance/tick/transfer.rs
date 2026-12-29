//! Apply-phase helpers of gate teleports and zone or channel transfers (R-ARCH-2).

use crate::gm::GmReply;
use crate::instance::input::InputIndex;
use crate::instance::{Instance, InstanceInput, PendingTransfer};
use crate::teleport::town::{self, TownPoint};
use crate::teleport::{RejectReason, gate};
use crate::unit::{PlayerId, UnitRef};
use crate::world::channel_change::ChannelChangeRefusal;
use crate::world::{TransferKind, TransferRefusal, TransferRequest};
use ro_protocol::TcpMessage;
use std::time::Instant;

impl Instance {
    /// The landing of a same-zone gate use that passed its checks (apply phase,
    /// [`Effect::GateTeleport`], Phase 2 Task 27): the instance's RNG draws the spot, then the
    /// gate's cost is charged (Phase 3 Task 23; a refused charge answers
    /// `Client_GateTeleportCostError` and the player stays), then the player is teleported there.
    /// The spot is drawn first, so a gate without one never costs gold (Task 23 review M-3).
    pub(super) fn gate_teleport(
        &mut self,
        unit: UnitRef,
        points: &[TownPoint],
        at: Instant,
        cost: ro_util::Gold,
    ) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        if self.died_in_this_pass(id, "gate teleport") || self.is_held_back(id, at) {
            return;
        }
        let content = std::sync::Arc::clone(&self.session.content);
        let level = self.player_level().map(str::to_owned);
        let ground = (&content.ground, level.as_deref());
        let nav = self.nav.as_ref();
        let Some(effects) = gate::landing(unit, points, ground, nav, at, &mut self.rng) else {
            // K306: no arrival point with ground under it; never a landing in the air.
            self.refuse_gate(id);
            return;
        };
        if !self.charge_gate(id, cost) {
            return;
        }
        for effect in effects {
            self.apply_effect(effect);
        }
    }

    /// s2c 0x38 [`RejectReason::GateZoneNotServed`] to player `id`: its gate has no arrival spot on
    /// the ground (K306).
    fn refuse_gate(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        tracing::debug!(
            character_id = placed.player.character.0,
            "gate refused: no arrival spot on the ground"
        );
        let msg = TcpMessage::TownTeleportReject(
            placed
                .player
                .town_teleport_reject(RejectReason::GateZoneNotServed, 0.0),
        );
        self.queue_tcp(id, msg);
    }

    /// Whether a stun or a fight keeps player `id` from its gate at `at` (apply phase; judged again for what
    /// landed earlier in this pass, [`town::held_back`]); the player is told why.
    fn is_held_back(&mut self, id: PlayerId, at: Instant) -> bool {
        let window = town::combat_window(&self.session.content);
        let refusal = self
            .players
            .get(id)
            .and_then(|placed| town::held_back(&placed.player, window, at));
        let Some(msg) = refusal else {
            return false;
        };
        tracing::debug!(
            ?id,
            "gate use of a player stunned or hit in this pass dropped"
        );
        self.queue_tcp(id, msg);
        true
    }

    /// Drops the transfer World issued for player `id` when the player died meanwhile, or was stunned and
    /// moves by its own wish (apply phase): it stays, nothing is charged and the TeleportHash expires
    /// unused. A stunned player hears why at a gate; a dropped channel change is silent, as every refused
    /// one. Whether it was dropped.
    fn drop_issued_transfer(&mut self, id: PlayerId, now: Instant) -> bool {
        let Some(placed) = self.players.get_mut(id) else {
            return false;
        };
        let player = &placed.player;
        let is_dead = player.is_dead() || player.unit.health <= 0;
        let by_gm = placed.transfer.is_some_and(|t| t.is_gm_order);
        let is_gate = placed
            .transfer
            .is_some_and(|t| t.kind == TransferKind::Zone);
        if !is_dead && (by_gm || !player.unit.is_frozen(now)) {
            return false;
        }
        tracing::info!(
            character_id = player.character.0,
            is_dead,
            "transfer issued for a player that is dead or stunned by now; not sent"
        );
        let told = (is_gate && !is_dead).then(|| town::frozen_refusal(player));
        placed.transfer = None;
        if let Some(reply) = placed.transfer_reply.take() {
            let _ = reply.send(GmReply::ChannelChangeRefused(ChannelChangeRefusal::Dead));
        }
        if let Some(msg) = told {
            self.queue_tcp(id, msg);
        }
        true
    }

    /// A zone transfer that starts (apply phase, [`Effect::StartTransfer`], Phase 2 Task 27: a gate
    /// into another zone, or a GM's move through Task 29's `ZoneTransfer` seam): the instance's RNG
    /// draws the arrival spot, the player keeps it with its pending transfer, and World is asked for
    /// the transfer. A player whose transfer is under way already keeps that one.
    pub(in crate::instance) fn start_transfer(
        &mut self,
        unit: UnitRef,
        zone: ro_util::ZoneId,
        points: &[TownPoint],
        at: Instant,
        (cost, is_gm_order): (ro_util::Gold, bool),
    ) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        // A GM's order passes the holds and a teleport punishment (Phase 8 Task 19): it is no wish of the
        // player's.
        if self.died_in_this_pass(id, "zone transfer")
            || (!is_gm_order
                && (self.is_held_back(id, at)
                    || self.is_held_in_jail(id)
                    || self.refuses_punished_teleport(id)))
        {
            return;
        }
        // The destination's level (the level its arrival points come from, K122) and its ground
        // (K306).
        let content = std::sync::Arc::clone(&self.session.content);
        let level = content
            .zones
            .default_level(zone)
            .map(|level| level.level_path.as_str());
        let Some(arrival) = gate::arrival(points, (&content.ground, level), &mut self.rng) else {
            if !is_gm_order {
                self.refuse_gate(id);
            }
            return;
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        if !is_gm_order && placed.player.room.is_some() {
            // It entered a room after the gate was judged.
            return;
        }
        if let Some(pending) = placed.transfer {
            // A second start in one tick (two GM orders, or a gate click and a GM order) passed
            // compute; the first one stands (review R2-M-2).
            tracing::info!(
                character_id = placed.player.character.0,
                zone_id = zone.0,
                pending_zone_id = pending.zone.0,
                other_zone = pending.zone != zone,
                "zone transfer start dropped: a transfer of the player is under way"
            );
            return;
        }
        placed.transfer = Some(PendingTransfer {
            zone,
            kind: TransferKind::Zone,
            arrival: Some(arrival),
            requested_at: at,
            issued: None,
            cost,
            is_gm_order,
        });
        let request = TransferRequest {
            character: placed.player.character,
            admission: placed.admission,
            zone,
            channel: None,
            kind: TransferKind::Zone,
        };
        tracing::info!(
            character_id = request.character.0,
            zone_id = zone.0,
            asked_after_ms = self.clock.now().saturating_duration_since(at).as_millis(),
            "zone transfer asked of World"
        );
        self.session.transfers.request(request);
    }

    /// World's answer to a player's zone transfer (apply phase, [`Effect::TransferAnswered`],
    /// Phase 2 Task 27). Issued: `TeleportUserSucces` goes to the player's UDP session and the
    /// player leaves after [`gate::TRANSFER_LEAVE_DELAY`] (compute), its final save at the
    /// destination. Refused: the transfer ends and the player gets s2c 0x38
    /// [`RejectReason::GateZoneNotServed`]. A player that died or was stunned since it asked stays, and
    /// nothing is charged ([`Self::drop_issued_transfer`]). An answer for an admission that is not the player's
    /// current one, or without a pending transfer, is dropped.
    ///
    /// A room order of World (Phase 7 Task 4a, `instance/room.rs`) is the answer to a transfer nobody
    /// asked for: it starts the transfer first.
    pub(super) fn transfer_answered(&mut self, input: InputIndex) {
        if !self.take_room_order(input) {
            return;
        }
        let Some(slot) = self.inputs.get_mut(input.get()) else {
            return;
        };
        if !matches!(slot, Some(InstanceInput::Transfer(_))) {
            return;
        }
        let Some(InstanceInput::Transfer(answer)) = slot.take() else {
            return;
        };
        let Some(id) = self.player_id(answer.character) else {
            tracing::debug!(
                character_id = answer.character.0,
                "transfer answer for a player that left dropped"
            );
            return;
        };
        let now = self.clock.now();
        let zone_name_packet = self.transfer_level_name(&answer);
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        // Only the pending transfer the answer is for: a late answer to a transfer given up
        // (`TRANSFER_ANSWER_TIMEOUT`) is never applied to a newer one into another zone (review
        // R1-M-3).
        let pending = placed
            .transfer
            .filter(|t| t.issued.is_none() && t.zone == answer.zone);
        if placed.admission != answer.admission || pending.is_none() {
            tracing::debug!(
                character_id = answer.character.0,
                zone_id = answer.zone.0,
                "transfer answer of another admission or without its pending transfer dropped"
            );
            return;
        }
        if answer.outcome.is_ok() && self.drop_issued_transfer(id, now) {
            return;
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        // Phase 3 Task 23: a gate's cost is charged once World issued the transfer and the client
        // can be told, so a refused or unsendable transfer costs nothing. A charge that is refused
        // (the client heard `Client_GateTeleportCostError`) ends the transfer: the player stays and
        // the TeleportHash expires unused.
        let joined = placed
            .conn
            .as_ref()
            .and_then(|conn| conn.udp.as_ref())
            .is_some_and(|udp| udp.is_joined());
        let cost = pending.map_or(ro_util::Gold(0), |t| t.cost);
        if answer.outcome.is_ok() && joined && !self.charge_gate(id, cost) {
            if let Some(placed) = self.players.get_mut(id) {
                placed.transfer = None;
                if let Some(reply) = placed.transfer_reply.take() {
                    let _ = reply.send(GmReply::TransferRefused {
                        reason: "the gate's cost is not covered",
                    });
                }
            }
            tracing::info!(
                character_id = answer.character.0,
                cost = cost.0,
                "zone transfer issued, but the gate's cost was refused; not sent"
            );
            return;
        }
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        match answer.outcome {
            Ok(issued) => {
                let session_idx = placed.conn.as_ref().map(|c| c.session_slot);
                let params = placed
                    .player
                    .teleport_success(&issued, session_idx, zone_name_packet);
                let queued = placed
                    .conn
                    .as_mut()
                    .and_then(|conn| conn.udp.as_mut())
                    .filter(|udp| udp.is_joined())
                    .map(|udp| udp.queue_teleport_success(params))
                    .is_some();
                if !queued {
                    // Without a joined UDP session the client cannot be told; it stays. The
                    // TeleportHash expires unused and frees its seat.
                    placed.transfer = None;
                    if let Some(reply) = placed.transfer_reply.take() {
                        let _ = reply.send(GmReply::TransferRefused {
                            reason: "the player has no joined UDP session",
                        });
                    }
                    tracing::warn!(
                        character_id = answer.character.0,
                        "zone transfer issued for a player without a joined UDP session; not sent"
                    );
                    return;
                }
                placed.transfer = pending.map(|t| PendingTransfer {
                    issued: Some((issued.channel, now)),
                    ..t
                });
                if let Some(reply) = placed.transfer_reply.take() {
                    let _ = reply.send(GmReply::Done);
                }
                tracing::info!(
                    character_id = answer.character.0,
                    zone_id = issued.zone.0,
                    channel = issued.channel.get(),
                    "TeleportUserSucces queued; the player leaves for the destination"
                );
            }
            Err(refusal) => {
                placed.transfer = None;
                if let Some(reply) = placed.transfer_reply.take() {
                    let _ = reply.send(match refusal {
                        TransferRefusal::ChannelChange(rule) => GmReply::ChannelChangeRefused(rule),
                        other => GmReply::TransferRefused {
                            reason: other.as_str(),
                        },
                    });
                }
                if pending.is_some_and(|t| t.kind.strict_channel()) {
                    // No refusal message of a channel change is known (registered, guessed): the
                    // client stays where it is. A retry within the cooldown is routine (review
                    // M-7): `debug`.
                    if matches!(
                        refusal,
                        TransferRefusal::ChannelChange(ChannelChangeRefusal::Cooldown { .. })
                    ) {
                        tracing::debug!(
                            character_id = answer.character.0,
                            zone_id = answer.zone.0,
                            refusal = refusal.as_str(),
                            "channel change refused by World"
                        );
                    } else {
                        tracing::info!(
                            character_id = answer.character.0,
                            zone_id = answer.zone.0,
                            refusal = refusal.as_str(),
                            "channel change refused by World"
                        );
                    }
                    return;
                }
                tracing::info!(
                    character_id = answer.character.0,
                    refusal = refusal.as_str(),
                    "zone transfer refused by World"
                );
                let msg = TcpMessage::TownTeleportReject(
                    placed
                        .player
                        .town_teleport_reject(RejectReason::GateZoneNotServed, 0.0),
                );
                self.queue_tcp(id, msg);
            }
        }
    }

    /// `ZoneNamePacket` of a transfer's destination: the package name of the destination zone's
    /// default level (as the `/select-character` answer names it).
    fn transfer_level_name(&self, answer: &crate::world::TransferAnswer) -> String {
        let Ok(issued) = &answer.outcome else {
            return String::new();
        };
        let name = self
            .content()
            .zones
            .default_level(issued.zone)
            .and_then(|level| level.level_path.rsplit('/').next());
        if name.is_none() {
            // The content gives every served zone a default level; a gap is visible (review M-11).
            tracing::warn!(
                zone_id = issued.zone.0,
                "transfer destination without a default level; ZoneNamePacket empty"
            );
        }
        name.unwrap_or_default().to_owned()
    }
}
