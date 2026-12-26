//! The skill depot of the party list (Phase 6 Task 7): the icons of the members' buffs (`instance::party`).

use super::super::Instance;
use crate::party::PartyView;
use crate::party::wire::{self, PartyCall};
use crate::unit::PlayerId;

impl Instance {
    /// The buff of `magic` landed on the player `id`: in a party, its icon comes to the party list of the
    /// player and of the members here (`Client_SyncPartySkillDepot`, Phase 6 Task 7; the members elsewhere
    /// are not told, `guessed`).
    pub(in crate::instance) fn party_icon_on(&mut self, id: PlayerId, magic: ro_content::MagicId) {
        let Some(player_id) = self
            .players
            .get(id)
            .and_then(|placed| i32::try_from(placed.player.character.0).ok())
        else {
            return;
        };
        self.tell_party_call(id, &wire::depot(player_id, magic.0, false));
    }

    /// The running buffs of each member of `view` here, for the party list of a client that is shown the
    /// whole party (`Client_SyncAllPartySkillDepot`, one call per member that has one).
    pub(in crate::instance) fn depots_of(&self, view: &PartyView) -> Vec<PartyCall> {
        view.members
            .iter()
            .filter_map(|member| {
                let placed = self
                    .player_id(member.character)
                    .and_then(|id| self.players.get(id))?;
                let skills: Vec<i32> = placed.player.unit.buffs.iter().map(|b| b.magic.0).collect();
                (!skills.is_empty()).then(|| wire::depot_all(member.player_id, skills))
            })
            .collect()
    }
}
