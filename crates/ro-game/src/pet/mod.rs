//! The summoned pet as an actor of the world (plan Phase 4 Task 13, G-P4-83;
//! `docs/phase-4/re-mount-pet.md` section 24).
//!
//! **What the official server does** (40 pets of other players in the captures): the pet is a dynamic
//! actor of its own, `Pet_C`, a child of the spawned NPCs' class without a net field of its own. The
//! server opens it, answers the client's 0x03/0x05 request with an entry of unit type `UnitPet`, and
//! moves it with s2c 0x02/0x02; so the server decides where the pet walks and what it takes. The
//! owner's own client gets the actor as every other (the recording of 2026-12-22).
//!
//! - [`rules`]: where the pet goes next (follow, fetch a box, come back), pure.
//! - [`wire`]: what the pet writes about itself: its replicated state, its list entry, its movement.
//! - [`Pets`]: the pets out in an instance, at most one per player; memory only, changed in the apply
//!   phase only (`instance::pets`).

pub mod rules;
pub mod wire;

use std::collections::BTreeMap;
use std::time::Instant;

use glam::Vec3;
use ro_net_ue::NetGuid;
use ro_util::NpcId;

use crate::loot::LootBoxId;
use crate::npc::NpcNet;
use crate::unit::{ActorId, PlayerId};
use rules::Errand;

/// Identity of a pet inside its instance; never on the network, never reused: a pet that comes out
/// again is another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PetId {
    /// Its owner.
    pub owner: PlayerId,
    /// Its number.
    pub number: u64,
}

/// A pet out.
#[derive(Debug, Clone, PartialEq)]
pub struct Pet {
    /// Its identity.
    pub id: PetId,
    /// The name its entry carries: its owner's character name in angle brackets ([`label`]).
    pub label: String,
    /// The NetGUID of its owner's pawn (its `Instigator`, from which the client's `ReceiveBeginPlay`
    /// takes the owner: no connection opens the pet before that pawn); [`NetGuid::NULL`] without a UDP
    /// session.
    pub owner_pawn: NetGuid,
    /// The NPC template it is (`content.pet.npc_id`): its look and size.
    pub npc: NpcId,
    /// Its runtime actor id, of the players' range (the official ids of pets and players mix).
    pub actor_id: ActorId,
    /// Its NetGUIDs and its movement broadcast, as a spawned NPC's.
    pub net: NpcNet,
    /// Where it stands, cm (its capsule's centre).
    pub position: Vec3,
    /// Where it faces, degrees.
    pub yaw_deg: f32,
    /// How it moves, cm/s; `None` when it stands.
    pub velocity: Option<Vec3>,
    /// What it is doing.
    pub errand: Errand,
    /// The boxes it went for already: it goes once to each, so one it cannot empty (a full bag) does
    /// not hold it for ever.
    pub visited: Vec<LootBoxId>,
    /// When it last did something: its next step covers the time since.
    pub stepped_at: Instant,
}

/// The name a pet's entry carries: `<Owner>` (40 of 40 captured entries; the client's follow behaviour
/// finds the owner by the same tag, `docs/phase-4/re-mount-pet.md` section 16).
pub fn label(owner_name: &str) -> String {
    format!("<{owner_name}>")
}

/// The pets out in an instance.
#[derive(Debug, Default)]
pub struct Pets {
    by_owner: BTreeMap<PlayerId, Pet>,
    /// The owner by the pet's actor id: a client's request names it.
    by_actor_id: BTreeMap<u64, PlayerId>,
    /// The number of the last pet.
    last: u64,
}

impl Pets {
    /// The pet `id`, if it is still out.
    pub fn get(&self, id: PetId) -> Option<&Pet> {
        self.by_owner.get(&id.owner).filter(|pet| pet.id == id)
    }

    /// The pet `id`, to change (apply phase only).
    pub(crate) fn get_mut(&mut self, id: PetId) -> Option<&mut Pet> {
        self.by_owner.get_mut(&id.owner).filter(|pet| pet.id == id)
    }

    /// The pet of `owner`.
    pub fn of(&self, owner: PlayerId) -> Option<&Pet> {
        self.by_owner.get(&owner)
    }

    /// The pet whose runtime actor id is `actor_id`.
    pub fn by_actor_id(&self, actor_id: u64) -> Option<&Pet> {
        self.by_owner.get(self.by_actor_id.get(&actor_id)?)
    }

    /// The pets, in their owners' order.
    pub fn iter(&self) -> impl Iterator<Item = &Pet> {
        self.by_owner.values()
    }

    /// The pets, to change (apply phase only); an identity or an actor id must not change.
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut Pet> {
        self.by_owner.values_mut()
    }

    /// The identity of the next pet of `owner`.
    pub(crate) fn next_id(&mut self, owner: PlayerId) -> PetId {
        self.last = self.last.saturating_add(1);
        PetId {
            owner,
            number: self.last,
        }
    }

    /// Adds a pet; the owner's former one must be gone (apply phase only).
    pub(crate) fn insert(&mut self, pet: Pet) {
        self.by_actor_id.insert(pet.actor_id.get(), pet.id.owner);
        self.by_owner.insert(pet.id.owner, pet);
    }

    /// Removes the pet of `owner` (apply phase only).
    pub(crate) fn remove(&mut self, owner: PlayerId) -> Option<Pet> {
        let pet = self.by_owner.remove(&owner)?;
        self.by_actor_id.remove(&pet.actor_id.get());
        Some(pet)
    }
}
