//! The UDP side of a spawned NPC (plan Phase 3 Task 20): its dynamic actor `BP_NPC_Base_C`, the
//! NetGUIDs of the actor and of its AI controller, and the replicated state the NPC writes from its
//! canonical [`Unit`](crate::unit::Unit) (R-ARCH-4, R-PROTO-6).
//!
//! **The class and its fields.** A spawned NPC is an actor of `BP_NPC_Base_C`, a dynamic actor
//! (`bNetLoadOnClient` false, `docs/phase-3/blockers.md` R3-05): it is opened with spawn
//! information and closed by a plain close bunch. The class net cache of its child
//! `NPC_C` begins with its own (Task 17), so the catalog row of `BP_NPC_Base_C` holds the first of
//! `NPC_C`'s fields and handles; its RPCs are `NPC_C`'s records written with the shared field
//! index (G-P3-36, [`RPC_NET_CACHE_CLASS`]).
//!
//! **What the open carries** (the 120 captured opens of the official session 2026-12-12,
//! `tests/golden/2026-12-04/phase3/official/udp-opens.jsonl`): `bHidden`, the roles, `Owner` and
//! `Controller` (its AI controller), `Instigator` (the NPC itself),
//! `bProxyIsCharacterMovementActive`, `ReplicatedMovementMode` (walking), `IRep` (its actor id),
//! `hp` (its current HP: 0 on a corpse), `MaxHp` and `SpawnSSid` (its NPC id); never
//! `ReplicatedMovement`, `mana` or `MaxMana`. The engine sends every property that changed since the
//! actor spawned, so `bHidden` false is in every open: the NPC sets it at its spawn. 70 of the 120
//! opens also carry `RemoteViewPitch16` (0 in all) and 14 `IsNpcSleep` (false in all): what sets
//! them on the official server (the AI controller's aim, the sleep of a monster without players,
//! `docs/phase-3/hdko-npc-ai.md` O-6) is not known, so they are never set (R-PROTO-1).
//!
//! **What changes later** (the property updates on the monster channels of the same session, Task
//! 20's walk): `hp` after every hit and every regeneration tick (the carrier of a monster's HP to
//! its observers between hits); `hp` 0 at the death, the channel open; `bHidden` true when the
//! corpse time ends, the channel still open; `bHidden` false and `hp` the maximum in one update at
//! the respawn, on the same channel and NetGUID (the new placement goes out as the NPC's movement
//! state, [`crate::npc::broadcast`]). The NPC writes these from its state at every projection; the
//! session sends what changed at the class's `NetUpdateFrequency`.

use ro_net_ue::netguid::{NetGuidError, NetworkChecksum};
use ro_net_ue::{NetGuid, NetGuidCache};
use ro_protocol::enums::{EMovementMode, ENetRole};
use ro_protocol::facts;
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::{self, BpNpcBaseCRep};
use ro_protocol::ue::ObjectRef;

use super::arena::{Npc, NpcLife};
use super::broadcast::MoveBroadcast;

/// The class net cache whose RPC records a spawned NPC's channel carries (G-P3-36, decided by Task
/// 20): `NPC_C`'s records with the cache size of `BP_NPC_Base_C`. The cache of `NPC_C` begins with
/// the whole cache of its parent, so an RPC on a monster channel has the field index of the `NPC_C`
/// record of the same name; the catalog keeps the RPCs once, under `NPC_C`. The size is the actor's
/// own, because it bounds the index on the wire: in client build 2026-12-04 `NPC_C` owned no net
/// field and both had 187, in 2026-12-17 it owns six (203 against 197). The first writer is Task 26's
/// `DeathNotify`.
pub const RPC_NET_CACHE_CLASS: &ClassInfo = &ClassInfo {
    net_field_count: udp::BP_NPC_BASE_C.net_field_count,
    ..udp::NPC_C
};

/// The class of a spawned NPC's actor.
pub const NPC_ACTOR_CLASS: &ClassInfo = &udp::BP_NPC_BASE_C;

/// The replication state of a spawned NPC: its NetGUIDs, allocated once per body (the respawn
/// reuses the actor and its NetGUID, `docs/phase-3/blockers.md` R3-08), and where its movement
/// broadcast stands.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NpcNet {
    /// The actor's dynamic NetGUID; [`NetGuid::NULL`] in an instance without a world, which
    /// replicates nothing.
    pub net_guid: NetGuid,
    /// The NetGUID of its AI controller, which its `Owner` and `Controller` name: a dynamic object
    /// the server never exports (a controller is relevant to its owning connection only), so the
    /// client keeps the reference unmapped, as with the official server (the captured opens name
    /// the NetGUID after the actor's, never exported).
    pub controller: NetGuid,
    /// The NetGUID of its default sub-object `BehaviorComponent`, a sub-object of the dynamic actor
    /// exported by name with the actor as its outer: every captured open (579 of 579) carries its
    /// empty content block after the actor's properties, as a placed `NPC_C`'s open does.
    pub behavior: NetGuid,
    /// Its movement broadcast (s2c 0x02/0x02).
    pub(crate) moves: MoveBroadcast,
}

impl NpcNet {
    /// The NetGUIDs of a new body from the instance's cache: the actor, its controller, then its
    /// `BehaviorComponent` (the captured opens: actor 1322, controller 1324, sub-object 1326).
    ///
    /// # Errors
    /// [`NetGuidError`] when the cache has no NetGUID left or does not know the behaviour
    /// component's class.
    pub(crate) fn allocate(
        cache: &mut NetGuidCache,
        behavior_class: &'static ClassInfo,
    ) -> Result<Self, NetGuidError> {
        let net_guid = cache.assign_dynamic()?;
        let controller = cache.assign_dynamic()?;
        let behavior = cache.assign_dynamic_subobject(
            net_guid,
            facts::UDP_NPC_BEHAVIOR_COMPONENT_NAME,
            NetworkChecksum::Class(behavior_class),
        )?;
        Ok(Self {
            net_guid,
            controller,
            behavior,
            moves: MoveBroadcast::default(),
        })
    }

    /// Whether the NPC is replicated (it has a NetGUID).
    pub fn is_replicated(&self) -> bool {
        self.net_guid.is_dynamic()
    }
}

/// What an NPC plays for its observers ([`crate::effect::Effect::NpcAnimation`]), written as its
/// s2c 0x26 `ai_play_montage` ([`Npc::animation_record`]). A task that ties another event to a
/// settled record adds its kind: the captures show the montage of a monster's basic swing only
/// (G-P3-70, `docs/phase-3/task-g-p3-70-montage.md`); no skill, ranged or death montage, and no
/// animation of an NPC that Task 20 owns (`docs/phase-3/hdko-npc-ai.md` §7.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NpcAnimationKind {
    /// A basic attack swing: montage type `tcp.ai_play_montage.type_basic_attack`, the variant an
    /// index into its type's AttackMelee montage list, below the list's length
    /// (`ro_content::AiProfile::melee_attack_montage_count`).
    BasicAttack {
        /// The montage index drawn for the swing ([`Npc::draw_basic_attack_variant`]).
        variant: i32,
    },
}

impl Npc {
    /// Writes the NPC's replicated state into `rep` (R-ARCH-4): the class's roles, its AI
    /// controller as `Owner` and `Controller`, itself as `Instigator`, the movement facts of the
    /// catalog (`udp.npc.*`), its actor id, its HP and maximum HP, its NPC id, and `bHidden` while
    /// its corpse is gone and it waits for its respawn (see the module documentation). A field
    /// that did not change keeps its version, so only changes are sent again.
    pub fn replicate(&self, rep: &mut BpNpcBaseCRep) {
        rep.remote_role.set(ENetRole::RoleSimulatedProxy);
        rep.role.set(ENetRole::RoleAuthority);
        rep.owner.set(ObjectRef::new(self.net.controller.0));
        rep.controller.set(ObjectRef::new(self.net.controller.0));
        rep.instigator.set(ObjectRef::new(self.net.net_guid.0));
        rep.b_proxy_is_character_movement_active
            .set(facts::UDP_NPC_CHARACTER_MOVEMENT_ACTIVE);
        // `PackNetworkMovementMode` of a mode other than MOVE_Custom is the mode itself; a spawned
        // NPC walks (`udp.npc.movement_mode`, the captured opens).
        rep.replicated_movement_mode
            .set(u8::from(EMovementMode::MoveWalking));
        rep.i_rep.set(self.actor_id.irep());
        rep.hp.set(self.unit.health);
        rep.max_hp.set(self.unit.max_health);
        rep.spawn_s_sid.set(self.template.0);
        rep.b_hidden
            .set(matches!(self.life, NpcLife::AwaitingRespawn { .. }));
    }
}

const _: () = assert!(
    crate::zone::str_eq(facts::UDP_NPC_MOVEMENT_MODE, "MOVE_Walking"),
    "a spawned NPC's ReplicatedMovementMode above is MOVE_Walking"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_monster_class_and_npc_c_share_one_net_cache() {
        // G-P3-36's closure rests on it (`RPC_NET_CACHE_CLASS`): an RPC on a monster channel has the
        // field index of the `NPC_C` record, so `NPC_C` must begin with the monster's net cache. A
        // catalog drift of either class (a field, a handle, the net cache size) fails here before
        // Task 26 writes `DeathNotify`.
        let (monster, npc) = (NPC_ACTOR_CLASS, RPC_NET_CACHE_CLASS);
        assert_ne!(monster.name, npc.name);
        assert!(monster.checksum.is_some());
        assert!(monster.net_field_count.is_some());
        assert!(monster.net_field_count <= udp::NPC_C.net_field_count);
        assert_eq!(monster.net_field_count, npc.net_field_count);
        assert!(!monster.fields.is_empty());
        // What NPC_C has beyond its parent (client build 2026-12-17).
        let own: Vec<&str> = npc.fields[monster.fields.len()..]
            .iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(
            own,
            [
                "GreetingsSound",
                "NpcWidget",
                "NpcNation",
                "NpcDescriptionMsg",
                "NpcDescriptionEmptyMsg",
                "isTutorialNpc"
            ]
        );
        for (ours, theirs) in monster.fields.iter().zip(npc.fields) {
            assert_eq!(
                (ours.name, ours.handle, ours.ty, ours.bits, ours.cond),
                (
                    theirs.name,
                    theirs.handle,
                    theirs.ty,
                    theirs.bits,
                    theirs.cond
                ),
                "{}",
                ours.name
            );
        }
    }
}
