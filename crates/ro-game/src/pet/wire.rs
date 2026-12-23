//! What a pet writes about itself (plan Phase 4 Task 13; R-PROTO-6;
//! `docs/phase-4/re-mount-pet.md` section 24): the replicated state of its actor, its entry of s2c
//! 0x03/0x05 and its movement s2c 0x02/0x02.
//!
//! **The state** (40 of 40 captured opens, 344 bits each): the roles, `Owner` and `Controller` (the
//! pet's own AI controller), `Instigator` (its owner's pawn, where a monster names itself),
//! `bProxyIsCharacterMovementActive`, `ReplicatedMovementMode` (walking), `IRep` (its actor id), `hp`
//! and `MaxHp` 6, `SpawnSSid` (its NPC id). Never `bHidden`, which a spawned NPC's open carries.
//! `Pet_C` owns no net field, so the class of the spawned NPCs writes the state.
//!
//! **The entry** (40 of 40): a monster's with unit type `UnitPet`, nation 0, level 50, HP 6 of 6,
//! mana 2000 of 2000 and the name `<Owner>`.

use ro_protocol::TcpMessage;
use ro_protocol::enums::{EMovementMode, ENetRole, Nation, UnitType};
use ro_protocol::facts;
use ro_protocol::tcp::{
    ActorInitTransform, ActorSpawnFullListEntries, ActorSpawnFullListEntriesCharacter,
    ActorSpawnFullListEntriesCharacterShortBody,
};
use ro_protocol::text::AnsiString;
use ro_protocol::udp::BpNpcBaseCRep;
use ro_protocol::ue::ObjectRef;

use super::Pet;
use crate::npc::broadcast::Body;
use crate::npc::tcp_out::{
    MONSTER_AI_HP_TURN, MONSTER_CLAN_ID, MONSTER_LIST_SELECTOR, MONSTER_LIST_TAIL_KIND, fact_u8,
};
use crate::player::correction::{IDENTITY_SCALE, yaw_quaternion};
use crate::zone::channel_info::{fact_i32, fact_u32};

/// The HP of a pet and their maximum (`tcp.actor.pet_max_hp`).
const MAX_HP: i32 = fact_i32(facts::TCP_ACTOR_PET_MAX_HP);
/// The mana of a pet and its maximum (`tcp.actor.pet_max_mana`).
const MAX_MANA: u32 = fact_u32(facts::TCP_ACTOR_PET_MAX_MANA);
/// The level of a pet (`tcp.actor.pet_level`).
const LEVEL: u8 = fact_u8(facts::TCP_ACTOR_PET_LEVEL);
/// The nation of a pet's entry (`tcp.actor.pet_nation`).
const NATION: u8 = fact_u8(facts::TCP_ACTOR_PET_NATION);
/// The selector of the pet's s2c 0x05 (`tcp.teleport.server_actor_selector`).
const PLACED_SELECTOR: u8 = fact_u8(facts::TCP_TELEPORT_SERVER_ACTOR_SELECTOR);
/// The box drop type of a pet's entry: it drops nothing (0 in every captured entry).
const BOX_DROP_TYPE: u8 = fact_u8(facts::TCP_ACTOR_MONSTER_BOX_DROP_TYPE_UNSET);

const _: () = assert!(
    facts::TCP_ACTOR_PET_MAX_HP > 0,
    "a pet that is out is alive"
);

/// Why a pet's entry could not be written: a server-side fault, logged at `error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PetEntryError {
    /// The owner's name is not ASCII.
    #[error("the owner's name is not ASCII")]
    Name,
    /// `tcp.actor.pet_nation` is no `Nation` value.
    #[error("tcp.actor.pet_nation is no Nation value")]
    Nation,
}

impl Pet {
    /// Writes the pet's replicated state into `rep` (R-ARCH-4; module documentation).
    pub fn replicate(&self, rep: &mut BpNpcBaseCRep) {
        let controller = ObjectRef::new(self.net.controller.0);
        rep.remote_role.set(ENetRole::RoleSimulatedProxy);
        rep.role.set(ENetRole::RoleAuthority);
        rep.owner.set(controller.clone());
        rep.controller.set(controller);
        rep.b_proxy_is_character_movement_active
            .set(facts::UDP_NPC_CHARACTER_MOVEMENT_ACTIVE);
        rep.replicated_movement_mode
            .set(u8::from(EMovementMode::MoveWalking));
        rep.i_rep.set(self.actor_id.irep());
        rep.hp.set(MAX_HP);
        rep.max_hp.set(MAX_HP);
        rep.spawn_s_sid.set(self.npc.0);
        rep.instigator.set(ObjectRef::new(self.owner_pawn.0));
    }

    /// The pet's entry of s2c 0x03/0x05 (module documentation).
    ///
    /// # Errors
    /// [`PetEntryError`].
    pub fn spawn_list_entry(&self) -> Result<ActorSpawnFullListEntries, PetEntryError> {
        let max_hp = MAX_HP.unsigned_abs();
        Ok(ActorSpawnFullListEntries {
            selector: MONSTER_LIST_SELECTOR,
            actor_id: self.actor_id.get(),
            character: ActorSpawnFullListEntriesCharacter {
                max_hp,
                hp: max_hp,
                mana: MAX_MANA,
                max_mana: MAX_MANA,
                nation: Nation::try_from(NATION).map_err(|_| PetEntryError::Nation)?,
                unit_type: UnitType::UnitPet,
                full_body: None,
                short_body: Some(ActorSpawnFullListEntriesCharacterShortBody {
                    player_name: AnsiString::from_ascii(&self.label).ok_or(PetEntryError::Name)?,
                    level: LEVEL,
                    box_drop_type: BOX_DROP_TYPE,
                    ai_hp_turn: MONSTER_AI_HP_TURN,
                    max_hp,
                    hp: max_hp,
                    clan_id: MONSTER_CLAN_ID,
                }),
            },
            inner_sub: MONSTER_LIST_TAIL_KIND,
            post_state_value: None,
            post_state_byte: None,
            actor_name: Some(Vec::new()),
        })
    }

    /// s2c 0x05 `actor_init_transform` that puts the pet where it stands now, after its owner's teleport
    /// (`tcp.teleport.server_actor_selector`): the record of a teleported player, about the pet.
    pub fn placed_record(&self) -> TcpMessage {
        let (rotation_x, rotation_y, rotation_z, rotation_w) = yaw_quaternion(self.yaw_deg);
        TcpMessage::ActorInitTransform(ActorInitTransform {
            actor_kind: PLACED_SELECTOR,
            actor_id: self.actor_id.get(),
            location_x: f64::from(self.position.x),
            location_y: f64::from(self.position.y),
            location_z: f64::from(self.position.z),
            rotation_x,
            rotation_y,
            rotation_z,
            rotation_w,
            scale_x: IDENTITY_SCALE,
            scale_y: IDENTITY_SCALE,
            scale_z: IDENTITY_SCALE,
        })
    }

    /// The pet as its movement state writes it: the actor kind of the monsters ("pets move with kind 1
    /// too", `tcp.position_broadcast.actor_kind_monster`).
    pub(crate) fn body(&self) -> Body {
        Body {
            actor_id: self.actor_id,
            position: self.position,
            yaw_deg: self.yaw_deg,
            velocity: self.velocity,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use std::time::Instant;

    use glam::Vec3;
    use ro_net_ue::NetGuid;
    use ro_protocol::udp;
    use ro_util::NpcId;

    use super::*;
    use crate::npc::NpcNet;
    use crate::pet::rules::Errand;
    use crate::pet::{PetId, label};
    use crate::unit::{ActorId, PlayerId};

    /// A pet (its records against the official ones: `npc_wire_golden`).
    fn a_pet() -> Pet {
        Pet {
            id: PetId {
                owner: PlayerId::default(),
                number: 1,
            },
            label: label("Owner"),
            owner_pawn: NetGuid(46_000),
            npc: NpcId(100_211),
            actor_id: ActorId::new(2048).unwrap(),
            net: NpcNet {
                net_guid: NetGuid(46_886),
                ..NpcNet::default()
            },
            position: Vec3::ZERO,
            yaw_deg: 0.0,
            velocity: None,
            errand: Errand::Rest,
            visited: Vec::new(),
            stepped_at: Instant::now(),
        }
    }

    #[test]
    fn an_owner_whose_name_does_not_fit_the_wire_gets_no_entry() {
        let mut pet = a_pet();
        pet.label = label("\u{11e}");
        assert_eq!(pet.spawn_list_entry(), Err(PetEntryError::Name));
    }

    #[test]
    fn the_pet_class_has_the_net_cache_of_the_class_that_writes_it() {
        assert_eq!(udp::PET_C.checksum, udp::BP_NPC_BASE_C.checksum);
        assert!(udp::PET_C.checksum.is_some());
        assert_ne!(udp::PET_C.path, udp::BP_NPC_BASE_C.path);
    }
}
