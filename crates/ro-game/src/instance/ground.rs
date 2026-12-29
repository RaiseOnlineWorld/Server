//! The ground under a spawned NPC (Phase 4 Task 4b; K178, K182, K185): where the instance's NPCs
//! stand on the walkable surface of their level (`docs/phase-4/ground-height.md` sections 7c and 8,
//! `docs/phase-4/re-ground-height.md` Q4-1..3).
//!
//! **Feet and location.** A unit's location is its capsule's centre: the surface it stands on plus
//! its half height. An NPC's is its template's `pawn_capsule_height`
//! ([`crate::npc::half_height_cm`], observed), a player's [`PLAYER_HALF_HEIGHT_CM`].
//!
//! **Two rules** ([`crate::nav::GroundHeight`]):
//! - a **placement** takes the highest layer at or below the feet's height plus the level's step,
//!   else the nearest. A GM's spawn and a skill's placement use it at their own point, from the
//!   surface the GM, or the unit whose place the NPC takes, stands on. A spawn and a respawn use it
//!   at the **slot's own point**, from the slot's Z (a slot marks the surface: the official
//!   `BP_SpawnerSlot_C` traces its point down, Q4-1); the spot drawn in the slot's radius is then a
//!   step away from that ground;
//! - a **step** (wander, chase, flee, the walk home) takes the layer nearest to the body's feet: a
//!   terrain that rises more than the level's step over a deeper layer does not drop the body, and a
//!   chase toward a player on a floor above does not lift it.
//!
//! **No data.** In a level without a grid, at a point outside it or over a cell without a layer, a
//! placed body's feet are at the placement's height (a spawned one's at its slot's ground, or at the
//! slot's Z when the slot has none) and a step keeps the height it blends toward the
//! goal's (`ai::advance`; guessed, registered in `docs/phase-3/guessed-values.md`).
//!
//! **Players (K306).** A player's own moves are never corrected to the ground. Every position the
//! server chooses for a player (a town return, a gate, a town revive, a zone or channel arrival, a
//! GM's move, a skill's warp) is put on the ground of the player's level by the rules of
//! `ro_content::ground` (`GroundGrids::player_placed`, `player_landing`, `player_stepped`;
//! `docs/phase-4/ground-height.md` section 9); [`Instance::player_level`] names that level.

use glam::Vec3;
use ro_content::GroundGrids;
use ro_util::NpcId;

use super::{Instance, InstanceView};
use crate::nav::GroundHeight;
use crate::unit::UnitRef;

/// A player's location above the surface it stands on, cm (observed; `ro_content::ground`).
pub use ro_content::ground::PLAYER_HALF_HEIGHT_CM;

/// The location of a player set down at a quest slot above the surface, cm. Observed 2026-12-22
/// (`docs/phase-5/re-slot-teleport.md`): 99.99 above three slots that lie on the ground, 96 to 107 above
/// the 200 cm grid in all nine landings.
const SET_DOWN_HEIGHT_CM: f32 = 100.0;

impl InstanceView<'_> {
    /// The height of `unit`'s location above the surface it stands on; 0 for a unit without a
    /// capsule of its own (a placed level actor, a loot box) or one that is gone.
    pub fn half_height_cm(&self, unit: UnitRef) -> f32 {
        match unit {
            UnitRef::Player(_) => PLAYER_HALF_HEIGHT_CM,
            UnitRef::Npc(key) => self
                .npc(key)
                .and_then(|npc| self.content().npcs.template(npc.template))
                .map_or(0.0, crate::npc::half_height_cm),
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => 0.0,
        }
    }
}

/// The height of the ground under `spot`, a random point drawn around `center`: the layer nearest to the
/// ground of `center`, since the spot keeps the centre's Z when it is drawn. The centre's own ground, or its Z,
/// where there is none. The one rule for monsters at their slots, players set down there and gathering nodes.
pub(super) fn ground_near(grids: &GroundGrids, level: &str, center: Vec3, spot: Vec3) -> f32 {
    let own = GroundHeight::ground_at(grids, level, center.x, center.y, center.z);
    let own = own.unwrap_or(center.z);
    GroundHeight::step_at(grids, level, spot.x, spot.y, own).unwrap_or(own)
}

impl Instance {
    /// The path of the level the instance runs, whose ground its NPCs stand on (Phase 4 audit C-7): the level
    /// its zone net was set up with, an event or rotation level too, else its zone's default level.
    pub(super) fn ground_level(&self) -> Option<&str> {
        self.player_level()
    }

    /// The path of the level the instance's players stand in (K306): the level its zone net was set
    /// up with (the one its town points come from), else its zone's default level.
    pub(crate) fn player_level(&self) -> Option<&str> {
        self.zone
            .as_deref()
            .map(|zone| zone.level_path.as_str())
            .or_else(|| {
                self.session
                    .content
                    .zones
                    .default_level(self.def.zone)
                    .map(|level| level.level_path.as_str())
            })
    }

    /// Where a player that arrives from another zone or channel stands (P9-466, K372 (4)): its stored
    /// location `stored`, which the instance it left drew for this level (a gate's arrival point, a
    /// GM's move) without this level's navmesh. A location the mesh accepts
    /// ([`crate::nav::NavValidator::is_walkable`]: within the agent's radius of it) keeps its place; one
    /// beside it is moved across onto it ([`crate::nav::onto_mesh`], the feet a player's half height
    /// below the location, within [`crate::nav::PROJECT_CM`]), then put on the layer under the new spot
    /// at the stored height ([`GroundGrids::player_placed`], K306). A location the mesh does not reach,
    /// or whose new spot has no ground, keeps its place.
    pub(super) fn player_arrival(&self, stored: Vec3) -> Vec3 {
        let feet = stored.z - PLAYER_HALF_HEIGHT_CM;
        if crate::nav::NavValidator::is_walkable(self.nav.as_ref(), stored.with_z(feet)) {
            return stored;
        }
        let spot = crate::nav::onto_mesh(self.nav.as_ref(), stored, feet);
        if spot == stored {
            return stored;
        }
        self.session
            .content
            .ground
            .player_placed(self.player_level(), spot)
            .unwrap_or(stored)
    }

    /// The half height of `template`'s bodies; 0 for an NPC without a template.
    pub(super) fn npc_half_height(&self, template: NpcId) -> f32 {
        let template = self.session.content.npcs.template(template);
        template.map_or(0.0, crate::npc::half_height_cm)
    }

    /// The location of a body of `template` placed with its feet at `feet`: on the ground under it,
    /// or at that very height without ground data.
    pub(super) fn npc_placed(&self, template: NpcId, feet: Vec3) -> Vec3 {
        let ground = self.ground_level().and_then(|level| {
            GroundHeight::ground_at(&self.session.content.ground, level, feet.x, feet.y, feet.z)
        });
        feet.with_z(ground.unwrap_or(feet.z) + self.npc_half_height(template))
    }

    /// The location of a body of `template` that spawns at `spot`, drawn in the radius of the slot
    /// (or the boss location) `slot`: on the layer under `spot` nearest to the slot's own ground. The
    /// spot keeps the slot's Z when it is drawn, so on a slope that Z says nothing about the spot's
    /// surface (fix round 2).
    pub(super) fn npc_spawned(&self, template: NpcId, slot: Vec3, spot: Vec3) -> Vec3 {
        self.on_slot_ground(self.npc_half_height(template), slot, spot)
    }

    /// The location of a player set down at `spot`, drawn near the slot `slot`: on the ground its monsters
    /// stand on (Phase 5 Task 18).
    pub(super) fn player_near_slot(&self, slot: Vec3, spot: Vec3) -> Vec3 {
        self.on_slot_ground(SET_DOWN_HEIGHT_CM, slot, spot)
    }

    /// `spot` at `half_height` above the layer under it nearest to the ground of `slot`. A spot the
    /// draw put beside the level's navmesh is first moved onto it (Phase 8 Task 18,
    /// [`crate::nav::onto_mesh`]), its feet at the slot's own ground.
    fn on_slot_ground(&self, half_height: f32, slot: Vec3, spot: Vec3) -> Vec3 {
        let grids = &self.session.content.ground;
        let level = self.ground_level();
        let slot_ground = level
            .and_then(|level| GroundHeight::ground_at(grids, level, slot.x, slot.y, slot.z))
            .unwrap_or(slot.z);
        let spot = crate::nav::onto_mesh(self.nav.as_ref(), spot, slot_ground);
        let ground = level.map_or(slot.z, |level| ground_near(grids, level, slot, spot));
        spot.with_z(ground + half_height)
    }

    /// The location of a body of `template` that walks from the height `from_z` to `to`: on the
    /// ground under `to` nearest to its feet; `to` itself without ground data.
    pub(super) fn npc_stepped(&self, template: NpcId, from_z: f32, to: Vec3) -> Vec3 {
        let half = self.npc_half_height(template);
        let ground = self.ground_level().and_then(|level| {
            GroundHeight::step_at(
                &self.session.content.ground,
                level,
                to.x,
                to.y,
                from_z - half,
            )
        });
        ground.map_or(to, |ground| to.with_z(ground + half))
    }
}
