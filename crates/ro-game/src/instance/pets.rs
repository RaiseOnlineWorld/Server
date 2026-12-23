//! The pets of an instance (plan Phase 4 Task 13, [`crate::pet`]): who has one out, where it walks and
//! what it takes.
//!
//! - **Out and back** ([`Instance::pet_out`], [`Instance::pet_back`]), with [`Effect::SetPet`]: a pet
//!   comes out behind its owner and goes when a pet's skill is cast again, its entry ends, or its owner
//!   leaves the instance (a zone or channel change, a logout).
//! - **A teleport of its owner inside the zone** takes it along ([`Instance::pet_teleports`]).
//! - **Each tick** ([`Instance::compute_pets`]): the rules ([`rules::next`]) propose one
//!   [`Effect::PetStep`]; a pet at rest proposes none.
//! - **What it may fetch**: the boxes its owner may loot now ([`eligible`]) within 60 m of
//!   the pet (K238), that still hold an entry the owner's auto-loot filter takes. Once per box.
//! - **No loot run** while the owner rides or is stealthed (ours: a run would show where a hidden
//!   player is); the pet still follows.
//! - **The take** waits for no request of the client (none came in the recording of 2026-12-22 while a
//!   pet was out). It is the owner's own pick-up, entry by entry ([`Instance::pick_up_box`]): the claims,
//!   the Exchanges, the room and the answers of a manual loot, so the pet never gets its owner more
//!   than its own looting would, and no entry is taken twice.

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::Content;
use ro_net_ue::NetGuid;
use ro_util::{ItemId, NpcId};

use super::ground::PLAYER_HALF_HEIGHT_CM;
use super::{Instance, InstancePlayer};
use crate::ai;
use crate::animal::{ride::ridden, skill_of};
use crate::effect::Effect;
use crate::loot::container::EntryState;
use crate::loot::filter::takes;
use crate::loot::{LootBox, LootBoxId, eligible};
use crate::pet::rules::{self, Act, Errand, Target};
use crate::pet::{Pet, PetId, Pets, label};
use crate::unit::{PlayerId, UnitRef};
use crate::zone::dynamic_actors::DynamicKind;

/// The most ticks one step covers: a pet whose instance ran late does not jump.
const STEP_TICKS: u32 = 2;

impl Instance {
    /// The pets out.
    pub fn pets(&self) -> &Pets {
        &self.pets
    }

    /// Compute: the next step of every pet.
    pub(super) fn compute_pets(&self, now: Instant, out: &mut Vec<Effect>) {
        for pet in self.pets.iter() {
            let owner = pet.id.owner;
            let Some(placed) = self.players.get(owner) else {
                continue;
            };
            let may_fetch = may_fetch(placed);
            let boxes = self
                .loot
                .boxes
                .values()
                .filter(|_| may_fetch)
                .filter(|bx| self.fetches(pet, placed, bx, now))
                .map(|bx| Target {
                    id: bx.id,
                    at: bx.position,
                });
            let (errand, act) = rules::next(
                pet.errand,
                pet.position,
                placed.player.unit.position,
                boxes,
                now,
            );
            // A pet at rest that keeps resting changes nothing, but for its owner's new pawn.
            let rests = act == Act::Stand && errand == pet.errand && pet.velocity.is_none();
            if !rests || pet.owner_pawn != pawn_of(placed) {
                out.push(Effect::PetStep {
                    pet: pet.id,
                    errand,
                    act,
                });
            }
        }
    }

    /// Whether `pet` of `placed` goes for `bx` at `now` (module documentation).
    fn fetches(&self, pet: &Pet, placed: &InstancePlayer, bx: &LootBox, now: Instant) -> bool {
        let (owner, player) = (pet.id.owner, &placed.player);
        rules::in_range(pet.position, bx.position)
            && !bx.is_expired(now)
            && !pet.visited.contains(&bx.id)
            && eligible(bx, owner, now)
            && bx.entries_for(owner).iter().any(|entry| {
                entry.state == EntryState::Available
                    && takes(player, entry.drop.item, &self.session.content)
            })
    }

    /// Apply of [`Effect::PetStep`].
    pub(super) fn step_pet(&mut self, id: PetId, errand: Errand, act: Act) {
        let Some(placed) = self.players.get(id.owner) else {
            return;
        };
        let (owner_at, owner_yaw) = (placed.player.unit.position, placed.player.unit.yaw_deg);
        let owner_pawn = pawn_of(placed);
        let Some(pet) = self.pets.get(id) else {
            return;
        };
        let (npc, from, facing, since) = (pet.npc, pet.position, pet.yaw_deg, pet.stepped_at);
        let now = self.tick_at;
        let (position, yaw_deg, velocity) = match act {
            Act::Stand | Act::Take(_) => (from, facing, None),
            Act::Place => (self.pet_spot(npc, owner_at, owner_yaw), owner_yaw, None),
            Act::Walk { to, speed_cm_s } => {
                let longest = self.budget.saturating_mul(STEP_TICKS);
                let dt = now.saturating_duration_since(since).min(longest);
                let next = self.npc_stepped(npc, from.z, ai::advance(from, to, speed_cm_s, dt));
                let yaw_deg = ai::heading_deg(from, next).unwrap_or(facing);
                (next, yaw_deg, velocity_of(from, next, dt))
            }
        };
        let Some(pet) = self.pets.get_mut(id) else {
            return;
        };
        pet.errand = errand;
        pet.owner_pawn = owner_pawn;
        pet.stepped_at = now;
        pet.position = position;
        pet.yaw_deg = yaw_deg;
        pet.velocity = velocity;
        if position != from {
            self.refile_dynamic(UnitRef::Pet(id));
        }
        if act == Act::Place {
            self.tell_pet_placed(id);
        }
        if let Act::Take(box_id) = act {
            self.pet_takes(id, box_id);
        }
    }

    /// The pet `id` reached the box `box_id`: its owner picks up what its filter takes. The entries
    /// are judged anew, and a run is over whatever they answer.
    fn pet_takes(&mut self, id: PetId, box_id: LootBoxId) {
        let live = &self.loot.boxes;
        if let Some(pet) = self.pets.get_mut(id) {
            // The boxes that are gone need no memory.
            pet.visited.retain(|seen| live.contains_key(seen));
            pet.visited.push(box_id);
        }
        // As the owner's first open of a box: its life starts again (the official box ends about 30 s
        // after the pet's pick-up, recording of 2026-12-22).
        let now = self.tick_at;
        if let Some(bx) = self.loot.boxes.get_mut(&box_id)
            && eligible(bx, id.owner, now)
        {
            bx.opened(id.owner, now);
        }
        if let Err(refusal) = self.pick_up_box(id.owner, box_id, "pet loot") {
            tracing::debug!(box_id = box_id.0, %refusal, "pet loot refused");
        }
    }

    /// The pet of the item `item` comes out for `owner`, whose former one goes. Nothing for an item
    /// whose NPC is not known ([`npc_of`]).
    pub(super) fn pet_out(&mut self, owner: PlayerId, item: ItemId) {
        self.pet_back(owner);
        let Some(npc) = npc_of(&self.session.content, item) else {
            tracing::warn!(
                item_id = item.0,
                "pet item without an NPC: no actor comes out"
            );
            return;
        };
        let Some(placed) = self.players.get(owner) else {
            return;
        };
        let unit = &placed.player.unit;
        let (at, yaw_deg) = (unit.position, unit.yaw_deg);
        let (label, owner_pawn) = (label(&placed.player.name), pawn_of(placed));
        let Ok(actor_id) = self.actor_ids.allocate() else {
            tracing::error!(
                npc_id = npc.0,
                "no actor id left for a pet: it does not come out"
            );
            return;
        };
        let id = self.pets.next_id(owner);
        let net = self.allocate_npc_net(npc, DynamicKind::Pet);
        let net_guid = net.net_guid.0;
        self.pets.insert(Pet {
            id,
            label,
            owner_pawn,
            npc,
            actor_id,
            net,
            position: self.pet_spot(npc, at, yaw_deg),
            yaw_deg,
            velocity: None,
            errand: Errand::Rest,
            visited: Vec::new(),
            stepped_at: self.tick_at,
        });
        self.file_dynamic(UnitRef::Pet(id));
        tracing::info!(
            npc_id = npc.0,
            actor_id = actor_id.get(),
            net_guid,
            "pet comes out"
        );
    }

    /// The pet of `owner`, if one is out, goes: its observers' channels close in this tick.
    pub(super) fn pet_back(&mut self, owner: PlayerId) {
        let Some(id) = self.pets.of(owner).map(|pet| pet.id) else {
            return;
        };
        self.unfile_dynamic(UnitRef::Pet(id));
        self.pets.remove(owner);
        tracing::debug!(pet = id.number, "pet goes");
    }

    /// Apply phase: `owner` teleported inside the zone, and its s2c 0x05 is queued: its pet is put where
    /// it stands now and rests (capture 2026-12-22, `docs/phase-4/re-mount-pet.md` section 24).
    pub(super) fn pet_teleports(&mut self, owner: PlayerId) {
        let Some(placed) = self.players.get(owner) else {
            return;
        };
        let (at, yaw_deg) = (placed.player.unit.position, placed.player.unit.yaw_deg);
        let Some(id) = self.pets.of(owner).map(|pet| pet.id) else {
            return;
        };
        if let Some(pet) = self.pets.get_mut(id) {
            pet.position = at;
            pet.yaw_deg = yaw_deg;
            pet.velocity = None;
            pet.errand = Errand::Rest;
        }
        self.refile_dynamic(UnitRef::Pet(id));
        self.tell_pet_placed(id);
    }

    /// s2c 0x05 about the pet `id`, which was put somewhere at once, to every player that sees it.
    fn tell_pet_placed(&mut self, id: PetId) {
        let Some(message) = self.pets.get(id).map(Pet::placed_record) else {
            return;
        };
        for viewer in self.observers_of(UnitRef::Pet(id)) {
            self.queue_tcp(viewer, message.clone());
        }
    }

    /// Where a pet of `npc` stands behind an owner at `at` who faces `yaw_deg`: on the ground there.
    fn pet_spot(&self, npc: NpcId, at: Vec3, yaw_deg: f32) -> Vec3 {
        let feet = at - Vec3::Z * PLAYER_HALF_HEIGHT_CM;
        self.npc_placed(npc, rules::behind_owner(feet, yaw_deg))
    }
}

/// The NPC of the pet item `item`: its own row of `content.pet`, else that of an item with the same
/// summon skill (guessed: 20 items have none, and the rows that share a skill name one NPC).
fn npc_of(content: &Content, item: ItemId) -> Option<NpcId> {
    if let Some(pet) = content.pets.get(item) {
        return Some(pet.npc_id);
    }
    let skill = skill_of(content, item)?;
    content
        .pets
        .iter()
        .find(|pet| skill_of(content, pet.item_id) == Some(skill))
        .map(|pet| pet.npc_id)
}

/// Whether the owner's state lets its pet go for boxes: alive, on foot and not stealthed.
fn may_fetch(owner: &InstancePlayer) -> bool {
    let player = &owner.player;
    !player.is_dead() && ridden(player).is_none() && player.unit.combat.stealth.is_none()
}

/// The NetGUID of a player's pawn; [`NetGuid::NULL`] before its UDP session has one.
fn pawn_of(placed: &InstancePlayer) -> NetGuid {
    placed.actor_ids().map_or(NetGuid::NULL, |ids| ids.pawn)
}

/// The velocity of a step, cm/s; `None` for one that covers no way or no time.
fn velocity_of(from: Vec3, to: Vec3, dt: Duration) -> Option<Vec3> {
    let seconds = dt.as_secs_f32();
    (to != from && seconds > 0.0).then(|| (to - from) / seconds)
}
