//! The apply arms of one family of effects (P9-513: split from `tick/apply.rs`): admissions, leaves, the UDP links, violations and what a player's own state shows.

use super::*;

impl Instance {
    /// Applies an effect of this family: admissions, leaves, the UDP links, violations and what a player's own state shows.
    pub(super) fn apply_sessions(&mut self, effect: Effect) {
        match effect {
            Effect::Violation(violation) => self.record_violation(&violation),
            Effect::PunishedNotice { player, action } => self.tell_punished(player, action),
            Effect::Admit {
                input,
                start_time_s,
                at,
            } => self.admit(input, start_time_s, at),
            Effect::Leave {
                character,
                admission,
                reason,
            } => {
                let current = self
                    .player_id(character)
                    .and_then(|id| Some((id, self.players.get(id)?.admission)));
                match current {
                    Some((id, current)) if current == admission => {
                        self.leave_or_wait(id, reason);
                    }
                    // The leave of an older admission (a replaced connection reporting late)
                    // must not remove the character's newer player.
                    Some(_) => tracing::debug!(
                        character_id = character.0,
                        admission = admission.get(),
                        reason = reason.as_str(),
                        "leave of an older admission ignored"
                    ),
                    // A leave can cross the player's own earlier leave (a replaced session
                    // that already disconnected), or follow a join the instance refused.
                    None => tracing::debug!(
                        character_id = character.0,
                        reason = reason.as_str(),
                        "leave for a character that is not in the instance"
                    ),
                }
            }
            Effect::ClanNationChanged {
                character,
                admission,
            } => self.clan_nation_changed(character, admission),
            Effect::KickNotice {
                character,
                admission,
                notice,
            } => {
                let placed = self
                    .player_id(character)
                    .and_then(|id| self.players.get_mut(id))
                    .filter(|placed| placed.admission == admission);
                if let Some(placed) = placed {
                    placed.kick_notice = Some(notice);
                }
            }
            Effect::LeaveAll { reason } => {
                let ids: Vec<_> = self.players.keys().collect();
                for id in ids {
                    self.leave_or_wait(id, reason);
                }
            }
            Effect::AttachUdp { input } => self.attach_udp(input),
            Effect::UdpDatagram { input, now } => self.udp_datagram(input, now),
            Effect::DetachUdp { character, link } => {
                let conn = self
                    .player_id(character)
                    .and_then(|id| self.players.get_mut(id))
                    .and_then(|p| p.conn.as_mut());
                let session = match conn {
                    Some(conn) if conn.udp.as_ref().is_some_and(|u| u.link() == link) => {
                        conn.udp.take()
                    }
                    _ => None,
                };
                match session {
                    Some(session) => {
                        // The endpoint closed the link: the UDP side ends, the player stays
                        // until its TCP leave (TCP owns the presence).
                        tracing::info!(character_id = character.0, "udp link detached");
                        self.end_session(&session, false);
                        if let Some(id) = self.player_id(character) {
                            self.reset_viewer(id);
                        }
                    }
                    None => tracing::debug!(
                        character_id = character.0,
                        "detach of a udp link that is not the player's current one ignored"
                    ),
                }
            }
            Effect::SetShortcuts { player, shortcuts } => self.set_shortcuts(player, shortcuts),
            Effect::StartSpawnProtection { player, at } => {
                if let Some(placed) = self.players.get_mut(player) {
                    placed.player.start_spawn_protection(at);
                }
            }
            Effect::EndSpawnProtection { player } => {
                if let Some(placed) = self.players.get_mut(player)
                    && let Some(delta) = placed.player.end_spawn_protection()
                {
                    tracing::debug!(
                        character_id = placed.player.character.0,
                        "spawn protection ended"
                    );
                    // The player and every player that sees it (G-P2-16).
                    self.queue_tcp(player, TcpMessage::ActorStateDelta(delta.clone()));
                    for viewer in self.observers_of(UnitRef::Player(player)) {
                        self.queue_tcp(viewer, TcpMessage::ActorStateDelta(delta.clone()));
                    }
                }
            }
            Effect::EquipmentChanged { player, slot } => {
                if let Some(placed) = self.players.get(player) {
                    let visual = placed.player.equipment_visual(slot);
                    self.queue_tcp(player, TcpMessage::EquipItemVisualMulticast(visual.clone()));
                    for viewer in self.observers_of(UnitRef::Player(player)) {
                        self.queue_tcp(
                            viewer,
                            TcpMessage::EquipItemVisualMulticast(visual.clone()),
                        );
                    }
                }
            }
            Effect::RefuseActorRequest { player, actor_id } => {
                self.refuse_actor_request(player, actor_id);
            }
            other => tracing::error!(effect = ?other, "sessions effect without an apply arm"),
        }
    }
}
