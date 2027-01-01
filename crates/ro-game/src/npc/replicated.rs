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
//!
//! **A castle gate** (CW-DOOR, K390 (3)) is a body too, an attackable AI pawn of its spawn point, but its actor is the
//! door the level places (`BP_CastleDefenseWarInteractableDoor_C_1` … `_4` of `L_CastleDefenceWar`, export v9), which
//! the client loads with the level: the body replicates on that actor, opened by its path without spawn information,
//! with the door's class ([`GATE_ACTOR_CLASS`]), so no second body stands beside it. The class is AICharacter_C's
//! chain and the gate's open state `DoorStatus`; its RPCs are `NPC_C`'s records with the door's cache size
//! ([`GATE_RPC_NET_CACHE_CLASS`]).
//!
//! **A portal gate** (BATCH21-L, RE e29279901 and 4e1741f58) is a spawned NPC whose actor is of the class its spawn
//! point names ([`BodyClass`], `ro_content::SpawnTable::actor_class_of`): the official `PortalTimeSpawner_C` spawns the
//! class of its `PortalClass` (`BP_PortalGate_Void_C` for the Void Portal 65016), a replicated NPC under
//! `BP_PortalGate_C` and `boss_NPC_Base_Child_C` that is both the target and the portal the player sees. A plain
//! `BP_NPC_Base_C` with the monster's row shows a placeholder mesh only: the portal was targetable and invisible. The
//! gate classes own no net field beyond `BP_NPC_Base_C`'s but `BP_PortalGate_C`'s `MeteorLocation`, which is not coded
//! (its value is not resolved, R-PROTO-1) and stays at its default, so `BP_NPC_Base_C`'s rep struct writes their state;
//! the open names the gate's archetype, and its RPCs are `NPC_C`'s records with the gate's cache size
//! ([`PORTAL_GATE_RPC_NET_CACHE_CLASS`]). The gate's FX are hidden in its class default object and come up only through
//! its own reliable multicast `SpawnInit` (RE c3ed68fb5), which the server calls on each connection's channel after the
//! open and again when the gate comes back ([`PORTAL_GATE_OWN_RPC_CLASS`], `zone::udp_join::portal`).
//!
//! **The Monument of Fate** (the Nation Crystal 65001, RE c3ed68fb5 and 1f25af5a5) is opened as `RocoMoniment_Base_C`,
//! the class the official `monomentSpawner_C` spawns and its template names (`actor_class_path`). It owns no net field,
//! so its cache, RepLayout and checksum are `BP_NPC_Base_C`'s and its RPCs a spawned NPC's ([`RPC_NET_CACHE_CLASS`]).

use ro_net_ue::netguid::{NetGuidError, NetworkChecksum, ObjectPath};
use ro_net_ue::{NetGuid, NetGuidCache};
use ro_protocol::enums::{EMovementMode, ENetRole};
use ro_protocol::facts;
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::{self, BpCastleDefenseWarInteractableDoorCRep, BpNpcBaseCRep};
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

/// The class of a castle gate's placed actor (CW-DOOR).
pub const GATE_ACTOR_CLASS: &ClassInfo = &udp::BP_CASTLE_DEFENSE_WAR_INTERACTABLE_DOOR_C;

/// The class net cache whose RPC records a castle gate's channel carries: `NPC_C`'s records (the gate's cache begins
/// with AICharacter_C's chain, the prefix of `NPC_C`'s) with the gate's own cache size, which bounds the index on the
/// wire ([`RPC_NET_CACHE_CLASS`] for a spawned NPC).
pub const GATE_RPC_NET_CACHE_CLASS: &ClassInfo = &ClassInfo {
    net_field_count: udp::BP_CASTLE_DEFENSE_WAR_INTERACTABLE_DOOR_C.net_field_count,
    ..udp::NPC_C
};

/// The class net cache whose RPC records a portal gate's channel carries (BATCH21-L): `NPC_C`'s records with the gate's
/// own cache size, which bounds the index on the wire. The gate's cache begins with `BP_NPC_Base_C`'s whole cache
/// (through `boss_NPC_Base_Child_C`, which owns no net field), so every RPC a spawned NPC's channel carries has the
/// same index on a gate's; the three element classes own no net field, so they share one size.
pub const PORTAL_GATE_RPC_NET_CACHE_CLASS: &ClassInfo = &ClassInfo {
    net_field_count: udp::BP_PORTAL_GATE_VOID_C.net_field_count,
    ..udp::NPC_C
};

/// The class whose records a portal gate's own RPCs (`SpawnInit`) are written with: `BP_PortalGate_C`, which declares
/// them. Its cache size is the element classes' (they own no net field), so the index and its bound are those of the
/// gate's channel.
pub const PORTAL_GATE_OWN_RPC_CLASS: &ClassInfo = &udp::BP_PORTAL_GATE_C;

const fn same_count(a: Option<u16>, b: Option<u16>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a == b,
        (None, None) => true,
        _ => false,
    }
}

const _: () = assert!(
    same_count(
        udp::BP_PORTAL_GATE_TOXIC_C.net_field_count,
        udp::BP_PORTAL_GATE_VOID_C.net_field_count
    ) && same_count(
        udp::BP_PORTAL_GATE_LAVA01_C.net_field_count,
        udp::BP_PORTAL_GATE_VOID_C.net_field_count
    ) && same_count(
        udp::BP_PORTAL_GATE_C.net_field_count,
        udp::BP_PORTAL_GATE_VOID_C.net_field_count
    ),
    "the portal gates own no net field: one cache size for all three"
);

/// The class of a spawned body's actor and the class whose RPC records its channel carries (G-P3-36): a spawned NPC's
/// (`BP_NPC_Base_C`), or the class its spawn point names ([`named_body_class`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyClass {
    /// The actor's class: its archetype opens the channel and its checksum is exported.
    pub actor: &'static ClassInfo,
    /// `NPC_C`'s records with the actor's cache size.
    pub rpc: &'static ClassInfo,
    /// A portal gate: its FX come up only through `SpawnInit` ([`PORTAL_GATE_OWN_RPC_CLASS`]).
    pub portal_gate: bool,
}

impl BodyClass {
    /// A spawned NPC's: `BP_NPC_Base_C`.
    pub const SPAWNED_NPC: Self = Self {
        actor: NPC_ACTOR_CLASS,
        rpc: RPC_NET_CACHE_CLASS,
        portal_gate: false,
    };
}

impl Default for BodyClass {
    fn default() -> Self {
        Self::SPAWNED_NPC
    }
}

const _: () = assert!(
    same_count(
        udp::ROCO_MONIMENT_BASE_C.net_field_count,
        udp::BP_NPC_BASE_C.net_field_count
    ),
    "RocoMoniment_Base_C owns no net field: BP_NPC_Base_C's cache, so NPC_C's records with its size"
);

/// The classes a spawn point or a template may name for a body's actor (BATCH21-L), the classes whose net layout the
/// catalog holds: the portal gates of Death Valley (a point's `PortalClass`) and the Monument of Fate (a template's
/// `actor_class_path`). Each writes its state with `BP_NPC_Base_C`'s rep struct (see the module documentation).
pub const NAMED_BODY_CLASSES: [BodyClass; 4] = [
    BodyClass {
        actor: &udp::BP_PORTAL_GATE_TOXIC_C,
        rpc: PORTAL_GATE_RPC_NET_CACHE_CLASS,
        portal_gate: true,
    },
    BodyClass {
        actor: &udp::BP_PORTAL_GATE_LAVA01_C,
        rpc: PORTAL_GATE_RPC_NET_CACHE_CLASS,
        portal_gate: true,
    },
    BodyClass {
        actor: &udp::BP_PORTAL_GATE_VOID_C,
        rpc: PORTAL_GATE_RPC_NET_CACHE_CLASS,
        portal_gate: true,
    },
    BodyClass {
        actor: &udp::ROCO_MONIMENT_BASE_C,
        rpc: RPC_NET_CACHE_CLASS,
        portal_gate: false,
    },
];

/// The body class of the actor class `name` a spawn point or a template names
/// (`ro_content::SpawnTable::actor_class_of`, [`class_name_of_path`]); `None` for a class whose net layout the catalog
/// does not hold (the Ice and Dark portals of other levels: not read yet), and for `BP_NPC_Base_C` itself.
pub fn named_body_class(name: &str) -> Option<BodyClass> {
    NAMED_BODY_CLASSES
        .iter()
        .find(|class| class.actor.name == name)
        .copied()
}

/// The class name of a class path (`/Game/…/RocoMoniment_Base.RocoMoniment_Base_C` → `RocoMoniment_Base_C`), as a
/// template's `actor_class_path` gives it; the text itself when it has no `.`.
pub fn class_name_of_path(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(_, name)| name)
}

/// The state of a castle gate whose body replicates on its placed actor (CW-DOOR): open (`DoorStatus` true) or closed,
/// closed at its spawn (the four placed doors read false at the war's start).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gate {
    /// `DoorStatus`.
    pub is_open: bool,
}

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
    /// A castle gate: the body replicates on its placed actor (`net_guid` is the actor's static NetGUID) with the
    /// door's class; `None` for every other body.
    pub gate: Option<Gate>,
    /// The class of a spawned body's actor: `BP_NPC_Base_C`, or the class its spawn point names (a portal gate).
    pub class: BodyClass,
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
            gate: None,
            class: BodyClass::SPAWNED_NPC,
        })
    }

    /// The NetGUIDs of a castle gate's body (CW-DOOR): its placed actor's static NetGUID by `path`, and a dynamic one
    /// for its AI controller (never exported, as a spawned NPC's). The placed door has no default sub-object the server
    /// announces.
    ///
    /// # Errors
    /// [`NetGuidError`] when the cache has no NetGUID left or refuses the path.
    pub(crate) fn allocate_gate(
        cache: &mut NetGuidCache,
        path: &ObjectPath,
    ) -> Result<Self, NetGuidError> {
        let net_guid = cache.assign_static(path)?;
        let controller = cache.assign_dynamic()?;
        Ok(Self {
            net_guid,
            controller,
            behavior: NetGuid::NULL,
            moves: MoveBroadcast::default(),
            gate: Some(Gate::default()),
            class: BodyClass::SPAWNED_NPC,
        })
    }

    /// Whether the NPC is replicated (it has a NetGUID: a dynamic one, or a castle gate's placed actor).
    pub fn is_replicated(&self) -> bool {
        self.net_guid.is_dynamic() || (self.gate.is_some() && self.net_guid.is_static())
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

/// The fields a spawned NPC and a castle gate write alike ([`Npc::replicate`], [`Npc::replicate_gate`]): both classes
/// share AICharacter_C's chain, its field names and RepLayout handles up to `FiveClanCrystalVisability`.
macro_rules! pawn_fields {
    ($npc:expr, $rep:expr) => {{
        let (npc, rep) = ($npc, &mut *$rep);
        rep.remote_role.set(ENetRole::RoleSimulatedProxy);
        rep.role.set(ENetRole::RoleAuthority);
        rep.owner.set(ObjectRef::new(npc.net.controller.0));
        rep.controller.set(ObjectRef::new(npc.net.controller.0));
        rep.instigator.set(ObjectRef::new(npc.net.net_guid.0));
        rep.b_proxy_is_character_movement_active
            .set(facts::UDP_NPC_CHARACTER_MOVEMENT_ACTIVE);
        // `PackNetworkMovementMode` of a mode other than MOVE_Custom is the mode itself; a spawned
        // NPC walks (`udp.npc.movement_mode`, the captured opens).
        rep.replicated_movement_mode
            .set(u8::from(EMovementMode::MoveWalking));
        rep.i_rep.set(npc.actor_id.irep());
        rep.hp.set(npc.unit.health);
        rep.max_hp.set(npc.unit.max_health);
        rep.b_hidden
            .set(matches!(npc.life, NpcLife::AwaitingRespawn { .. }));
    }};
}

impl Npc {
    /// Writes the NPC's replicated state into `rep` (R-ARCH-4): the class's roles, its AI
    /// controller as `Owner` and `Controller`, itself as `Instigator`, the movement facts of the
    /// catalog (`udp.npc.*`), its actor id, its HP and maximum HP, its NPC id, and `bHidden` while
    /// its corpse is gone and it waits for its respawn (see the module documentation). A field
    /// that did not change keeps its version, so only changes are sent again.
    pub fn replicate(&self, rep: &mut BpNpcBaseCRep) {
        pawn_fields!(self, rep);
        rep.spawn_s_sid.set(self.template.0);
    }

    /// Writes a castle gate's replicated state into its placed door's `rep` (CW-DOOR): the fields of
    /// [`Self::replicate`] its class shares (AICharacter_C's chain; the door owns no `SpawnSSid`) and its open state
    /// `DoorStatus`.
    pub fn replicate_gate(&self, rep: &mut BpCastleDefenseWarInteractableDoorCRep) {
        pawn_fields!(self, rep);
        rep.door_status
            .set(self.net.gate.is_some_and(|gate| gate.is_open));
    }
}

const _: () = assert!(
    crate::zone::str_eq(facts::UDP_NPC_MOVEMENT_MODE, "MOVE_Walking"),
    "a spawned NPC's ReplicatedMovementMode above is MOVE_Walking"
);

#[cfg(test)]
mod tests {
    use super::*;

    /// BATCH21-L: the three portal classes a Death Valley spawn point names are opened as themselves, with their
    /// package paths, the checksum of `BP_PortalGate_C` and its cache size; a plain monster keeps `BP_NPC_Base_C`.
    #[test]
    fn a_portal_point_names_its_gate_class_and_a_plain_monster_keeps_bp_npc_base_c() {
        let cases = [
            (
                "BP_PortalGate_Toxic_C",
                "/Game/MMO/MMOObje/Portal/ToxicPortal/BP_PortalGate_Toxic.BP_PortalGate_Toxic_C",
            ),
            (
                "BP_PortalGate_Lava01_C",
                "/Game/MMO/MMOObje/Portal/LavaPortal/BP_PortalGate_Lava01.BP_PortalGate_Lava01_C",
            ),
            (
                "BP_PortalGate_Void_C",
                "/Game/MMO/MMOObje/Portal/VoidPortal/BP_PortalGate_Void.BP_PortalGate_Void_C",
            ),
        ];
        let gates = NAMED_BODY_CLASSES.iter().filter(|class| class.portal_gate);
        assert_eq!(cases.len(), gates.count());
        // BP_PortalGate_C's own net fields after BP_NPC_Base_C's cache: MeteorLocation, ServerDebug, SpawnInit.
        let own_net_fields = 3;
        let gate_count = udp::BP_NPC_BASE_C
            .net_field_count
            .and_then(|n| n.checked_add(own_net_fields));
        for (name, path) in cases {
            let class = named_body_class(name).expect("a portal class the catalog holds");
            assert_eq!((class.actor.name, class.actor.path), (name, path));
            // BP_NPC_Base_C's 0x3d06ca97 folded with MeteorLocation FVector (tools/build-layer/class_checksum.py).
            assert_eq!(class.actor.checksum, Some(0x9f94_4caa), "{name}");
            assert_eq!(class.actor.net_field_count, gate_count, "{name}");
            assert_ne!(class.actor.checksum, NPC_ACTOR_CLASS.checksum, "{name}");
            // Its RPCs: NPC_C's records with the gate's cache size.
            assert_eq!(class.rpc.name, udp::NPC_C.name);
            assert_eq!(class.rpc.fields, udp::NPC_C.fields);
            assert_eq!(class.rpc.net_field_count, class.actor.net_field_count);
            // The gate state is BP_NPC_Base_C's rep struct: the gate classes add no field the server codes.
            assert!(class.actor.fields.is_empty(), "{name}");
            // Its FX need SpawnInit, whose records are BP_PortalGate_C's with the gate's cache size.
            assert!(class.portal_gate, "{name}");
            assert_eq!(
                PORTAL_GATE_OWN_RPC_CLASS.net_field_count,
                class.actor.net_field_count
            );
            assert_eq!(
                PORTAL_GATE_OWN_RPC_CLASS.checksum, class.actor.checksum,
                "{name}"
            );
        }
        // SpawnInit: the last of BP_PortalGate_C's three own fields (MeteorLocation, ServerDebug, SpawnInit).
        let spawn_init =
            <ro_protocol::rpcs::bp_portal_gate_c::SpawnInitParams as ro_protocol::rep::Rpc>::INFO;
        assert_eq!(spawn_init.class, PORTAL_GATE_OWN_RPC_CLASS.name);
        assert_eq!(spawn_init.reliable, Some(true));
        assert_eq!(spawn_init.index, gate_count.and_then(|n| n.checked_sub(1)));
        const { assert!(!BodyClass::SPAWNED_NPC.portal_gate) };
        // A plain monster: BP_NPC_Base_C, named by no point.
        assert_eq!(BodyClass::default(), BodyClass::SPAWNED_NPC);
        assert_eq!(BodyClass::SPAWNED_NPC.actor, &udp::BP_NPC_BASE_C);
        assert_eq!(BodyClass::SPAWNED_NPC.rpc, RPC_NET_CACHE_CLASS);
        assert_eq!(named_body_class(udp::BP_NPC_BASE_C.name), None);
        // A portal class of another level whose layout is not read: not opened as itself.
        assert_eq!(named_body_class("BP_PortalGate_Ice_C"), None);
        assert_eq!(named_body_class("BP_PortalGate_Dark_C"), None);
    }

    /// RE 1f25af5a5: the Monument of Fate (65001) is `RocoMoniment_Base_C`, named by its template's class path; it owns
    /// no net field, so it keeps BP_NPC_Base_C's checksum, cache size and RPC records, and needs no SpawnInit.
    #[test]
    fn the_monument_template_names_roco_moniment_base_c() {
        let path =
            "/Game/MMO/AI/AIBehaviorToolkit/Blueprints/RocoMoniment_Base.RocoMoniment_Base_C";
        assert_eq!(class_name_of_path(path), "RocoMoniment_Base_C");
        let class = named_body_class(class_name_of_path(path)).expect("the monument's class");
        assert_eq!(
            (class.actor.name, class.actor.path),
            ("RocoMoniment_Base_C", path)
        );
        assert_eq!(class.actor.checksum, NPC_ACTOR_CLASS.checksum);
        assert_eq!(class.actor.net_field_count, NPC_ACTOR_CLASS.net_field_count);
        assert!(class.actor.fields.is_empty());
        assert_eq!(class.rpc, RPC_NET_CACHE_CLASS);
        assert!(!class.portal_gate);
        // A plain monster's template path names BP_NPC_Base_C: no named class.
        let plain = "/Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_NPC_Base.BP_NPC_Base_C";
        assert_eq!(named_body_class(class_name_of_path(plain)), None);
        assert_eq!(class_name_of_path("Kukla_C"), "Kukla_C");
    }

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
