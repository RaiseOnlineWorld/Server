//! The party target (Phase 6 Task 7, RE batch 17): a member names a monster it sees, and the party's members
//! here hear it (`instance::party`).

use ro_protocol::TcpMessage;

use super::super::Instance;
use super::REQUESTS_PER_WINDOW;
use crate::unit::{PlayerId, UnitRef};

/// The low half of an IRep, the part c2s 0x27/0x31 carries.
const LOW_32_BITS: i64 = 0xFFFF_FFFF;

impl Instance {
    /// c2s 0x27/0x31 of the player `id`: when a monster it sees has an IRep whose low 32 bits are `target_id`,
    /// the party's members here, the player among them, hear it verbatim as s2c 0x27/0x31 (RE batch 17). The
    /// frame's registry is taken as AIRep, the monsters (`guessed`): a player's pawn, an id no monster in view
    /// has, or a player in no party is refused with a log line. Counted with the party requests.
    pub(super) fn party_target(&mut self, id: PlayerId, target_id: i32) {
        let now = self.tick_at;
        let Some(character) = self.players.get(id).map(|placed| placed.player.character) else {
            return;
        };
        if self.parties.count_request(character, now) > REQUESTS_PER_WINDOW {
            return;
        }
        if self.parties.view_of(character).is_none() {
            tracing::debug!(character_id = character.0, "party target without a party");
            return;
        }
        let wanted = u32::from_ne_bytes(target_id.to_ne_bytes());
        let low = |irep: i64| u32::try_from(irep & LOW_32_BITS).ok();
        let seen = self
            .npcs
            .iter()
            .filter(|(_, npc)| low(npc.actor_id.irep()) == Some(wanted))
            .any(|(key, _)| self.observers_of(UnitRef::Npc(key)).contains(&id));
        if !seen {
            tracing::debug!(
                character_id = character.0,
                target_id,
                "party target that names no monster in view"
            );
            return;
        }
        let record = TcpMessage::PartyTargetSet(ro_protocol::tcp::PartyTargetSet { target_id });
        for member in self.party_members_here(character) {
            self.queue_tcp(member, record.clone());
        }
    }
}
