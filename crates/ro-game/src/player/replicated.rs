//! The player's replicated actors (R-ARCH-4): the PlayerController (`MMOPlayerController_C`), the
//! pawn (`ModularPlayerCharacter_C`) and the PlayerState (`MMOPlayerState_C`) are projections of
//! the [`Player`]. [`Player::replicate_into`] writes the projection into the generated `*Rep`
//! structs; it runs in the apply phase only, and a field changes (and is sent) only when its value
//! changed (`Rep::set`).
//!
//! The engine sends on an actor's open only the fields that differ from the class default object
//! (`FRepLayout` compares with the CDO shadow), so a field whose value is the default ("none", 0,
//! the empty name) is left unset until it first differs. Which fields the official open carries
//! for a player (prototype `data/pcap-actor-opens-walk.jsonl`, frames 1450–1484 of
//! `zone-20261204-141121-multi`): the roles on every actor; the PlayerController's PlayerState
//! and SpawnLocation; the pawn's Owner, Instigator, PlayerState, Controller, IRep and vitals; the
//! PlayerState's Owner and PlayerNamePrivate. The PlayerController's `Pawn` follows in a property
//! update once the pawn exists.
//!
//! Every other connection sees only the pawn, as a simulated proxy ([`Player::replicate_remote`],
//! Phase 2 Task 19): the open of the 49 remote pawns of `zone-20261204-141121-multi` carries the
//! roles, `Owner`, `Instigator`, `PlayerState`, `Controller`, `bProxyIsCharacterMovementActive`,
//! `ReplicatedMovementMode`, `IRep`, `hp`, `MaxHp` and the gear score, never `mana` or `MaxMana`
//! (`owner_only`, G-P2-18); the conditions of the class decide which fields a connection gets.

use super::Player;
use crate::zone::str_eq;
use ro_net_ue::NetGuid;
use ro_protocol::enums::{EMovementMode, ENetRole, MerchantState, PlayerResHpType};
use ro_protocol::rep::Rep;
use ro_protocol::udp::{MmoPlayerControllerCRep, MmoPlayerStateCRep, ModularPlayerCharacterCRep};
use ro_protocol::ue::{ObjectRef, Vector};
use ro_protocol::{FString, facts};

const _: () = assert!(
    str_eq(facts::UDP_PAWN_MOVEMENT_MODE, "MOVE_Walking"),
    "the remote pawn's ReplicatedMovementMode below is MOVE_Walking"
);

/// The NetGUIDs of a player's actors in the instance's NetGUID cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerActorIds {
    /// The PlayerController.
    pub controller: NetGuid,
    /// The pawn.
    pub pawn: NetGuid,
    /// The PlayerState.
    pub state: NetGuid,
}

/// The replicated state of a player's three actors.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerReplicated {
    /// The PlayerController.
    pub controller: MmoPlayerControllerCRep,
    /// The pawn.
    pub pawn: ModularPlayerCharacterCRep,
    /// The PlayerState.
    pub state: MmoPlayerStateCRep,
}

/// Sets `rep` to `value` unless the field never left its default and `value` is the default: the
/// engine does not send a field that equals the class default object. The CDO's values are not in
/// the catalog; its numeric defaults are assumed 0 (Rust `Default`), as no captured open carries a
/// 0 vital. A wrong assumption only delays a field until `ChangeAbilty` corrects the client.
fn set_unless_default<T: PartialEq + Default>(rep: &mut Rep<T>, value: T) {
    if rep.value().is_some() || value != T::default() {
        rep.set(value);
    }
}

fn object(guid: NetGuid) -> ObjectRef {
    ObjectRef::new(guid.0)
}

impl Player {
    /// Projects the player into its actors' replicated state (apply phase only, R-ARCH-4).
    ///
    /// Roles are the server's view (`Role` Authority, `RemoteRole` what the owning client gets:
    /// autonomous for the PlayerController and the pawn it possesses, simulated for the
    /// PlayerState; `AActor::SetReplicates`, `APawn::PossessedBy`, `APlayerState` defaults).
    pub fn replicate_into(&self, ids: &PlayerActorIds, rep: &mut PlayerReplicated) {
        let controller = &mut rep.controller;
        controller.remote_role.set(ENetRole::RoleAutonomousProxy);
        controller.role.set(ENetRole::RoleAuthority);
        controller.player_state.set(object(ids.state));
        controller.pawn.set(object(ids.pawn));
        controller.spawn_location.set(Vector {
            x: f64::from(self.spawn_location.x),
            y: f64::from(self.spawn_location.y),
            z: f64::from(self.spawn_location.z),
        });

        let pawn = &mut rep.pawn;
        pawn.remote_role.set(ENetRole::RoleAutonomousProxy);
        pawn.owner.set(object(ids.controller));
        pawn.role.set(ENetRole::RoleAuthority);
        pawn.instigator.set(object(ids.pawn));
        pawn.player_state.set(object(ids.state));
        pawn.controller.set(object(ids.controller));
        pawn.i_rep.set(self.actor_id.irep());
        set_unless_default(&mut pawn.hp, self.unit.health);
        set_unless_default(&mut pawn.max_hp, self.unit.max_health);
        set_unless_default(&mut pawn.mana, self.unit.mana);
        set_unless_default(&mut pawn.max_mana, self.unit.max_mana);
        set_unless_default(&mut pawn.m_total_gear_score, self.combat.gear_score);
        self.replicate_state(pawn);

        let state = &mut rep.state;
        state.remote_role.set(ENetRole::RoleSimulatedProxy);
        state.owner.set(object(ids.controller));
        state.role.set(ENetRole::RoleAuthority);
        if state.player_name_private.value().is_some() || !self.name.is_empty() {
            state.player_name_private.set(FString::new(&self.name));
        }
    }

    /// The stance and the stealth of the pawn, for every connection (Phase 4 Task 23; observed: the
    /// captured updates of `m_bResHpType` on the own and on other players' pawns, of
    /// `m_bInvisibilityType` on other players'). The sit key of the client works by the replicated
    /// stance (`ModularPlayerCharacter_C.MMOOturmaKalma`: 0 sits, 1 stands up), so it must follow
    /// every change the server makes. The dead stance is not replicated: none of the 407
    /// captured values is it, and the own death of the official session 2026-12-12 sent no update.
    fn replicate_state(&self, pawn: &mut ModularPlayerCharacterCRep) {
        let stance = match self.activity.posture {
            PlayerResHpType::PlayerUserDead => PlayerResHpType::PlayerUserStanding,
            stance => stance,
        };
        if pawn.m_b_res_hp_type.value().is_some() || stance != PlayerResHpType::PlayerUserStanding {
            pawn.m_b_res_hp_type.set(stance);
        }
        set_unless_default(&mut pawn.m_b_invisibility_type, self.invisibility_type());
        set_unless_default(&mut pawn.is_player_helper, self.display.is_player_helper);
        // The stall (Phase 6 Task 16a): who comes later reads it here, the multicast tells the others.
        let merchant = self.activity.merchant;
        if pawn.m_b_merchant_state.value().is_some() || merchant != MerchantState::MerchantStateNone
        {
            pawn.m_b_merchant_state.set(merchant);
        }
        let goods = pawn.pazar_preview_item.value();
        if goods.map_or(!self.stall_preview.is_empty(), |g| *g != self.stall_preview) {
            pawn.pazar_preview_item.set(self.stall_preview.clone());
        }
    }

    /// Projects the player's pawn as every other connection sees it (apply phase only, R-ARCH-4;
    /// Phase 2 Task 19): a simulated proxy (`RemoteRole` SimulatedProxy: the engine downgrades an
    /// autonomous proxy for a connection that does not own it, `UActorChannel::ReplicateActor`)
    /// with the movement fields of a simulated proxy (catalog facts `udp.pawn.*`). `Owner` and
    /// `Controller` name the controller, `PlayerState` the PlayerState; the viewer's connection
    /// opens neither (the client keeps them unmapped). The vitals are projected as for the owner;
    /// `mana` and `MaxMana` never reach another connection, their condition is `owner_only`.
    pub fn replicate_remote(&self, ids: &PlayerActorIds, pawn: &mut ModularPlayerCharacterCRep) {
        pawn.remote_role.set(ENetRole::RoleSimulatedProxy);
        pawn.owner.set(object(ids.controller));
        pawn.role.set(ENetRole::RoleAuthority);
        pawn.instigator.set(object(ids.pawn));
        pawn.player_state.set(object(ids.state));
        pawn.controller.set(object(ids.controller));
        pawn.b_proxy_is_character_movement_active
            .set(facts::UDP_PAWN_CHARACTER_MOVEMENT_ACTIVE);
        // `PackNetworkMovementMode` of a mode other than MOVE_Custom is the mode itself.
        pawn.replicated_movement_mode
            .set(u8::from(EMovementMode::MoveWalking));
        pawn.i_rep.set(self.actor_id.irep());
        set_unless_default(&mut pawn.hp, self.unit.health);
        set_unless_default(&mut pawn.max_hp, self.unit.max_health);
        set_unless_default(&mut pawn.mana, self.unit.mana);
        set_unless_default(&mut pawn.max_mana, self.unit.max_mana);
        set_unless_default(&mut pawn.m_total_gear_score, self.combat.gear_score);
        self.replicate_state(pawn);
    }
}
