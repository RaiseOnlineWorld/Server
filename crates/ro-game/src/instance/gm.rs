//! GM commands in the instance (Phase 2 Task 29, [`crate::gm`]): the orders World sends
//! (`InstanceInput::Gm`, compute phase) and the GM panel's calls the instance's own players send
//! (apply phase, from their UDP datagrams). The Phase 3 orders and calls (Task 32) are
//! `gm_orders`'.

use super::InputIndex;
use super::{Instance, InstanceInput, LeaveReason};
use crate::effect::Effect;
use crate::gm::{GmAction, GmCall, GmReply, is_full_gm};
use crate::movement::Placement;
use crate::teleport::town::TownPoint;
use crate::teleport::{TeleportKind, teleport_within_zone};
use crate::unit::{PlayerId, UnitRef};
use crate::world::channel_change::ChannelChangeRefusal;
use crate::zone::udp_join::KickNotice;
use glam::Vec3;
use ro_util::ZoneId;
use std::time::Instant;

/// Why a GM's zone transfer or placement of a dead player is refused (final re-review N-1 and its
/// follow-up; guessed, registered: a dead player is not moved). The admin API's caller reads it.
const DEAD_CHARACTER: &str = "the character is dead";
/// Why a GM's move to a position without ground is refused (K306: a level with ground data has no
/// layer under it, so the player would stand in the air). The admin API's caller reads it.
const NO_GROUND: &str = "no ground at the position";

impl Instance {
    /// Compute phase: the effects of a World [`crate::gm::GmOrder`] and its answer.
    pub(super) fn compute_gm(
        &self,
        input: InputIndex,
        action: &GmAction,
        now: Instant,
        out: &mut Vec<Effect>,
    ) {
        let reply = match action {
            GmAction::Place {
                character,
                position,
            } => match self.player_id(*character) {
                None => GmReply::NotHere,
                Some(id) => match self.place(Some(input), id, *position, now, out) {
                    Some(reply) => reply,
                    // Answered once the placement applied (K177).
                    None => return,
                },
            },
            GmAction::Transfer {
                character,
                zone,
                position,
            } => match self.player_id(*character) {
                None => GmReply::NotHere,
                Some(id) => match self.gm_transfer(input, id, *zone, *position, now, out) {
                    Some(reply) => reply,
                    // Answered once its start applied (final re-review N-1).
                    None => return,
                },
            },
            GmAction::Locate { character } => match self
                .player_id(*character)
                .and_then(|id| self.players.get(id))
            {
                None => GmReply::NotHere,
                Some(placed) => GmReply::Located {
                    zone: placed.player.zone,
                    position: placed.player.unit.position,
                },
            },
            GmAction::Notice { text, top, banner } => GmReply::NoticeSent {
                players: self.notice(text, *top, *banner, out),
            },
            GmAction::Disconnect { character } => match self
                .player_id(*character)
                .and_then(|id| self.players.get(id))
            {
                None => GmReply::NotHere,
                Some(placed) => {
                    out.push(Effect::KickNotice {
                        character: *character,
                        admission: placed.admission,
                        notice: KickNotice::Administrator,
                    });
                    out.push(Effect::Leave {
                        character: *character,
                        admission: placed.admission,
                        reason: LeaveReason::Kicked,
                    });
                    GmReply::Done
                }
            },
            GmAction::ChangeChannel { character, channel } => {
                match self.gm_channel_change(input, *character, *channel, None, out) {
                    Some(reply) => reply,
                    // Answered with World's answer to the change (fix round 1, review M-3).
                    None => return,
                }
            }
            GmAction::ChannelMove {
                character,
                channel,
                position,
            } => match self.gm_channel_change(input, *character, *channel, Some(*position), out) {
                Some(reply) => reply,
                None => return,
            },
            GmAction::SpeedLimitOverride {
                character,
                run_cm_s,
            } => match self.player_id(*character) {
                None => GmReply::NotHere,
                Some(player) => {
                    out.push(Effect::SpeedLimitOverride {
                        player,
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "a speed in cm/s is far below f32's exact integer range"
                        )]
                        cm_per_s: run_cm_s.map(|v| v as f32),
                    });
                    GmReply::Done
                }
            },
            // Phase 3 (Task 32): carried out and answered in apply.
            action => {
                out.push(Effect::GmOrder {
                    input,
                    action: Box::new(action.clone()),
                });
                return;
            }
        };
        out.push(Effect::GmReply { input, reply });
    }

    /// Compute: a GM's channel change of `character` (the admin route `channel`, `gm_arrival`
    /// `None`: the player's own change, cooldown included) or its move into another channel of the
    /// zone (`gm_arrival` the spot, no cooldown; Task 28 fix round 1). The instance's refusal or a
    /// transfer already under way is answered at once (`Some`); an asked change is answered when
    /// World answers it ([`Effect::GmReplyOnTransfer`], `None`).
    fn gm_channel_change(
        &self,
        input: InputIndex,
        character: ro_util::CharacterId,
        channel: crate::world::ChannelNo,
        gm_arrival: Option<Vec3>,
        out: &mut Vec<Effect>,
    ) -> Option<GmReply> {
        use super::channel_change::ChannelChangeStart;
        let Some(id) = self.player_id(character) else {
            return Some(GmReply::NotHere);
        };
        // K306: a GM's arrival in the other channel lies on the ground of the zone's level.
        let gm_arrival = match gm_arrival {
            None => None,
            Some(at) => match self.content().ground.player_placed(self.player_level(), at) {
                Some(grounded) => Some(grounded),
                None => {
                    tracing::info!(
                        character_id = character.0,
                        reason = NO_GROUND,
                        "GM: channel move refused"
                    );
                    return Some(GmReply::TransferRefused { reason: NO_GROUND });
                }
            },
        };
        match self.channel_change(id, channel, gm_arrival, true, out) {
            Ok(ChannelChangeStart::Asked(_)) => {
                out.push(Effect::GmReplyOnTransfer { input, player: id });
                None
            }
            Ok(ChannelChangeStart::TransferUnderWay) => Some(GmReply::TransferUnderWay),
            Err(refusal) => Some(GmReply::ChannelChangeRefused(refusal)),
        }
    }

    /// Apply phase: keeps the reply of the GM order of input `input` with `player`'s pending
    /// channel change or move, answered when World answers it. A player without such a pending
    /// transfer of a GM's order (it left, or a transfer was under way before the order's effect
    /// applied, the player's own channel change of the same tick included, G-Q-73) is answered at
    /// once; a player who died earlier in this pass, whose change was dropped, with
    /// [`ChannelChangeRefusal::Dead`] (final re-review N-1).
    pub(super) fn gm_reply_on_transfer(&mut self, input: InputIndex, player: PlayerId) {
        let Some(slot) = self.inputs.get_mut(input.get()) else {
            return;
        };
        if !matches!(slot, Some(InstanceInput::Gm(_))) {
            return;
        }
        let Some(InstanceInput::Gm(order)) = slot.take() else {
            return;
        };
        let died = self.death_of_this_pass(player);
        let Some(placed) = self.players.get_mut(player) else {
            let _ = order.reply.send(GmReply::NotHere);
            return;
        };
        if died {
            let _ = order
                .reply
                .send(GmReply::ChannelChangeRefused(ChannelChangeRefusal::Dead));
            return;
        }
        // Only a GM order's own change waits for World: the player's own change that applied first
        // in this tick is not the order's (Task 28 review N-1).
        let waiting = placed
            .transfer
            .is_some_and(|t| t.kind.strict_channel() && t.issued.is_none() && t.is_gm_order);
        if waiting && placed.transfer_reply.is_none() {
            placed.transfer_reply = Some(order.reply);
        } else {
            let _ = order.reply.send(GmReply::TransferUnderWay);
        }
    }

    /// Apply phase: hands a GM notice to the side services ([`Instance::set_gm_notices`]) without
    /// waiting; a full queue drops it with a `warn` line.
    /// Apply phase: a full GM's ban or its end (K377 (2)) for every player of the instance; a player whose UDP
    /// session has not joined yet gets nothing (the session's `queue_gm_call`).
    pub(super) fn ban_notice(&mut self, notice: &crate::gm::BanNotice) {
        let players: Vec<PlayerId> = self.players.keys().collect();
        let mut told = 0_usize;
        for id in players {
            if let Some(session) = self.udp_session_mut(id) {
                session.queue_gm_call(notice.call());
                told = told.saturating_add(1);
            }
        }
        tracing::info!(
            is_banned = notice.is_banned,
            told,
            "GM: the ban notice goes to the players of the instance"
        );
    }

    pub(super) fn gm_notice_out(&self, notice: crate::gm::GmNotice) {
        let Some(tx) = &self.gm_notices else {
            return;
        };
        if tx.try_send(notice).is_err() {
            tracing::warn!(
                "GM: the notice queue is full or closed; the clan-socket banner is dropped"
            );
        }
    }

    /// Apply phase: answers the GM zone transfer of input `input` into `zone`, started at `at`, once
    /// its start ([`Effect::StartTransfer`], pushed just before) applied:
    /// - `Done` when the player's pending transfer is this start's (the same zone and time);
    /// - [`GmReply::TransferRefused`] when `player` died earlier in this pass and the start was
    ///   dropped (final re-review N-1);
    /// - [`GmReply::TransferUnderWay`] when another start of the same tick (a second GM order, or
    ///   a gate click) stood and this one was dropped (K177);
    /// - [`GmReply::NotHere`] for a player that left meanwhile.
    ///
    /// Two starts of one tick into the same zone are told apart by neither: both are `Done`, and
    /// the player is moved into that zone.
    pub(super) fn gm_reply_on_start(
        &mut self,
        input: InputIndex,
        player: PlayerId,
        zone: ZoneId,
        at: Instant,
    ) {
        let reply = match self.players.get(player) {
            None => GmReply::NotHere,
            Some(_) if self.death_of_this_pass(player) => GmReply::TransferRefused {
                reason: DEAD_CHARACTER,
            },
            Some(placed)
                if placed
                    .transfer
                    .is_some_and(|t| t.zone == zone && t.requested_at == at) =>
            {
                GmReply::Done
            }
            Some(_) => GmReply::TransferUnderWay,
        };
        self.gm_reply(input, reply);
    }

    /// Apply phase: answers the [`crate::gm::GmOrder`] of input `input`.
    pub(super) fn gm_reply(&mut self, input: InputIndex, reply: GmReply) {
        let Some(slot) = self.inputs.get_mut(input.get()) else {
            return;
        };
        if !matches!(slot, Some(InstanceInput::Gm(_))) {
            return;
        }
        let Some(InstanceInput::Gm(order)) = slot.take() else {
            return;
        };
        // The asker may have given up waiting: nothing to answer then.
        let _ = order.reply.send(reply);
    }

    /// The judge of placing player `id` at `position` for the GM order of input `input` (`None`: the
    /// panel's call): the refusal it is answered with at once (`Some`), or the placement
    /// ([`Effect::GmPlace`]), answered when it applied (`None`). A dead player is not moved (final
    /// re-review N-1 follow-up; guessed, registered: HDKO never warps or summons a dead target):
    /// it is refused with the zone transfer's refusal, which the admin API reads (the panel's call
    /// has no answer). Compute judges a death before the pass; [`Self::gm_place`] judges again at
    /// apply, so a death earlier in the same pass is refused too (K177).
    fn place(
        &self,
        input: Option<InputIndex>,
        id: PlayerId,
        position: Vec3,
        now: Instant,
        out: &mut Vec<Effect>,
    ) -> Option<GmReply> {
        let Some(placed) = self.players.get(id) else {
            return Some(GmReply::NotHere);
        };
        if placed.conn.is_none() {
            return Some(GmReply::NoConnection);
        }
        if let Some(refused) = self.dead_placement(id, false) {
            return Some(refused);
        }
        out.push(Effect::GmPlace {
            input,
            player: id,
            position,
            at: now,
        });
        None
    }

    /// The refusal of a GM placement of player `id`, dead by now (before the pass, or earlier in
    /// it), with an `info` line; `None` for a living player. At the placement's own apply
    /// (`at_apply`) a death of this pass is the apply guard's ([`Self::died_in_this_pass`], with
    /// its `debug` line); before it (compute, or the panel's call) it is only read
    /// ([`Self::death_of_this_pass`]).
    fn dead_placement(&self, id: PlayerId, at_apply: bool) -> Option<GmReply> {
        let placed = self.players.get(id)?;
        let died_in_this_pass = if at_apply {
            self.died_in_this_pass(id, "GM placement")
        } else {
            self.death_of_this_pass(id)
        };
        if !placed.player.is_dead() && !died_in_this_pass {
            return None;
        }
        tracing::info!(
            character_id = placed.player.character.0,
            reason = DEAD_CHARACTER,
            "GM: placement refused"
        );
        Some(GmReply::TransferRefused {
            reason: DEAD_CHARACTER,
        })
    }

    /// Apply of [`Effect::GmPlace`]: player `id` is placed at `position` if it still lives, and the
    /// GM order of input `input` (if any) is answered. Every GM move is a teleport inside the zone
    /// ([`teleport_within_zone`], [`TeleportKind::Gm`]; review I-1): the server-side position set
    /// restarts the anchor, the move history and the placement epoch, and the s2c 0x05 (the GM
    /// selector, guessed) goes to the player and to every player that sees it; the interest update
    /// then closes and opens it. A player killed earlier in this pass, judged alive by compute, is
    /// not moved and the order is refused (K177). The position is put on the ground of the player's
    /// level (K306, the placement rule at its own height); a position without ground there is
    /// refused ([`NO_GROUND`]).
    pub(super) fn gm_place(
        &mut self,
        input: Option<InputIndex>,
        id: PlayerId,
        position: Vec3,
        at: Instant,
    ) {
        let character = self.players.get(id).map(|placed| placed.player.character);
        // K306: the position on the ground of the player's level.
        let grounded = self
            .session
            .content
            .ground
            .player_placed(self.player_level(), position);
        let reply = match (character, self.dead_placement(id, true), grounded) {
            (None, _, _) => GmReply::NotHere,
            (Some(_), Some(refused), _) => refused,
            (Some(character), None, None) => {
                tracing::info!(
                    character_id = character.0,
                    x = position.x,
                    y = position.y,
                    z = position.z,
                    reason = NO_GROUND,
                    "GM: placement refused"
                );
                GmReply::TransferRefused { reason: NO_GROUND }
            }
            (Some(character), None, Some(position)) => {
                tracing::info!(
                    character_id = character.0,
                    x = position.x,
                    y = position.y,
                    z = position.z,
                    "GM: player placed"
                );
                for effect in teleport_within_zone(
                    UnitRef::Player(id),
                    Placement::at(position),
                    TeleportKind::Gm,
                    at,
                ) {
                    self.apply_effect(effect);
                }
                GmReply::Done
            }
        };
        if let Some(input) = input {
            self.gm_reply(input, reply);
        }
    }

    /// The effects of moving player `id` into `zone` (Task 29's `ZoneTransfer` seam, Task 27), and
    /// the answer: the zone transfer a gate into another zone starts ([`Effect::StartTransfer`]),
    /// arriving at `position` or at a spot drawn among the zone's town points of the player's nation
    /// (K122 G2, as a gate's `ZoneStart` arrival). It is refused for a dead player (final re-review
    /// N-1; guessed, registered), for a player whose transfer is under way, for this instance's own
    /// zone (another channel of it is Task 28's channel change) and for a zone without a town point
    /// of the player's nation. World's checks (a served zone, a seat, a live session) come with its
    /// answer, as for a gate. The instance's refusal is the answer (`Some`); a started transfer is
    /// answered once its start applied ([`Effect::GmReplyOnStart`], `None`), so a death earlier in
    /// the same pass is answered as a refusal, not as done.
    fn gm_transfer(
        &self,
        input: InputIndex,
        id: PlayerId,
        zone: ZoneId,
        position: Option<Vec3>,
        now: Instant,
        out: &mut Vec<Effect>,
    ) -> Option<GmReply> {
        let Some(placed) = self.players.get(id) else {
            return Some(GmReply::NotHere);
        };
        if placed.conn.is_none() {
            return Some(GmReply::NoConnection);
        }
        let refused = |reason: &'static str| {
            tracing::info!(
                character_id = placed.player.character.0,
                zone_id = zone.0,
                reason,
                "GM: zone transfer refused"
            );
            Some(GmReply::TransferRefused { reason })
        };
        if placed.player.is_dead() {
            return refused(DEAD_CHARACTER);
        }
        if placed.transfer_pending() {
            return refused("a zone transfer of the character is under way");
        }
        if self.zone().is_some_and(|here| here.zone == zone) {
            return refused("the character is in this zone; another channel is the channel change");
        }
        let content = self.content();
        let level = content.zones.default_level(zone);
        // K306: the arrival lies on the ground of the destination's level (drawn there when the
        // transfer starts); a position without ground and a town point without it are refused.
        let points: Vec<TownPoint> = match position {
            Some(center) => {
                let path = level.map(|level| level.level_path.as_str());
                if content.ground.player_placed(path, center).is_none() {
                    return refused(NO_GROUND);
                }
                vec![TownPoint {
                    center,
                    radius_cm: 0.0,
                }]
            }
            None => crate::teleport::floor::landing_disks(
                level
                    .map(|level| {
                        content
                            .zones
                            .town_points(&level.level_path, placed.player.nation)
                    })
                    .unwrap_or_default(),
                content,
            ),
        };
        if points.is_empty() {
            return refused("the zone has no town point of the character's nation");
        }
        tracing::info!(
            character_id = placed.player.character.0,
            zone_id = zone.0,
            at_position = position.is_some(),
            "GM: zone transfer started"
        );
        out.push(Effect::StartTransfer {
            unit: UnitRef::Player(id),
            zone,
            points,
            at: now,
            // A GM's move costs nothing.
            cost: ro_util::Gold(0),
            is_gm_order: true,
        });
        out.push(Effect::GmReplyOnStart {
            input,
            player: id,
            zone,
            at: now,
        });
        None
    }

    /// The notice `text` for the players of the instance with a connection; returns how many.
    /// With `banner` the clan-socket `notice-message` banner for them goes to the side services
    /// ([`Effect::GmNotice`], official session 3 S3.2; `top` picks its position). The s2c
    /// 0x27/0x27 chat line was never seen officially and is not sent. Each of them also gets the text as the
    /// client's global message (`GlobalMessageClinet`, K403 (4), [`crate::gm::global_message`]).
    fn notice(&self, text: &str, top: bool, banner: bool, out: &mut Vec<Effect>) -> usize {
        let reached: Vec<_> = self
            .players
            .iter()
            .filter(|(_, placed)| placed.conn.is_some())
            .map(|(id, placed)| (id, placed.player.character))
            .collect();
        let characters: Vec<_> = reached.iter().map(|(_, character)| *character).collect();
        let players = characters.len();
        let message = crate::gm::global_message(text);
        for (id, _) in &reached {
            out.push(Effect::SendItemRpc {
                player: *id,
                call: crate::item::ItemCall::GlobalMessage(Box::new(message.clone())),
            });
        }
        if banner {
            out.push(Effect::GmNotice(crate::gm::GmNotice {
                to: crate::gm::GmNoticeScope::Characters(characters),
                text: text.to_owned(),
                top,
                shout: None,
            }));
        }
        tracing::info!(players, top, banner, "GM: notice sent");
        players
    }

    /// Apply phase: the GM panel's calls `calls` from player `gm`'s client. Only a full GM's calls
    /// are carried out; anyone else's (an unserved `Server_Gm*` call included) is an
    /// `UnauthorizedGm` violation (High) and nothing happens (K94 P4, K113 Q11). A call out of the
    /// bounds both carriers share ([`GmCall::check`]) is logged and dropped. A target in this
    /// instance is served here, any other goes to World ([`Instance::set_gm_forward`]).
    pub(super) fn on_gm_calls(&mut self, gm: PlayerId, calls: Vec<GmCall>, now: Instant) {
        let Some(placed) = self.players.get(gm) else {
            return;
        };
        let character = placed.player.character;
        if !is_full_gm(placed.player.authority) {
            self.refuse_gm_calls(gm, &calls);
            return;
        }
        for call in calls {
            if let GmCall::Unserved(rpc) = call {
                tracing::debug!(character_id = character.0, rpc, "GM: panel call not served");
                self.note_gm_call(gm, &call, None, "not served");
                continue;
            }
            if let Err(why) = call.check() {
                tracing::info!(
                    character_id = character.0,
                    rpc = call.rpc(),
                    notice_chars = call.notice_chars(),
                    %why,
                    "GM: panel call refused"
                );
                self.note_gm_call(gm, &call, None, why.kind());
                // The reward's kind and amount (P11-024) are typed by the GM: it reads why.
                if matches!(
                    call,
                    GmCall::BagExpansion { .. } | GmCall::GiveReward { .. }
                ) {
                    self.service_line(gm, &why.to_string(), false);
                }
                continue;
            }
            tracing::info!(
                character_id = character.0,
                rpc = call.rpc(),
                notice_chars = call.notice_chars(),
                "GM: panel call"
            );
            let mut effects = Vec::new();
            match &call {
                GmCall::Unserved(_) => continue,
                // K371: the server wiring reads the skill tables again.
                GmCall::NotOffered(crate::gm::NotOffered::ReloadMagic) => {
                    self.forward(character, call.clone());
                }
                GmCall::NotOffered(which) => {
                    self.service_line(gm, which.text(), false);
                    self.note_gm_call(gm, &call, None, "not offered");
                    continue;
                }
                GmCall::ChangeGmMode(mode) => {
                    self.change_gm_mode(gm, *mode);
                    self.note_gm_call(gm, &call, None, "done");
                    continue;
                }
                GmCall::Notice {
                    text,
                    global: false,
                    top,
                } => {
                    self.notice(text, *top, true, &mut effects);
                    self.note_gm_call(gm, &call, None, "done");
                }
                // The event director starts and closes them (Phase 7 Task 24).
                GmCall::Notice { global: true, .. } | GmCall::BonusEvent { .. } => {
                    self.forward(character, call.clone());
                }
                GmCall::Teleport { name, summon } => {
                    let (Some(target), Some(me)) = (self.player_named(name), self.players.get(gm))
                    else {
                        self.forward(character, call.clone());
                        continue;
                    };
                    let me_at = me.player.unit.position;
                    let (moved, to) = if *summon {
                        (target, me_at)
                    } else {
                        let Some(there) = self.players.get(target) else {
                            continue;
                        };
                        (gm, there.player.unit.position)
                    };
                    // The panel's call has no answer: a refusal is its `info` line.
                    let refused = self.place(None, moved, to, now, &mut effects).is_some();
                    self.note_gm_call(gm, &call, Some(target), placed_result(refused));
                }
                GmCall::UpdatePosition { name, position } => {
                    let Some(target) = self.player_named(name) else {
                        self.forward(character, call.clone());
                        continue;
                    };
                    let refused = self
                        .place(None, target, *position, now, &mut effects)
                        .is_some();
                    self.note_gm_call(gm, &call, Some(target), placed_result(refused));
                }
                GmCall::Disconnect { name } => {
                    let Some(target) = self.player_named(name) else {
                        self.forward(character, call.clone());
                        continue;
                    };
                    if let Some(t) = self.players.get(target) {
                        effects.push(Effect::KickNotice {
                            character: t.player.character,
                            admission: t.admission,
                            notice: KickNotice::Administrator,
                        });
                        effects.push(Effect::Leave {
                            character: t.player.character,
                            admission: t.admission,
                            reason: LeaveReason::Kicked,
                        });
                    }
                    self.note_gm_call(gm, &call, Some(target), "done");
                }
                // Phase 3 (Task 32): served here or forwarded to World.
                _ => {
                    self.on_gm_phase3_call(gm, &call);
                    continue;
                }
            }
            for effect in effects {
                self.apply_effect(effect);
            }
        }
    }
}

/// How a move of the panel ended, for the audit.
const fn placed_result(refused: bool) -> &'static str {
    if refused { "refused" } else { "done" }
}
