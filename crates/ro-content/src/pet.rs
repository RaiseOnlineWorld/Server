//! The pets (`content.pet`, `docs/data/tables/pet.md`): which NPC a pet item brings out. The NPC id is
//! the `SpawnSSid` of the pet's actor, from which the client takes its look
//! (`docs/phase-4/re-mount-pet.md` section 24).

use std::collections::BTreeMap;

use ro_util::{ItemId, NpcId};

/// One `content.pet` row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pet {
    /// `item_id` (Rise `ItemNum`): the pet item.
    pub item_id: ItemId,
    /// `npc_id` (Rise `PetID`): the NPC template of the pet's actor.
    pub npc_id: NpcId,
    /// `loot_radius` (Rise `Radius`), cm: finite and above zero (checked at load). Not used while
    /// every pet loots within one range (K238 (4)).
    pub loot_radius_cm: f32,
}

/// The pets by pet item.
#[derive(Debug, Clone, Default)]
pub struct PetTable {
    pets: BTreeMap<ItemId, Pet>,
}

impl PetTable {
    pub(crate) fn new(rows: Vec<Pet>) -> Self {
        Self {
            pets: rows.into_iter().map(|p| (p.item_id, p)).collect(),
        }
    }

    /// The pet of the item `item_id`, if the table holds it.
    pub fn get(&self, item_id: ItemId) -> Option<&Pet> {
        self.pets.get(&item_id)
    }

    /// The pets, in item order.
    pub fn iter(&self) -> impl Iterator<Item = &Pet> {
        self.pets.values()
    }

    /// Number of pet rows.
    pub fn len(&self) -> usize {
        self.pets.len()
    }

    /// `true` if no pet is loaded.
    pub fn is_empty(&self) -> bool {
        self.pets.is_empty()
    }
}

/// Whether a stored radius can be a distance: finite and above zero.
pub(crate) fn valid_radius(radius: f32) -> bool {
    radius.is_finite() && radius > 0.0
}
