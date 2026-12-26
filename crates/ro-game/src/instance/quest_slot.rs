//! `Server_TeleportQuestSlot` in the instance (Phase 5 Task 18, [`crate::quest::slot_teleport`]; apply
//! phase): the checks, the price in one Exchange, and the teleport once that committed.
//!
//! **Paid, then moved.** While the Exchange waits the player is busy, so a second request in the same tick
//! pays nothing. An outcome that is not known takes the player off (K145): it stands where it stood, and at
//! most one item is gone. A player who died or began a zone transfer in between stays where it is, and the
//! item is used up (`guessed`; the official server does both at once).
//!
//! **The cooldown** starts with the teleport, as in the official body, and ends with the stay in the
//! instance, as the official one ends with the pawn.

use std::sync::Arc;

use ro_content::placement::random_point_within;
use ro_protocol::TcpMessage;
use ro_util::QuestId;

use super::Instance;
use crate::item::TxnNotice;
use crate::item::service::admitted;
use crate::movement::Placement;
use crate::quest::slot_teleport::{SPREAD_CM, SlotRefusal, SlotTrip, plan};
use crate::teleport::{TeleportKind, random_yaw, teleport_within_zone};
use crate::unit::{PlayerId, UnitRef};

impl Instance {
    /// Player `id` asks to be taken to the task `task` of `quest`, to `monster` (0 for a bring task).
    pub(super) fn teleport_to_slot(
        &mut self,
        id: PlayerId,
        quest: QuestId,
        task: i32,
        monster: i32,
    ) {
        let content = Arc::clone(&self.session.content);
        let now = self.tick_at;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        let wait = placed
            .slot_teleport_ready_at
            .map(|ready| ready.saturating_duration_since(now))
            .filter(|left| !left.is_zero());
        if let Some(left) = wait {
            let line = placed.player.slot_teleport_wait(left);
            self.queue_tcp(id, TcpMessage::WriteLogFromServer(line));
            return;
        }
        let slots = self
            .ground_level()
            .map_or(&[][..], |level| content.spawns.named_slots(level));
        let wall = self.quest_time();
        let planned = match (content.quests.quest(quest), wall) {
            _ if admitted(placed, now).is_err() => Err(SlotRefusal::NotNow),
            (Some(quest), Some(wall)) => plan(
                &placed.player,
                quest,
                (task, monster),
                slots,
                &content,
                wall,
            ),
            (Some(_), None) => Err(SlotRefusal::NotNow),
            (None, _) => Err(SlotRefusal::Impossible),
        };
        match planned {
            Ok(planned) => {
                self.service_started(id);
                match planned.txn {
                    Some(txn) => {
                        self.start_noticed_txn(id, txn, TxnNotice::SlotTeleport(planned.trip));
                    }
                    None => self.slot_trip(id, &planned.trip),
                }
            }
            Err(refusal) => {
                tracing::debug!(
                    character_id = character.0,
                    quest_id = quest.0,
                    task,
                    monster,
                    ?refusal,
                    "quest slot teleport refused"
                );
                if refusal == SlotRefusal::Impossible {
                    self.record_violation(&super::tick::client_violation(
                        character,
                        "quest slot teleport the client never offers",
                    ));
                }
                self.service_line(id, &refusal.text(), false);
            }
        }
    }

    /// The paid teleport: to a spot at the slot, on its ground, facing anywhere.
    pub(super) fn slot_trip(&mut self, id: PlayerId, trip: &SlotTrip) {
        let content = Arc::clone(&self.session.content);
        let now = self.tick_at;
        let slot = self
            .ground_level()
            .and_then(|level| content.spawns.named_slots(level).get(trip.slot));
        let (Some(slot), Some(placed)) = (slot, self.players.get(id)) else {
            return;
        };
        let character = placed.player.character;
        if placed.player.is_dead() || placed.transfer_pending() || placed.is_leaving() {
            tracing::info!(
                character_id = character.0,
                "quest slot teleport paid, but the player died or left meanwhile"
            );
            return;
        }
        let spot = random_point_within(slot.location_cm, SPREAD_CM, &mut self.rng);
        let spot = self.player_near_slot(slot.location_cm, spot);
        if let Some(placed) = self.players.get_mut(id) {
            placed.slot_teleport_ready_at = now.checked_add(trip.cooldown);
        }
        tracing::info!(character_id = character.0, slot = %slot.name, "teleported to a quest slot");
        let unit = UnitRef::Player(id);
        let to = Placement {
            position: spot,
            yaw_deg: Some(random_yaw(&mut self.rng)),
        };
        for effect in teleport_within_zone(unit, to, TeleportKind::QuestSlot, now) {
            self.apply_effect(effect);
        }
    }
}
