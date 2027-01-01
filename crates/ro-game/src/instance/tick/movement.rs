//! Apply-phase helpers of movement: placing, anchoring, correcting and refusing moves, town
//! returns, and the same-pass death guards of server-side moves (R-ARCH-2).

use crate::effect::Effect;
use crate::effect::Unjudged;
use crate::instance::Instance;
use crate::movement::broadcast::AcceptedState;
use crate::movement::{
    AcceptedMove, AnchorKind, Placement, PlacementKind, SpeedMeasure, SpeedSlot,
    server_set_position,
};
use crate::teleport::TeleportKind;
use crate::teleport::town::{self, TownPoint};
use crate::unit::{Life, PlayerId, UnitRef};
use crate::violation::{LOG_INTERVAL, Severity, Violation, ViolationContext, ViolationKind};
use ro_protocol::TcpMessage;
use std::time::Instant;

impl Instance {
    /// Apply phase: stores an accepted state's velocity, movement mode and timestamps in the mover's
    /// unit and queues its s2c 0x02/0x02 for every player that sees it (Phase 2 Task 21). The
    /// session already refused every state whose owner timestamp is not newer than the mover's last
    /// accepted one; one that still is (a guard: the receivers order a mover's states by it) is
    /// dropped. A broadcast the player cannot write is a server fault, logged.
    pub(super) fn broadcast_movement(&mut self, unit: UnitRef, state: AcceptedState) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let motion = &mut placed.player.unit.motion;
        if motion
            .owner_timestamp
            .is_some_and(|last| state.owner_timestamp <= last)
        {
            tracing::debug!(
                character_id = placed.player.character.0,
                "smoothsync state not newer than the last broadcast one: not broadcast"
            );
            return;
        }
        // Phase 4 Task 23 (Q-SIT): what the client's pawn does after a placement and whenever its
        // movement mode changes; its sit key is refused while the velocity is not 0.
        let first = motion.owner_timestamp.is_none();
        let mode_changed =
            state.movement_mode.is_some() && state.movement_mode != motion.movement_mode;
        if first || mode_changed {
            tracing::debug!(
                character_id = placed.player.character.0,
                after_placement = first,
                velocity = ?state.velocity,
                movement_mode = ?state.movement_mode,
                at_rest = state.parts.at_position_rest,
                "client motion"
            );
        }
        if state.velocity.is_some() {
            motion.velocity = state.velocity;
        }
        if state.movement_mode.is_some() {
            motion.movement_mode = state.movement_mode;
        }
        motion.owner_timestamp = Some(state.owner_timestamp);
        motion.world_time_s = Some(state.world_time_s);
        // Phase 4 Task 23, round 2: where the caster of an open cast comes to rest.
        let (moving, falling) = (motion.is_moving(), motion.is_falling());
        let unit_state = &mut placed.player.unit;
        if let Some(cast) = unit_state.combat.open_cast.as_mut() {
            cast.rest
                .reported(unit_state.position, moving, falling, self.tick_at);
        }
        let msg = match placed.player.position_broadcast(state.parts) {
            Ok(msg) => TcpMessage::PositionSmoothsyncBroadcast(msg),
            Err(error) => {
                tracing::error!(
                    character_id = placed.player.character.0,
                    %error,
                    "movement broadcast not written"
                );
                return;
            }
        };
        for viewer in self.observers_of(unit) {
            self.queue_tcp(viewer, msg.clone());
        }
    }

    /// A c2s 0x03/0x05 of `player` named `actor_id`, an actor it cannot see (apply phase): one
    /// `UnexpectedMessage` violation (Low) for the first such request of that id by that player
    /// (Phase 2 Task 20, plan addition T20-1: requests are normal traffic, a race with a disappear
    /// is possible, so a repeat is not counted again).
    pub(super) fn refuse_actor_request(&mut self, player: PlayerId, actor_id: u64) {
        let Some(placed) = self.players.get_mut(player) else {
            return;
        };
        if !placed.refused_actor_requests.insert(actor_id) {
            return;
        }
        let violation = Violation {
            kind: ViolationKind::UnexpectedMessage,
            severity: Severity::Low,
            context: ViolationContext {
                character: Some(placed.player.character),
                opcode: Some(ro_protocol::tcp::ActorListRequest::OPCODE),
                detail: "actor list request names an actor the player cannot see",
            },
        };
        self.record_violation(&violation);
    }

    /// Moves a unit (apply phase): its position, its yaw when given, and a player's interest
    /// filing. A unit that left earlier in this apply pass has nothing to move.
    pub(super) fn move_unit(&mut self, unit: UnitRef, position: glam::Vec3, yaw_deg: Option<f32>) {
        if let Some(u) = self.unit_mut(unit) {
            u.position = position;
            if let Some(yaw_deg) = yaw_deg {
                u.yaw_deg = yaw_deg;
            }
            if let UnitRef::Player(id) = unit {
                self.refile_player(id, position);
            }
        }
    }

    /// Whether the player of `unit` had a server-side position set since compute read `epoch`
    /// (Task 22 review I-5): its client-move effects of this tick are then stale. Never for a
    /// unit that is not a player here.
    pub(super) fn placed_since(&self, unit: UnitRef, epoch: u64) -> bool {
        match unit {
            UnitRef::Player(id) => self
                .players
                .get(id)
                .is_some_and(|p| p.placement_epoch != epoch),
            _ => false,
        }
    }

    /// A new speed anchor (apply phase, [`Effect::SpeedAnchor`]). An anchor never moves back in
    /// time: a later effect of the same tick that resumes an older anchor (K108) does not undo a
    /// newer one. A restart also restarts the move history at the anchor, with the unit's current
    /// speed cap; a placement moreover moves the placement epoch on and resets the motion baseline
    /// (Task 21: a level reload or teleport restarts the client's clock).
    pub(super) fn speed_anchor(&mut self, unit: UnitRef, anchor: AcceptedMove, kind: AnchorKind) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let Some(player) = self.players.get_mut(id) else {
            return;
        };
        if anchor.at < player.speed_anchor.at {
            return;
        }
        player.speed_anchor = anchor;
        match kind {
            AnchorKind::Window => {}
            AnchorKind::Restart => {
                let cap = player.player.unit.effective_speed().cm_per_s;
                player.move_history.restart(anchor, cap);
            }
            AnchorKind::Placement => {
                let cap = player.player.unit.effective_speed().cm_per_s;
                player.move_history.restart(anchor, cap);
                player.placement_epoch = player.placement_epoch.wrapping_add(1);
                player.player.unit.reset_motion();
                // A state the client sent before it got the placement's message arrives later and
                // is refused; the correction rate limit absorbs it, so no second 0x05 follows
                // (Task 22 review M-6, controller ruling; guessed, registered).
                player.last_correction_at = Some(anchor.at);
            }
        }
    }

    /// Tells the player and the players that see it where a teleport inside the zone put it (apply
    /// phase, [`Effect::Teleported`]): the entity's s2c 0x05 at the unit's position now, with the
    /// kind's selector (official session 2: the observers get the same message).
    pub(super) fn teleported(&mut self, unit: UnitRef, kind: TeleportKind) {
        self.magic_on_teleport(unit);
        let UnitRef::Player(id) = unit else {
            return;
        };
        // A teleport ends sitting and fishing without a record (Task 29: the official town return did; the
        // other kinds follow it, guessed).
        if self.stand_up(id) {
            tracing::debug!(?id, "stood up by a teleport");
        }
        if kind == TeleportKind::Town {
            self.helper_sent_to_town(id);
        }
        // Gathering waits after a teleport skill (Phase 5 Task 15b).
        if kind == TeleportKind::Skill
            && let Some(placed) = self.players.get_mut(id)
        {
            placed.gathering.teleport_skill_at = Some(self.tick_at);
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let position = player.unit.position;
        let msg =
            TcpMessage::ActorInitTransform(player.transform_candidate(kind.selector(), position));
        tracing::info!(
            character_id = player.character.0,
            kind = ?kind,
            x = position.x,
            y = position.y,
            z = position.z,
            "teleported within the zone"
        );
        let observers = self.observers_of(unit);
        self.queue_tcp(id, msg.clone());
        for viewer in observers {
            self.queue_tcp(viewer, msg.clone());
        }
        self.pet_teleports(id);
    }

    /// A unit's run cap moved (apply phase, [`Effect::SpeedChanged`],
    /// [`crate::movement::speed_push`]): the player's client gets the entity's s2c 0x24; the slot
    /// goes back to neutral, as the client's `SpeedPercend` does; then the buff layer re-applies its
    /// speed (Task 28) and every registered percent modifier re-applies itself, its messages after
    /// the 0x24.
    pub(super) fn speed_changed(&mut self, unit: UnitRef) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        placed.player.unit.speed.slot = SpeedSlot::Neutral;
        let push = placed.player.max_walk_speed_set();
        let character = placed.player.character;
        tracing::info!(
            character_id = character.0,
            max_walk_speed = push.max_walk_speed,
            "run cap pushed (0x24)"
        );
        let mut messages = vec![TcpMessage::ActorMaxWalkSpeedSet(push)];
        messages.extend(crate::instance::buffs::reapply_speed(
            &mut placed.player,
            self.tick_at,
        ));
        for modifier in &self.percent_modifiers {
            if let Some(again) = modifier.reapply(&placed.player) {
                tracing::debug!(
                    character_id = character.0,
                    modifier = modifier.name(),
                    "percent speed modifier re-applied after 0x24"
                );
                placed.player.unit.speed.slot = again.slot;
                messages.extend(again.messages);
            }
        }
        for msg in messages {
            self.queue_tcp(id, msg);
        }
    }

    /// The landing of a town return that passed its checks (apply phase, [`Effect::TownReturn`]):
    /// the instance's RNG draws the spot (R-ARCH-8), then the player is teleported there and its
    /// throttle starts.
    pub(super) fn town_return(&mut self, unit: UnitRef, points: &[TownPoint], at: Instant) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let window = town::combat_window(&self.session.content);
        // A teleport punishment (Phase 8 Task 19), as compute refuses it; also a member a party's recall
        // sends, which no compute asked.
        let is_alive = self
            .players
            .get(id)
            .is_some_and(|placed| !placed.player.is_dead());
        if is_alive && self.refuses_punished_teleport(id) {
            return;
        }
        let Some(player) = self.players.get_mut(id) else {
            return;
        };
        // A death earlier in this pass (Task 26, G-Q-71): the dead have no town return.
        if player.player.is_dead() {
            tracing::debug!(
                character_id = player.player.character.0,
                "town return of a player that died in this pass dropped"
            );
            return;
        }
        // A stun or a freeze that landed earlier in this pass (G-P3-23, K183), as compute refuses
        // one that held before it.
        if player.player.unit.is_frozen(at) {
            tracing::debug!(
                character_id = player.player.character.0,
                "town return refused: the player is stunned or frozen"
            );
            let msg = town::frozen_refusal(&player.player);
            self.queue_tcp(id, msg);
            return;
        }
        // A teleport block of this pass, the same way.
        if player
            .player
            .unit
            .holds_buff(crate::buff::BuffType::NO_TELEPORT, at)
        {
            let msg = town::blocked_refusal(&player.player);
            self.queue_tcp(id, msg);
            return;
        }
        // Compute read the windows before this tick's returns: a second request of the same tick
        // passed them there and is refused here (Task 25 review, Minor 1), as compute would.
        if let Some(left) = town::reason_two_left(player, window, at) {
            tracing::debug!(
                character_id = player.player.character.0,
                left_ms = left.as_millis(),
                "town return refused: within the window of the last return or of damage taken"
            );
            // A hit of this pass may have left it below half its HP: that answer goes first, as in
            // compute (observed, 2026-12-22).
            let msg = town::low_health_refusal(&player.player)
                .unwrap_or_else(|| town::window_refusal(&player.player, left));
            self.queue_tcp(id, msg);
            return;
        }
        // Damage the player dealt earlier in this pass refuses nothing (P9-150: only damage taken
        // starts the window).
        let content = std::sync::Arc::clone(&self.session.content);
        let level = self.player_level().map(str::to_owned);
        let ground = (&content.ground, level.as_deref());
        // Phase 8 Task 18: the spot is moved onto the level's navmesh before the ground takes it.
        let nav = self.nav.as_ref();
        let Some(effects) = town::landing(unit, points, ground, nav, at, &mut self.rng) else {
            // K306: no point with ground under it (compute dropped the others); never a landing in
            // the air.
            if let Some(player) = self.players.get(id) {
                let msg = TcpMessage::TownTeleportReject(
                    player
                        .player
                        .town_teleport_reject(crate::teleport::RejectReason::NoTownPoint, 0.0),
                );
                self.queue_tcp(id, msg);
            }
            return;
        };
        let Some(player) = self.players.get_mut(id) else {
            return;
        };
        player.last_town_return_at = Some(at);
        for effect in effects {
            self.apply_effect(effect);
        }
    }

    /// Whether player `id` died earlier in this apply pass: its death applied at this tick's time,
    /// or a lethal HP change left it without HP before its death applied. Compute judges a death
    /// before the pass itself and answers the request then (final re-review N-1: the client's own
    /// requests are dropped by the dead player's dispatch, a GM's move is refused), so only a
    /// death of this pass makes a move compute judged on a living player meet a corpse.
    pub(in crate::instance) fn death_of_this_pass(&self, id: PlayerId) -> bool {
        self.players.get(id).is_some_and(|placed| {
            let unit = &placed.player.unit;
            match unit.life {
                Life::Dead { since } => since >= self.tick_at,
                Life::Alive => unit.health <= 0,
            }
        })
    }

    /// The apply guard of a server-side move of `what` (final review A M-1): a player who died
    /// earlier in this pass ([`Self::death_of_this_pass`]) is not moved, charged or transferred, as
    /// the town return's is (G-Q-71). Only that same-pass race is this guard's: a death before the
    /// pass is compute's to judge, with the request's own answer (final re-review N-1).
    pub(in crate::instance) fn died_in_this_pass(&self, id: PlayerId, what: &'static str) -> bool {
        if !self.death_of_this_pass(id) {
            return false;
        }
        tracing::debug!(
            character_id = self.players.get(id).map(|p| p.player.character.0),
            what,
            "server-side move of a player who died earlier in the pass dropped"
        );
        true
    }

    /// Logs a move beyond the limit that was applied without a verdict (apply phase,
    /// [`Effect::UnjudgedMove`]): a full GM's move (K131) at `info`, an unwired speed source (K96, a
    /// speed candidate) at `warn`; one line with the measurement at most once per
    /// [`LOG_INTERVAL`] per player.
    pub(super) fn log_unjudged_move(
        &mut self,
        unit: UnitRef,
        measure: &SpeedMeasure,
        why: Unjudged,
        at: Instant,
    ) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let Some(player) = self.players.get_mut(id) else {
            return;
        };
        if player
            .unjudged_move_logged
            .is_some_and(|last| at.saturating_duration_since(last) < LOG_INTERVAL)
        {
            return;
        }
        player.unjudged_move_logged = Some(at);
        let character_id = player.player.character.0;
        match why {
            Unjudged::FullGm => tracing::info!(
                character_id,
                distance_cm = measure.distance_cm,
                interval_ms = measure.interval_ms(),
                limit_cm = measure.limit_cm,
                speed_cm_per_s = measure.speed_cm_per_s,
                "move beyond the speed limit applied: full GM (K131)"
            ),
            Unjudged::Unwired(source) => tracing::warn!(
                character_id,
                kind = "speed_candidate",
                unwired = source.as_str(),
                distance_cm = measure.distance_cm,
                interval_ms = measure.interval_ms(),
                limit_cm = measure.limit_cm,
                "speed violation candidate: an unwired speed source is active, move accepted (K96)"
            ),
        }
    }

    /// Corrects a player (apply phase, [`Effect::CorrectPosition`]): the entity's correction to
    /// `to.position` on its connection, then the server-side position set there at `to.at`. A
    /// player without a connection gets nothing (nothing would reach a client), and one corrected
    /// less than `movement.correction_min_interval_ms` ago keeps its position (the refusal is
    /// logged on its own).
    pub(super) fn correct_position(&mut self, unit: UnitRef, to: AcceptedMove) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let min_interval = self.session.movement.correction_min_interval;
        let Some(player) = self.players.get_mut(id) else {
            return;
        };
        if player.conn.is_none() {
            return;
        }
        let recent = player
            .last_correction_at
            .is_some_and(|last| to.at.saturating_duration_since(last) < min_interval);
        if recent {
            tracing::debug!(
                character_id = player.player.character.0,
                "correction skipped: the player was corrected less than the minimum interval ago"
            );
            return;
        }
        player.last_correction_at = Some(to.at);
        let msg = player.player.correction(to.position);
        tracing::info!(
            character_id = player.player.character.0,
            x = to.position.x,
            y = to.position.y,
            z = to.position.z,
            "position corrected to the last accepted position"
        );
        self.apply_effect(Effect::SendTcp { unit, msg });
        for effect in server_set_position(
            unit,
            Placement::at(to.position),
            PlacementKind::CORRECTION,
            to.at,
        ) {
            self.apply_effect(effect);
        }
    }
}
