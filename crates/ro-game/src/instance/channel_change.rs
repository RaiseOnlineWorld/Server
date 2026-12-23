//! The channel change in the instance (Phase 2 Task 28, [`crate::world::channel_change`]).
//!
//! **Two carriers, one path.** The client's c2s 0x05/0x04 (compute, `zone::tcp_session`) and the
//! admin route `channel` ([`crate::gm::GmAction::ChangeChannel`]) both come here. The instance
//! makes the checks it can make alone, against the zone's open channels of World's last list: an
//! unknown channel or the player's own one is refused. A change that passes, for a player whose
//! transfer is not under way already, becomes [`Effect::RequestChannelChange`].
//!
//! **In combat** (Phase 3 Task 26, K121 U-8): the player's own change within
//! `ChannelChangeCombatWindowMs` (3000 ms, guessed: the town return's verified window) of the last
//! damage it took or dealt is refused like the other refusals, silently with one Low violation; no
//! refusal message is known (`docs/phase-2/guessed-values.md`). A GM's move is not a combat check's.
//!
//! **Frozen** (G-P3-23, K183; guessed, registered): the player's own change while a stun or a
//! freeze holds it is refused the same way, silently with one Low violation. A GM's move is not
//! this check's either.
//!
//! **A dead player** (final re-review N-1; guessed, registered) changes no channel and is not
//! moved: the client's own request is dropped silently with one Low violation (no refusal message
//! is known), a GM's channel change or channel move is answered [`ChannelChangeRefusal::Dead`].
//!
//! **What follows.** Apply starts the zone transfer of Task 27 into the asked channel of the
//! player's own zone, with the strict channel ([`TransferKind::strict_channel`]: never
//! fill-first) and no arrival spot (the player keeps its position). World checks the change's
//! rules again, the cooldown and the seat; its refusal is only logged (no refusal message is
//! known), its transfer is the gate's: `TeleportUserSucces` (`ZoneKanalID` 1, observed), the
//! departure with the final save on the new channel at the player's position, and the client's
//! reconnect to the new channel's endpoint with `LoginType=2`.

use super::{Instance, PendingTransfer};
use crate::effect::Effect;
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::world::channel_change::{ChannelChangeRefusal, channel_of_wire_zone, check_destination};
use crate::world::{ChannelKey, ChannelNo, TransferKind, TransferRequest};
use ro_content::MsKey;
use ro_protocol::tcp::ChannelChangeRequest;
use std::time::{Duration, Instant};

impl Instance {
    /// This instance's channel.
    fn own_channel(&self) -> ChannelKey {
        let channel = self.zone().map_or_else(
            || ChannelNo::new(self.def.channel).unwrap_or(ChannelNo::FIRST),
            |zone| zone.channel_no(),
        );
        ChannelKey::new(self.def.zone, channel)
    }

    /// Compute: the instance's checks of a change of player `id` to channel `to` (a dead player, an
    /// unknown channel, the player's own one); the effect of a change that passes, unless the
    /// player's transfer is under way already. `gm_arrival` is a GM's move with its arrival spot
    /// (fix round 1); `is_gm_order` is false for the player's own change only.
    ///
    /// A dead player is judged here, before the pass (final re-review N-1), so a GM's order is
    /// answered with [`ChannelChangeRefusal::Dead`]; the apply guard only meets a death of the same
    /// pass. The client's own request of a dead player never comes here: the dead player's
    /// dispatch drops it first (`inbound::refused_while_dead`, silently: no refusal message is
    /// known).
    ///
    /// # Errors
    /// The refusal; nothing is pushed then.
    pub(crate) fn channel_change(
        &self,
        id: PlayerId,
        to: ChannelNo,
        gm_arrival: Option<glam::Vec3>,
        is_gm_order: bool,
        out: &mut Vec<Effect>,
    ) -> Result<ChannelChangeStart, ChannelChangeRefusal> {
        if self.players.get(id).is_some_and(|p| p.player.is_dead()) {
            return Err(ChannelChangeRefusal::Dead);
        }
        let own = self.own_channel();
        let destination = match self.zone() {
            Some(zone) => check_destination(zone.open_channels(), own, to),
            None => check_destination(&[own.channel], own, to),
        }?;
        if self.players.get(id).is_some_and(|p| p.transfer_pending()) {
            return Ok(ChannelChangeStart::TransferUnderWay);
        }
        out.push(Effect::RequestChannelChange {
            player: id,
            from: own,
            to: destination,
            gm_arrival,
            is_gm_order,
        });
        Ok(ChannelChangeStart::Asked(destination))
    }

    /// Whether player `id` fought within `ChannelChangeCombatWindowMs` of `now`: the last damage it
    /// took or dealt (Phase 3 Task 26, K121 U-8).
    fn in_combat(&self, id: PlayerId, now: Instant) -> bool {
        let window = Duration::from_millis(u64::from(
            self.session
                .content
                .mechanics
                .ms(MsKey::ChannelChangeCombatWindowMs),
        ));
        self.players.get(id).is_some_and(|placed| {
            let combat = &placed.player.unit.combat;
            [combat.last_damage_taken_at, combat.last_damage_dealt_at]
                .into_iter()
                .flatten()
                .any(|at| now.saturating_duration_since(at) < window)
        })
    }

    /// Compute: the client's c2s 0x05/0x04 of player `id` (character `character`) at `now`. A
    /// refusal is one Low `UnexpectedMessage`: the client's channel list offers neither an unknown
    /// channel nor its own one, and a change while frozen (G-P3-23) or in combat (K121 U-8) is
    /// refused as silently.
    pub(crate) fn client_channel_change(
        &self,
        id: PlayerId,
        character: ro_util::CharacterId,
        request: &ChannelChangeRequest,
        now: Instant,
        out: &mut Vec<Effect>,
    ) {
        if self
            .players
            .get(id)
            .is_some_and(|placed| placed.player.unit.is_frozen(now))
        {
            tracing::info!(
                character_id = character.0,
                destination_zone = request.destination_zone,
                refusal = ChannelChangeRefusal::Frozen.as_str(),
                "channel change refused"
            );
            out.push(Effect::Violation(Violation {
                kind: ViolationKind::UnexpectedMessage,
                severity: Severity::Low,
                context: ViolationContext {
                    character: Some(character),
                    opcode: Some(ChannelChangeRequest::OPCODE),
                    detail: "channel change while stunned or frozen",
                },
            }));
            return;
        }
        if self.in_combat(id, now) {
            tracing::info!(
                character_id = character.0,
                destination_zone = request.destination_zone,
                refusal = ChannelChangeRefusal::InCombat.as_str(),
                "channel change refused"
            );
            out.push(Effect::Violation(Violation {
                kind: ViolationKind::UnexpectedMessage,
                severity: Severity::Low,
                context: ViolationContext {
                    character: Some(character),
                    opcode: Some(ChannelChangeRequest::OPCODE),
                    detail: "channel change in combat",
                },
            }));
            return;
        }
        let outcome = channel_of_wire_zone(self.def.zone, request.destination_zone)
            .ok_or(ChannelChangeRefusal::UnknownChannel)
            .and_then(|to| self.channel_change(id, to, None, false, out));
        if let Ok(ChannelChangeStart::TransferUnderWay) = outcome {
            tracing::debug!(
                character_id = character.0,
                destination_zone = request.destination_zone,
                "channel change request during the player's transfer dropped"
            );
        }
        if let Err(refusal) = outcome {
            tracing::info!(
                character_id = character.0,
                destination_zone = request.destination_zone,
                refusal = refusal.as_str(),
                "channel change refused"
            );
            out.push(Effect::Violation(Violation {
                kind: ViolationKind::UnexpectedMessage,
                severity: Severity::Low,
                context: ViolationContext {
                    character: Some(character),
                    opcode: Some(ChannelChangeRequest::OPCODE),
                    detail: "channel change to an unknown channel or the player's own one",
                },
            }));
        }
    }

    /// Apply phase: a channel change the instance accepted ([`Effect::RequestChannelChange`]):
    /// the player's transfer into channel `to` of its zone starts and World is asked for exactly
    /// that channel. The player's own change keeps its position and is World's
    /// [`TransferKind::ChannelChange`]; a GM's move arrives at `gm_arrival` and is World's
    /// [`TransferKind::GmChannelMove`] (no cooldown). A player whose transfer is under way keeps
    /// that one; a player who died earlier in this pass is not moved (final review A M-1), and a
    /// GM's order is then answered [`ChannelChangeRefusal::Dead`] (`gm_reply_on_transfer`).
    pub(super) fn request_channel_change(
        &mut self,
        id: PlayerId,
        from: ChannelKey,
        to: ChannelKey,
        (gm_arrival, is_gm_order): (Option<glam::Vec3>, bool),
    ) {
        let now = self.clock.now();
        if self.died_in_this_pass(id, "channel change") {
            return;
        }
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        if placed.transfer.is_some() {
            return;
        }
        let kind = if gm_arrival.is_some() {
            TransferKind::GmChannelMove
        } else {
            TransferKind::ChannelChange
        };
        placed.transfer = Some(PendingTransfer {
            zone: to.zone,
            kind,
            arrival: gm_arrival,
            requested_at: now,
            issued: None,
            cost: ro_util::Gold(0),
            is_gm_order,
        });
        let request = TransferRequest {
            character: placed.player.character,
            admission: placed.admission,
            zone: to.zone,
            channel: Some(to.channel),
            kind,
        };
        tracing::info!(
            character_id = request.character.0,
            zone_id = from.zone.0,
            from_channel = from.channel.get(),
            to_channel = to.channel.get(),
            gm_move = gm_arrival.is_some(),
            "channel change accepted by the instance; World asked for the transfer"
        );
        self.session.transfers.request(request);
    }
}

/// What a channel change that passed the instance's checks became.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChannelChangeStart {
    /// World is asked for the change into this channel.
    Asked(ChannelKey),
    /// The player's transfer is under way already: nothing is asked.
    TransferUnderWay,
}
