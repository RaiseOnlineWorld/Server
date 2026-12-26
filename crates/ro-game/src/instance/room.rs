//! World moves a player into a room or out of it (Phase 7 Task 4a, [`crate::world::room`]): the player's
//! instance turns the order into the transfer it would have asked for, so everything after that (the
//! client's teleport call, the leave, the final save) is the one path of every zone transfer
//! (`tick/transfer.rs`).

use super::input::InputIndex;
use super::{Instance, InstanceInput, InstancePlayer, LeaveReason, PendingTransfer};
use crate::death::DeathCall;
use crate::effect::Effect;
use crate::gm::GmReply;
use crate::player::Player;
use crate::unit::{Life, PlayerId};
use crate::world::{RoomOrder, RoomStep, TransferAnswer, TransferKind};
use ro_protocol::enums::PlayerResHpType;

impl Instance {
    /// Apply phase, before a transfer answer is applied: when input `input` is a room order, its transfer
    /// is started and the order becomes the answer to it. `false` = nothing to go on with.
    pub(super) fn take_room_order(&mut self, input: InputIndex) -> bool {
        let Some(slot) = self.inputs.get_mut(input.get()) else {
            return false;
        };
        if !matches!(slot, Some(InstanceInput::Room(_))) {
            return true;
        }
        let Some(InstanceInput::Room(order)) = slot.take() else {
            return false;
        };
        let Some(answer) = self.start_room_order(*order) else {
            return false;
        };
        let Some(slot) = self.inputs.get_mut(input.get()) else {
            return false;
        };
        *slot = Some(InstanceInput::Transfer(Box::new(answer)));
        true
    }

    fn start_room_order(&mut self, order: RoomOrder) -> Option<TransferAnswer> {
        let RoomOrder {
            character,
            admission,
            step,
        } = order;
        let id = self.player_id(character)?;
        let now = self.clock.now();
        let placed = self.players.get(id)?;
        if placed.admission != admission || placed.is_leaving() {
            tracing::debug!(
                character_id = character.0,
                "room order for a player that leaves or left dropped"
            );
            return None;
        }
        let (kind, issued, arrival) = match step {
            RoomStep::Enter(issued) => {
                // The player went elsewhere first, or died: it does not enter. World gives the entry back
                // when the other transfer reaches it, or when the credential's time is up.
                if placed.transfer.is_some() || placed.player.is_dead() {
                    tracing::info!(
                        character_id = character.0,
                        dead = placed.player.is_dead(),
                        "room entry dropped: the player moves elsewhere or is dead"
                    );
                    return None;
                }
                (TransferKind::RoomEntry, issued, None)
            }
            RoomStep::Return { issued, place } => {
                self.leave_the_room_alive(id);
                (TransferKind::RoomReturn, issued, Some(place.position))
            }
            RoomStep::Disconnect(refusal) => {
                self.leave_the_room_alive(id);
                tracing::info!(
                    character_id = character.0,
                    refusal = refusal.as_str(),
                    "player of a closing room disconnected: no zone takes it"
                );
                self.apply_effect(Effect::Leave {
                    character,
                    admission,
                    reason: LeaveReason::Kicked,
                });
                return None;
            }
        };
        let zone = issued.zone;
        let placed = self.players.get_mut(id)?;
        placed.transfer = Some(PendingTransfer {
            zone,
            kind,
            arrival,
            requested_at: now,
            issued: None,
            cost: ro_util::Gold(0),
            // The room sends its players home; a stun does not hold them back.
            is_gm_order: true,
        });
        Some(TransferAnswer {
            character,
            admission,
            zone,
            outcome: Ok(issued),
        })
    }

    /// A player that is sent home is alive there, with the health of a town revive, and any transfer it
    /// had started inside the room ends.
    fn leave_the_room_alive(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        placed.transfer = None;
        if let Some(reply) = placed.transfer_reply.take() {
            let _ = reply.send(GmReply::TransferRefused {
                reason: "the room closes",
            });
        }
        if !revive_in_place(&mut placed.player) {
            return;
        }
        placed.death = None;
        placed.revive_offer = None;
        tracing::info!(
            character_id = placed.player.character.0,
            "dead player revived for the way home"
        );
        self.queue_death_call(id, DeathCall::Respawn);
    }
}

impl InstancePlayer {
    /// The room is over for a player that leaves for `reason`: it goes home, or the room's instance stops
    /// with it (Phase 7 Task 4a). It is saved alive then, also when it died after it was sent home. Not
    /// after a lost connection: it may come back into the room, where it is dead.
    pub(super) fn save_alive_after_the_room(&mut self, reason: LeaveReason) {
        let sent_home = self
            .transfer
            .is_some_and(|transfer| transfer.kind == TransferKind::RoomReturn);
        if self.player.room.is_some() && (sent_home || reason == LeaveReason::InstanceShutdown) {
            revive_in_place(&mut self.player);
        }
    }
}

/// Makes a dead player alive where it lies, with the health of a town revive; `false` = it is alive.
fn revive_in_place(player: &mut Player) -> bool {
    if !player.is_dead() {
        return false;
    }
    player.unit.life = Life::Alive;
    player.unit.health = player.unit.max_health;
    crate::posture::write(player, PlayerResHpType::PlayerUserStanding);
    true
}
