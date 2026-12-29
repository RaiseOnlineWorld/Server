//! The party target (Phase 6 Task 7, RE batch 17): a member names a monster it sees, and the party's members
//! here hear it (`instance::party`). It stays an echo inside the instance (K353 (1), P9-405): World keeps no
//! target, so a member elsewhere or one that joins later does not see it, and nothing clears it.
//!
//! The assistant's side (Phase 9, K383): a party leader's `SetParytTargetServer` goes to the members here as
//! s2c 0x08/0x07 ([`Instance::helper_party_target`]).

use ro_protocol::TcpMessage;
use ro_protocol::ue::ObjectRef;
use ro_util::CharacterId;

use super::super::Instance;
use crate::party::wire;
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
        if !self.party_request_allowed(character, now, "party targets too fast") {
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
    /// `SetParytTargetServer` of the player `id`'s assistant, naming the object `net_guid`
    /// ([`crate::helper::HelperRpc::PartyTarget`]): when the player leads a party and the object is a living
    /// monster it sees, every member of its party here, the leader among them, hears s2c 0x08/0x07 with the
    /// monster's IRep (the official body `0x1456B6B80` and its writer `0x1457C4AE0`, which returns for a sender
    /// that does not lead; catalog `tcp/opcodes/other.toml`). A sender in no party or that does not lead, a
    /// player's pawn, a dead monster or one out of its view sends nothing (a log line; the client's assistant
    /// sends it whatever its party). Counted with the party requests.
    pub(in crate::instance) fn helper_party_target(&mut self, id: PlayerId, net_guid: u64) {
        let now = self.tick_at;
        let Some(character) = self.players.get(id).map(|placed| placed.player.character) else {
            return;
        };
        let Some(view) = self.parties.view_of(character) else {
            tracing::debug!(
                character_id = character.0,
                "assistant party target without a party"
            );
            return;
        };
        if view.leader != character {
            tracing::debug!(
                character_id = character.0,
                "assistant party target of a member that does not lead"
            );
            return;
        }
        let members: Vec<(CharacterId, i32)> = view
            .members
            .iter()
            .map(|member| (member.character, member.player_id))
            .collect();
        if !self.party_request_allowed(character, now, "assistant party targets too fast") {
            return;
        }
        let Some(irep) = self.living_monster_seen_by(id, net_guid) else {
            tracing::debug!(
                character_id = character.0,
                net_guid,
                "assistant party target that names no living monster in view"
            );
            return;
        };
        for (member, player_id) in members {
            let Some(to) = self
                .player_id(member)
                .filter(|to| self.players.get(*to).is_some_and(super::takes_part_here))
            else {
                continue;
            };
            self.queue_tcp(to, wire::helper_target(player_id, irep));
        }
    }

    /// The IRep of the living monster whose dynamic NetGUID is `net_guid` when the player `id` sees it.
    fn living_monster_seen_by(&self, id: PlayerId, net_guid: u64) -> Option<u64> {
        let Some(UnitRef::Npc(key)) = self.unit_of_object(&ObjectRef::new(net_guid)) else {
            return None;
        };
        let npc = self.npcs.get(key).filter(|npc| npc.is_alive())?;
        if !self.observers_of(UnitRef::Npc(key)).contains(&id) {
            return None;
        }
        u64::try_from(npc.actor_id.irep()).ok()
    }
}
