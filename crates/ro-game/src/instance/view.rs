//! The read-only view of an instance that compute-phase systems receive (plan Phase 3 Task 18):
//! players, spawned NPCs, the level's placed actors, the interest grid and the content. Phase 2's
//! systems read `&Instance` ([`super::System::run`]); the view wraps that same shared borrow and
//! exposes only reads, so the AI, combat and event systems of Phase 3 cannot change state outside
//! the apply phase (R-ARCH-2).

use super::{Instance, InstanceDef, InstancePlayer};
use crate::interest::InterestGrid;
use crate::nav::NavValidator;
use crate::npc::{Npc, NpcArena, NpcKey, SpawnManager};
use crate::unit::{PlayerId, Unit, UnitRef};
use crate::zone::world_actors::ZoneNet;
use ro_content::Content;

/// A read-only view of one instance (see the module documentation).
#[derive(Clone, Copy)]
pub struct InstanceView<'a> {
    instance: &'a Instance,
}

impl std::fmt::Debug for InstanceView<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstanceView")
            .field("instance_id", &self.instance.id().0)
            .finish_non_exhaustive()
    }
}

impl<'a> InstanceView<'a> {
    /// What the instance is a copy of (zone, channel).
    pub fn def(&self) -> &'a InstanceDef {
        &self.instance.def
    }

    /// The navigation of the instance's level (K18, Phase 8 Task 18).
    pub fn nav(&self) -> &'a dyn NavValidator {
        self.instance.nav.as_ref()
    }

    /// The static content.
    pub fn content(&self) -> &'a Content {
        self.instance.content()
    }

    /// The kingdom's tax a character of `buyer` pays on a purchase from an NPC here (WP-2.2): its own king's in its
    /// kingdom and in Hagard, as the ranking service last told it.
    pub fn kingdom_tax(
        &self,
        buyer: ro_content::Nation,
    ) -> crate::world::ranking::kingdom::TaxRate {
        self.instance
            .kingdom_board()
            .tax_for(buyer, self.instance.def.zone)
    }

    /// The players with their arena keys.
    pub fn players(&self) -> impl Iterator<Item = (PlayerId, &'a InstancePlayer)> {
        self.instance.players.iter()
    }

    /// A player by its arena key.
    pub fn player(&self, id: PlayerId) -> Option<&'a InstancePlayer> {
        self.instance.players.get(id)
    }

    /// The members of the party of `character` that play in this instance, itself among them, the
    /// longest-standing first (Phase 6 Task 7b); empty without a party.
    pub fn party_members_here(&self, character: ro_util::CharacterId) -> Vec<PlayerId> {
        self.instance.party_members_here(character)
    }

    /// The spawned NPCs.
    pub fn npcs(&self) -> &'a NpcArena {
        &self.instance.npcs
    }

    /// A spawned NPC by its arena key; `None` for a stale key.
    pub fn npc(&self, key: NpcKey) -> Option<&'a Npc> {
        self.instance.npcs.get(key)
    }

    /// The unit behind a reference, if it still exists.
    pub fn unit(&self, unit: UnitRef) -> Option<&'a Unit> {
        self.instance.unit(unit)
    }

    /// The spawn schedule.
    pub fn spawns(&self) -> &'a SpawnManager {
        &self.instance.spawns
    }

    /// The world replication state with the level's placed actors, if set up.
    pub fn zone(&self) -> Option<&'a ZoneNet> {
        self.instance.zone()
    }

    /// The path of the level the instance runs (K306, Phase 4 audit C-7): the level its zone net was set up
    /// with, an event or rotation level too, else its zone's default level.
    pub fn level_path(&self) -> Option<&'a str> {
        self.instance.player_level()
    }

    /// The interest grid of the players and placed actors, while interest management is on.
    pub fn interest_grid(&self) -> Option<&'a InterestGrid> {
        self.instance.interest.as_deref().map(|i| i.grid())
    }

    /// The instance's clock as Unix seconds (Phase 4 Task 13: the end of a registered mount or pet).
    pub fn unix_s(&self) -> i64 {
        self.instance.unix_s()
    }

    /// Whether a punishment of the player `id` forbids `action` now (Phase 8 Task 19; in memory, K171).
    pub fn forbids_action(
        &self,
        id: PlayerId,
        action: crate::punished_action::PunishedAction,
    ) -> bool {
        self.instance.forbids_action(id, action)
    }

    /// Whether the player `id` may not cast or be brought by a Summoning Scroll now
    /// ([`super::Instance::forbids_party_summon`]).
    pub fn forbids_party_summon(&self, id: PlayerId) -> bool {
        self.instance.forbids_party_summon(id)
    }

    /// Whether the Five Clan fight running here refuses the skill `magic` (P11-101).
    pub fn five_clan_refuses(&self, magic: ro_content::MagicId) -> bool {
        self.instance.five_clan_refuses(magic)
    }

    /// Who may fight whom here now, by nation: the zone's rule with the running events on top (Phase 7
    /// Task 6).
    pub fn zone_rules(&self) -> crate::combat::target::ZoneRules {
        self.instance.event_rules().zone
    }

    /// The live placed actors of type-18 skills (Task 31).
    pub fn skill_actors(&self) -> &'a crate::magic::type18::SkillActors {
        &self.instance.skill_actors
    }
}

impl Instance {
    /// The read-only view compute-phase systems read.
    pub fn view(&self) -> InstanceView<'_> {
        InstanceView { instance: self }
    }
}
