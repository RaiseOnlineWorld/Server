//! The castle lever (P11-100, RE 2e2d35b8d, `docs/phase-11/re-p11-100-castle-lever-objetrigger.md` on phase-4-item):
//! the holder's F at a lever of `L_CastleDefenceWar` reaches the server as the generic world-object trigger
//! `MMOPlayerController_C.ServerRecvObjeTrigger(TriggerActor = the door)`, the same request as Dragon's Lair's gate
//! (`instance/dungeon.rs` `use_object`). A trigger that names the placed door of a castle gate (its body's static
//! NetGUID, CW-DOOR) toggles that gate when the user may (alive, not leaving, within the lever's reach, of the clan
//! that holds the castle in a war running here: [`crate::event::castle_war::gates`]); the door tells the clients
//! (`DoorStatus`). Every refusal answers `Client_ObjectEventLogMessage` and changes nothing.

use ro_util::{CharacterId, ClanId};

use super::super::Instance;
use crate::event::castle_war::gates::{GateRefusal, LeverRefusal, within_reach};
use crate::npc::NpcKey;
use crate::unit::PlayerId;

impl Instance {
    /// The castle gate whose placed door has the NetGUID `net_guid`; `None` for any other actor.
    pub(in crate::instance) fn castle_gate_of(&self, net_guid: u64) -> Option<NpcKey> {
        self.npcs
            .iter()
            .find(|(_, npc)| npc.net.gate.is_some() && npc.net.net_guid.0 == net_guid)
            .map(|(key, _)| key)
    }

    /// The player `id` pressed the lever of the castle gate `gate`: checked, then toggled.
    pub(in crate::instance) fn press_castle_lever(
        &mut self,
        id: PlayerId,
        character: CharacterId,
        gate: NpcKey,
    ) {
        let toggled = self.lever_user(id, gate).and_then(|clan| {
            self.toggle_castle_gate(gate, clan)
                .map_err(LeverRefusal::Gate)
        });
        match toggled {
            Ok(is_open) => {
                tracing::info!(
                    character_id = character.0,
                    is_open,
                    "castle gate toggled by its lever"
                );
            }
            Err(refusal) => {
                tracing::info!(character_id = character.0, %refusal, "castle lever press refused");
                self.object_error(id, Some(refusal.code()));
            }
        }
    }

    /// The clan of the player `id` when it may press the lever of `gate` now.
    fn lever_user(&self, id: PlayerId, gate: NpcKey) -> Result<Option<ClanId>, LeverRefusal> {
        let placed = self.players.get(id).ok_or(LeverRefusal::BusyOrDead)?;
        if placed.player.is_dead() || placed.is_leaving() || placed.transfer.is_some() {
            return Err(LeverRefusal::BusyOrDead);
        }
        let door = self
            .npcs
            .get(gate)
            .map(|npc| npc.unit.position)
            .ok_or(LeverRefusal::Gate(GateRefusal::NoGate))?;
        if !within_reach(placed.player.unit.position, door) {
            return Err(LeverRefusal::TooFar);
        }
        Ok(placed.player.clan.as_ref().map(|tag| tag.id))
    }
}
