//! The apply arms of one family of effects (P9-513: split from `tick/apply.rs`): movement, speed, placement and zone travel.

use super::*;

impl Instance {
    /// Applies an effect of this family: movement, speed, placement and zone travel.
    pub(super) fn apply_moves(&mut self, effect: Effect) {
        match effect {
            Effect::Placing { unit, kind, to } => {
                if let UnitRef::Player(id) = unit
                    && let Some(placed) = self.players.get(id)
                {
                    let from = placed.player.unit.position;
                    tracing::debug!(
                        character_id = placed.player.character.0,
                        kind = kind.as_str(),
                        selector = kind.selector(),
                        from_x = from.x,
                        from_y = from.y,
                        from_z = from.z,
                        to_x = to.x,
                        to_y = to.y,
                        to_z = to.z,
                        "server placement"
                    );
                    self.excuse_placed(id, kind);
                }
            }
            Effect::MoveTo {
                unit,
                position,
                yaw_deg,
            } => self.move_unit(unit, position, yaw_deg),
            Effect::ClientMove {
                unit,
                position,
                yaw_deg,
                epoch,
            } => {
                if !self.placed_since(unit, epoch) {
                    // Task 31: a move ends a stealth of state 1 or 5.
                    self.stealth_on_move(unit, position);
                    let from = self.unit(unit).map(|moved| moved.position);
                    self.move_unit(unit, position, yaw_deg);
                    // K390 (3): the mount race judges the accepted moves of its riders.
                    if let (UnitRef::Player(id), Some(from)) = (unit, from) {
                        self.note_race_step(id, from, position);
                    }
                }
            }
            Effect::Turn {
                unit,
                yaw_deg,
                epoch,
            } => {
                if !self.placed_since(unit, epoch)
                    && let Some(u) = self.unit_mut(unit)
                {
                    u.yaw_deg = yaw_deg;
                }
            }
            Effect::MovementState { unit, at } => {
                if let UnitRef::Player(id) = unit
                    && let Some(player) = self.players.get_mut(id)
                {
                    player.last_movement_state = at;
                }
            }
            Effect::SpeedAnchor {
                unit,
                anchor,
                kind,
                epoch,
            } => {
                if epoch.is_some_and(|epoch| self.placed_since(unit, epoch)) {
                    return;
                }
                self.speed_anchor(unit, anchor, kind);
            }
            Effect::RecordMove {
                unit,
                accepted,
                cap_cm_per_s,
                epoch,
            } => {
                if !self.placed_since(unit, epoch)
                    && let UnitRef::Player(id) = unit
                    && let Some(player) = self.players.get_mut(id)
                {
                    player.move_history.record(accepted, cap_cm_per_s);
                }
            }
            Effect::UnjudgedMove {
                unit,
                measure,
                why,
                at,
            } => self.log_unjudged_move(unit, &measure, why, at),
            Effect::OffNavMesh { unit, position, at } => {
                if let UnitRef::Player(id) = unit
                    && let Some(player) = self.players.get(id)
                {
                    let character = player.player.character;
                    self.violations.observe_off_mesh(character, position, at);
                }
            }
            Effect::Teleported { unit, kind } => self.teleported(unit, kind),
            Effect::RequestChannelChange {
                player,
                from,
                to,
                gm_arrival,
                is_gm_order,
            } => {
                self.request_channel_change(player, from, to, (gm_arrival, is_gm_order));
            }
            Effect::SetSpeedModifiers { unit, modifiers } => {
                if let Some(u) = self.unit_mut(unit) {
                    let moved =
                        u.speed.max_walk_speed().to_bits() != modifiers.max_walk_speed().to_bits();
                    u.speed = modifiers;
                    if moved {
                        self.apply_effect(Effect::SpeedChanged { unit });
                    }
                }
            }
            Effect::SpeedChanged { unit } => self.speed_changed(unit),
            Effect::TownReturn { unit, points, at } => self.town_return(unit, &points, at),
            Effect::GateTeleport {
                unit,
                points,
                at,
                cost,
            } => self.gate_teleport(unit, &points, at, cost),
            Effect::StartTransfer {
                unit,
                zone,
                points,
                at,
                cost,
                is_gm_order,
            } => self.start_transfer(unit, zone, &points, at, (cost, is_gm_order)),
            Effect::TransferAnswered { input } => self.transfer_answered(input),
            Effect::TransferUnanswered { player } => {
                if let Some(placed) = self.players.get_mut(player)
                    && placed.transfer.is_some_and(|t| t.issued.is_none())
                {
                    placed.transfer = None;
                    if let Some(reply) = placed.transfer_reply.take() {
                        let _ = reply.send(GmReply::TransferRefused {
                            reason: "World did not answer the transfer",
                        });
                    }
                    tracing::warn!(
                        character_id = placed.player.character.0,
                        "zone transfer unanswered by World; given up"
                    );
                }
            }
            Effect::CorrectPosition { unit, to, epoch } => {
                if !self.placed_since(unit, epoch) {
                    self.correct_position(unit, to);
                }
            }
            Effect::RejectMove {
                unit,
                violation,
                measure,
                at,
            } => {
                if let UnitRef::Player(_) = unit {
                    self.policy.note(&violation, at);
                    self.violations
                        .record_move(&violation, measure.as_ref(), at);
                }
            }
            Effect::MovementBroadcast { unit, state, epoch } => {
                if !self.placed_since(unit, epoch) {
                    self.broadcast_movement(unit, state);
                }
            }
            other => tracing::error!(effect = ?other, "moves effect without an apply arm"),
        }
    }
}
