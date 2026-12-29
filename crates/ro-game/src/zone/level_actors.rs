//! The level's placed replicated actors (Task 35; K35, K106): every `content.map_replicated_actor`
//! row of the zone's level but its `WorldSettings` (which [`ZoneNet`](super::world_actors::ZoneNet)
//! opens itself), with the values of their open and the `InitNpcClinet` answer of each NPC.
//!
//! **Opens.** A placed actor is stably named: it is exported by its path under the persistent level
//! (static NetGUID, `bNoLoad`, the class checksum) and opened without spawn information. An actor
//! of an interest-managed class (`NPC_C`, by its relevancy facts) is opened for a player when it
//! first enters the player's view; out of view its channel stays open and its updates wait (a
//! net-startup actor, Phase 2 Task 19 review I-2, observed officially (R-01 #12),
//! [`remote_actors`](super::remote_actors)); every
//! other one (the chat areas, opened at the join by
//! configuration until Task 8a) at the player's join, as in Phase 1 (K91, K106). Without interest
//! management every placed actor is opened at the join. Its open sends only what differs from the
//! class defaults:
//! - a chat area (`ChatAreaMaradon_C`, `ChatArea_Base_C`): the roles;
//! - a gathering node (`content.map_gathering_node`, Phase 5 Task 15b): the roles, `ObjeStatus`,
//!   `TurnItemCurrentCount` and `ReplicatedMovement`, because the server moved it (observed on 142 channels). All node classes stand under the one record of their base class: a placed
//!   actor is named by its path, and none of them adds a replicated property;
//! - an `NPC_C`: the roles, `Owner` and `Controller` (its AI controller), `Instigator` (the NPC
//!   itself), `bProxyIsCharacterMovementActive` and `ReplicatedMovementMode` (catalog facts
//!   `udp.npc.*`), `IRep` (its runtime actor id), `hp` and `MaxHp` (the seed's maximum health,
//!   `content.npc_stat`) and `SpawnSSid` (its NPC id), then the empty content block of its default
//!   sub-object `BehaviorComponent` (exported with the actor as its outer). The capture
//!   `zone-20261204-141121-multi` sends exactly these handles on its 7 NPC opens (frames 1693-2113).
//!
//! **Event NPCs (Phase 5 Task 15a, K219 (4)).** An NPC the client's level file does not have, from an operator
//! row of `content.spawn_point` that is switched on ([`ro_content::SpawnTable::event_npcs`]). It is an `NPC_C`
//! like the others in everything: its spawn entry, its `InitNpcClinet`, the NPC gate, no fight. Only the client
//! cannot find it by a path. So it has a dynamic NetGUID and is opened with spawn information (the default
//! object of `NPC_C`, the level, where it stands), and its channel closes with `Relevancy` when it leaves the
//! view. `guessed`: no such NPC was captured; the form is the one of every dynamic actor, and the client names
//! the NPC it talks to by its NetGUID (`docs/phase-5/re-peer-answers.md`, Q5).
//!
//! **Spawned NPCs (client build 2026-12-17, K238 (3)).** That client takes a town NPC as a spawned
//! actor (fact `udp.npc.placed_is_spawned`): a dynamic NetGUID and spawn information with the
//! archetype `Default__NPC_C`, the level, its place and its facing; its `BehaviorComponent` is a
//! named sub-object of the dynamic actor; out of view its channel closes with `Relevancy`. Its open
//! also carries what the level gives this NPC and differs from the class default
//! (`content.map_npc_presentation`): `NpcWidget`, `NpcNation`, `NpcDescriptionMsg` and
//! `isTutorialNpc`. All 63 recorded opens have this form (`docs/phase-4/build-17-report.md` section
//! 4). `GreetingsSound` and `NpcDescriptionEmptyMsg` are never set: no recorded open and no placed
//! NPC differs from the default. A build without these properties never sends them (`absent` in its
//! catalog layer).
//!
//! **Spawned gathering nodes (client build 2026-12-17, Phase 5 Task 1c).** That client takes a gathering
//! node as a spawned actor too (fact `udp.gathering_node.placed_is_spawned`; every node open of the
//! recording of 2026-12-22 is dynamic, `docs/phase-5/re-gathering.md` section 1a): a dynamic NetGUID and
//! spawn information with the archetype of the node's own Blueprint class
//! (`/Game/MMO/MMOObje/MineObjects/<X>.Default__<X>_C`, fact `udp.gathering_node.class_package_dir`,
//! exported with the checksum of the base record), the level, the point it stands at now and the facing
//! the level gives it; out of view its channel closes with `Relevancy` and opens again where it stands
//! then. Its open also carries `TurnItemMaxCount`, the turns of the full node; the official server leaves
//! it out where it equals the class default, which the content does not keep (`guessed`: always sent).
//!
//! **AI controller.** An NPC's `Owner` and `Controller` name its AI controller, a dynamic object the
//! server never replicates to a client (a controller is only relevant to its owning connection, and
//! an AI controller has none). The instance assigns it a dynamic NetGUID that is never exported, so
//! the client keeps the reference unmapped, as with the official server (the captured opens name
//! NetGUIDs 6 to 30 that no bunch exports).
//!
//! **Actor ids.** An NPC's `IRep` is a runtime actor id of the shared actor-id space of players and
//! NPCs (K94 P5, `docs/phase-1/blockers.md` "K94 P5"): the instance hands out the ids of the
//! configured NPC range in actor-name order (byte order, as `content.map_replicated_actor` is read).
//! The official server numbered its Dorion NPCs close to that: 5 of the 7 captured opens carry
//! `IRep = 257 + position of the actor in the name order`, SylasSupplyMerchant2/3 one less, for a
//! reason the capture does not show (`docs/phase-1/blockers.md` "K94 P5"); a runtime id needs no
//! particular value. The range must not overlap the players' range
//! ([`ZoneSetupError::ActorIdOverlap`]).
//!
//! **`ServerGetNpcClinet`.** The client asks for each NPC it has loaded, naming it by NetGUID or by
//! its path; the request is never trusted: only a reference that resolves to an `NPC_C` of this
//! level is answered, with `InitNpcClinet` built from the server's own actor and seed (the NPC's
//! NetGUID, never the client's reference). An NPC without an init seed gets no answer (logged once
//! per connection); any other reference is a violation. A request repeated within one tick is
//! answered once; a later repeat is answered again (the client may load the NPC again).
//!
//! **TCP spawn entry (Task 38a).** Before the client shows an NPC it asks for its spawn record over
//! TCP (c2s 0x03/0x05, by actor id); the NPC writes its own entry of s2c 0x03/0x05
//! ([`LevelActorNet::spawn_list_entry`], R-PROTO-6) in the form of every captured NPC entry (catalog
//! facts `tcp.actor.npc_*`): selector `tcp.actor.npc_list_selector`, its actor id, `hp`/`MaxHp` of its
//! state, `mana`/`max_mana` = the seed's maximum MP (0 while not observed, guessed), nation
//! `tcp.actor.npc_nation` (guessed beyond the captured NPCs), unit type `UnitNPC`, no body, and the
//! name tail (`tcp.actor.npc_list_tail_kind`) with an empty name. [`LevelActors::npc_entry_by_actor_id`]
//! finds the NPC of a requested id; an NPC without a seed has no entry, so the client asks again and
//! again and never shows it (Phase 1 E2E2-1; the Lunaskar merchants of the Phase 4 test run). The
//! content tests require a seed for every placed NPC of every level.

use super::str_eq;
use super::world_actors::{ZoneSetupError, archetype, fact_class, node_archetype};
use crate::gathering::node::NodeShow;
use crate::instance::{ActorIdAllocator, ActorIdRange};
use crate::unit::ActorId;
use glam::Vec3;
use ro_content::{LevelActor, NpcInitSeed, NpcPresentation};
use ro_net_ue::netguid::{Load, NetworkChecksum, ObjectPath};
use ro_net_ue::replication::ChangeVersions;
use ro_net_ue::{NetGuid, NetGuidCache};
use ro_protocol::enums::{EMovementMode, ENetRole, Nation, UnitType};
use ro_protocol::rep::Replicated;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::tables::ClassInfo;
use ro_protocol::tcp::{ActorSpawnFullListEntries, ActorSpawnFullListEntriesCharacter};
use ro_protocol::udp::{
    self, ChatAreaBaseCRep, ChatAreaMaradonCRep, FiveClansTownArenaCRep, NativeObjectBaseActorCRep,
    NpcCRep,
};
use ro_protocol::ue::{
    ObjectPath as WirePath, ObjectRef, PackedVector, RepMovement, RotatorBytes, SoftObjectPath,
    SourceText,
};
use ro_protocol::{FString, facts};
use std::collections::HashMap;

const _: () = assert!(
    str_eq(facts::UDP_NPC_MOVEMENT_MODE, "MOVE_Walking"),
    "the NPC's ReplicatedMovementMode below is MOVE_Walking"
);

/// A non-negative `i64` fact as `u8`; out of range fails the build.
const fn fact_u8(value: i64) -> u8 {
    assert!(
        value >= 0 && value <= u8::MAX as i64,
        "fact out of u8 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let v = value as u8;
    v
}

/// Entry selector of an NPC in s2c 0x03/0x05 (`tcp.actor.npc_list_selector`).
const NPC_LIST_SELECTOR: u8 = fact_u8(facts::TCP_ACTOR_NPC_LIST_SELECTOR);
/// Entry tail kind of an NPC in s2c 0x03/0x05: the name tail (`tcp.actor.npc_list_tail_kind`).
const NPC_LIST_TAIL_KIND: u8 = fact_u8(facts::TCP_ACTOR_NPC_LIST_TAIL_KIND);
/// Nation of an NPC entry (`tcp.actor.npc_nation`, guessed beyond the captured NPCs).
const NPC_NATION: u8 = fact_u8(facts::TCP_ACTOR_NPC_NATION);
/// `mana`/`max_mana` of an NPC whose maximum MP is not observed (`npc_stat.maximum_mana` NULL):
/// guessed, `docs/phase-1/guessed-values.md`.
const MANA_UNOBSERVED: i32 = 0;

/// Why an NPC's s2c 0x03/0x05 entry could not be written: a server-side fault (content or state
/// that does not fit the wire), logged at `error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum SpawnEntryError {
    /// A value does not fit its wire field (a negative HP or MP, the client stores int32).
    #[error("{0} does not fit the 0x03/0x05 entry")]
    OutOfRange(&'static str),
    /// `tcp.actor.npc_nation` is no `Nation` value.
    #[error("tcp.actor.npc_nation is no Nation value")]
    Nation,
}

/// One placed actor of the level and, for an NPC, its `InitNpcClinet` values (`content.npc_stat`).
#[derive(Debug, Clone, PartialEq)]
pub struct LevelActorSetup {
    /// The `content.map_replicated_actor` row.
    pub actor: LevelActor,
    /// The init seed of the actor's NPC; `None` for other classes and for an NPC without a seed.
    pub seed: Option<NpcInitSeed>,
    /// The client's level file does not have it: an event NPC, which the server spawns.
    pub is_spawned: bool,
    /// What the NPC shows beside its state; `None` when everything is the class default.
    pub presentation: Option<NpcPresentation>,
    /// The Blueprint class a gathering node is made from (`content.map_gathering_node.node_class`, e.g.
    /// `Herbalism_Lv2_Dill_C`), which its record class (`actor_class`) stands for: the archetype of its
    /// open when the client takes it as a spawned actor. `None` for every other actor.
    pub blueprint_class: Option<String>,
}

/// The form in which the client takes the level's placed NPCs and gathering nodes: placed actors, named by
/// their path in the level, or spawned actors with spawn information. It differs by client build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedForm {
    /// Every `NPC_C` of the level is a spawned actor (fact `udp.npc.placed_is_spawned`).
    pub npcs_spawned: bool,
    /// Every gathering node of the level is a spawned actor (fact `udp.gathering_node.placed_is_spawned`).
    pub nodes_spawned: bool,
}

impl PlacedForm {
    /// The form of the client build the server is built for.
    pub const BUILD: Self = Self {
        npcs_spawned: facts::UDP_NPC_PLACED_IS_SPAWNED,
        nodes_spawned: facts::UDP_GATHERING_NODE_PLACED_IS_SPAWNED,
    };
}

/// How the client learns of an actor its level file does not have, or that it takes as a spawned actor: an
/// event NPC (Phase 5), every NPC of client build 2026-12-17.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LevelSpawn {
    /// The class default object it is made from.
    pub(crate) archetype: NetGuid,
    pub(crate) location: Vec3,
    pub(crate) yaw_deg: f32,
}

/// The replicated state of a placed actor, by class.
#[derive(Debug)]
pub(crate) enum LevelRep {
    Npc(Box<NpcCRep>),
    ChatAreaMaradon(Box<ChatAreaMaradonCRep>),
    ChatAreaBase(Box<ChatAreaBaseCRep>),
    GatheringNode(Box<NativeObjectBaseActorCRep>),
    /// A base of Titan's Arena and its firewall (RE-TA-1, RE-TA-6).
    TownArena(Box<FiveClansTownArenaCRep>),
}

impl LevelRep {
    pub(crate) fn as_dyn(&self) -> &dyn Replicated {
        match self {
            Self::Npc(rep) => rep.as_ref(),
            Self::ChatAreaMaradon(rep) => rep.as_ref(),
            Self::ChatAreaBase(rep) => rep.as_ref(),
            Self::GatheringNode(rep) => rep.as_ref(),
            Self::TownArena(rep) => rep.as_ref(),
        }
    }

    fn as_dyn_mut(&mut self) -> &mut dyn Replicated {
        match self {
            Self::Npc(rep) => rep.as_mut(),
            Self::ChatAreaMaradon(rep) => rep.as_mut(),
            Self::ChatAreaBase(rep) => rep.as_mut(),
            Self::GatheringNode(rep) => rep.as_mut(),
            Self::TownArena(rep) => rep.as_mut(),
        }
    }
}

/// What an NPC has beyond its replicated state (its actor id and AI controller are in its state).
#[derive(Debug)]
pub(crate) struct LevelNpc {
    /// Its runtime actor id (`IRep`, the TCP `actor_id`).
    pub(crate) actor_id: ActorId,
    /// Its `InitNpcClinet` values, if seeded.
    pub(crate) seed: Option<NpcInitSeed>,
}

/// One placed actor of the instance's level.
#[derive(Debug)]
pub(crate) struct LevelActorNet {
    pub(crate) name: String,
    pub(crate) class: &'static ClassInfo,
    pub(crate) guid: NetGuid,
    pub(crate) rep: LevelRep,
    pub(crate) versions: ChangeVersions,
    /// Default sub-objects whose empty content blocks the open carries (an NPC's
    /// `BehaviorComponent`).
    pub(crate) sub_objects: Vec<NetGuid>,
    pub(crate) npc: Option<LevelNpc>,
    /// Its spawn information, if the client takes it as a spawned actor.
    pub(crate) spawn: Option<LevelSpawn>,
    /// Where the level places it (`content.map_replicated_actor`; never on the wire): interest
    /// management measures it from here (Task 14). `None` without a root component.
    pub(crate) position: Option<Vec3>,
    /// Whether interest management opens and closes it (its class has a radius and it has a
    /// position); otherwise the join opens it.
    pub(crate) interest_managed: bool,
}

/// The placed actors of the instance's level, in actor-name order.
#[derive(Debug, Default)]
pub(crate) struct LevelActors {
    actors: Vec<LevelActorNet>,
    by_guid: HashMap<NetGuid, usize>,
    /// The NPCs by their actor id (TCP 0x03/0x05 requests).
    by_actor_id: HashMap<u64, usize>,
}

/// The catalog class of a level actor's `actor_class`; only the classes the server has a model of.
fn level_class(name: &str) -> Result<&'static ClassInfo, ZoneSetupError> {
    [
        &udp::NPC_C,
        &udp::CHAT_AREA_MARADON_C,
        &udp::CHAT_AREA_BASE_C,
        &udp::NATIVE_OBJECT_BASE_ACTOR_C,
        &udp::FIVE_CLANS_TOWN_ARENA_C,
    ]
    .into_iter()
    .find(|c| c.name == name)
    .ok_or_else(|| ZoneSetupError::LevelActorClass(name.to_owned()))
}

/// Checks that `range` holds ids for the level's `count` NPCs and that the ids they take,
/// `range.first` up, are outside the players' range.
fn check_npc_ids(
    count: usize,
    range: ActorIdRange,
    players: ActorIdRange,
) -> Result<(), ZoneSetupError> {
    let Some(more) = count.checked_sub(1) else {
        return Ok(());
    };
    let last = u64::try_from(more)
        .ok()
        .and_then(|more| range.first.checked_add(more))
        .filter(|last| *last <= range.last && *last <= i64::MAX.unsigned_abs())
        .ok_or(ZoneSetupError::NpcActorIds { npcs: count })?;
    let first = range.first;
    if first <= players.last && players.first <= last {
        return Err(ZoneSetupError::ActorIdOverlap { first, last });
    }
    Ok(())
}

impl LevelActors {
    /// The placed actors of `setups` under the persistent level `level`: their NetGUIDs are
    /// assigned in actor-name order (per actor: the actor, for an NPC then its `BehaviorComponent`
    /// and its AI controller), the NPCs take their actor ids from `npc_ids`. `form` says whether the
    /// NPCs and the gathering nodes are spawned actors for the client (see the module documentation).
    ///
    /// # Errors
    /// [`ZoneSetupError`] for a class without a model, a name given twice, too few NPC ids, NPC ids
    /// in the players' range, a spawned NPC without a place, a spawned node without its Blueprint class,
    /// or a NetGUID the cache refuses.
    pub(crate) fn new(
        mut setups: Vec<LevelActorSetup>,
        level: &ObjectPath,
        cache: &mut NetGuidCache,
        npc_ids: ActorIdRange,
        players: ActorIdRange,
        form: PlacedForm,
    ) -> Result<Self, ZoneSetupError> {
        setups.sort_by(|a, b| a.actor.actor_name.cmp(&b.actor.actor_name));
        if let Some(twice) = setups
            .windows(2)
            .find(|w| w[0].actor.actor_name == w[1].actor.actor_name)
        {
            return Err(ZoneSetupError::DuplicateLevelActor(
                twice[0].actor.actor_name.clone(),
            ));
        }
        let mut classes = Vec::with_capacity(setups.len());
        for setup in &setups {
            classes.push(level_class(&setup.actor.actor_class)?);
        }
        let npcs = classes.iter().filter(|c| c.name == udp::NPC_C.name).count();
        check_npc_ids(npcs, npc_ids, players)?;
        let mut ids = ActorIdAllocator::new(npc_ids.ids());
        let behavior_class = fact_class(facts::UDP_NPC_BEHAVIOR_COMPONENT_CLASS)?;

        let mut out = Self::default();
        for (setup, class) in setups.into_iter().zip(classes) {
            let LevelActorSetup {
                actor,
                seed,
                is_spawned,
                presentation,
                blueprint_class,
            } = setup;
            let path = level.clone().child(
                &actor.actor_name,
                Load::NoLoad,
                NetworkChecksum::Class(class),
            );
            let is_node = class.name == udp::NATIVE_OBJECT_BASE_ACTOR_C.name;
            let is_spawned = is_spawned
                || (form.npcs_spawned && class.name == udp::NPC_C.name)
                || (form.nodes_spawned && is_node);
            let spawn = if is_spawned {
                let placement = actor
                    .placement
                    .as_ref()
                    .ok_or_else(|| ZoneSetupError::NpcWithoutPlace(actor.actor_name.clone()))?;
                // A node is made from its own Blueprint class; every other actor from its record's class.
                let made_from = if is_node {
                    node_archetype(&actor.actor_name, blueprint_class.as_deref(), class)?
                } else {
                    archetype(class)?
                };
                Some(LevelSpawn {
                    archetype: cache.assign_static(&made_from)?,
                    location: placement.location_cm,
                    yaw_deg: placement.rotation.yaw_deg,
                })
            } else {
                None
            };
            let guid = match spawn {
                Some(_) => cache.assign_dynamic()?,
                None => cache.assign_static(&path)?,
            };
            let mut sub_objects = Vec::new();
            let mut npc = None;
            let mut rep = if class.name == udp::NPC_C.name {
                let name = facts::UDP_NPC_BEHAVIOR_COMPONENT_NAME;
                let checksum = NetworkChecksum::Class(behavior_class);
                let behavior = match spawn {
                    Some(_) => cache.assign_dynamic_subobject(guid, name, checksum)?,
                    None => cache.assign_static(&path.child(name, Load::NoLoad, checksum))?,
                };
                sub_objects.push(behavior);
                let controller = cache.assign_dynamic()?;
                let actor_id = ids
                    .allocate()
                    .map_err(|_| ZoneSetupError::NpcActorIds { npcs })?;
                if seed.is_none() {
                    tracing::warn!(
                        actor = %actor.actor_name,
                        npc_id = actor.npc_id.map(|n| n.0),
                        "level NPC without an init seed: clients never show it (no 0x03/0x05 entry, no InitNpcClinet)"
                    );
                }
                let mut rep = npc_rep(guid, controller, actor_id, &actor, seed.as_ref());
                if let Some(values) = &presentation {
                    present(&mut rep, values);
                }
                out.by_actor_id.insert(actor_id.get(), out.actors.len());
                npc = Some(LevelNpc { actor_id, seed });
                LevelRep::Npc(Box::new(rep))
            } else if class.name == udp::CHAT_AREA_MARADON_C.name {
                let mut rep = ChatAreaMaradonCRep::default();
                rep.remote_role.set(ENetRole::RoleSimulatedProxy);
                rep.role.set(ENetRole::RoleAuthority);
                LevelRep::ChatAreaMaradon(Box::new(rep))
            } else if class.name == udp::NATIVE_OBJECT_BASE_ACTOR_C.name {
                let mut rep = NativeObjectBaseActorCRep::default();
                rep.remote_role.set(ENetRole::RoleSimulatedProxy);
                rep.role.set(ENetRole::RoleAuthority);
                LevelRep::GatheringNode(Box::new(rep))
            } else if class.name == udp::FIVE_CLANS_TOWN_ARENA_C.name {
                let mut rep = FiveClansTownArenaCRep::default();
                rep.remote_role.set(ENetRole::RoleSimulatedProxy);
                rep.role.set(ENetRole::RoleAuthority);
                LevelRep::TownArena(Box::new(rep))
            } else {
                let mut rep = ChatAreaBaseCRep::default();
                rep.remote_role.set(ENetRole::RoleSimulatedProxy);
                rep.role.set(ENetRole::RoleAuthority);
                LevelRep::ChatAreaBase(Box::new(rep))
            };
            let mut versions = ChangeVersions::new(class);
            versions.fold(rep.as_dyn_mut());
            out.by_guid.insert(guid, out.actors.len());
            let position = actor.placement.as_ref().map(|p| p.location_cm);
            out.actors.push(LevelActorNet {
                position,
                interest_managed: false,
                name: actor.actor_name,
                class,
                guid,
                rep,
                versions,
                sub_objects,
                npc,
                spawn,
            });
        }
        Ok(out)
    }

    /// The actor ids of the placed NPCs, in actor-name order.
    pub(crate) fn npc_actor_ids(&self) -> impl Iterator<Item = ActorId> + '_ {
        self.actors
            .iter()
            .filter_map(|actor| actor.npc.as_ref().map(|npc| npc.actor_id))
    }

    /// The actors in actor-name order.
    pub(crate) fn actors(&self) -> &[LevelActorNet] {
        &self.actors
    }

    /// The actor at `index`.
    pub(crate) fn get(&self, index: usize) -> Option<&LevelActorNet> {
        self.actors.get(index)
    }

    /// Sets the replicated health of the NPC `name` (test support, `Instance::set_level_npc_health`).
    pub(crate) fn set_npc_health(&mut self, name: &str, health: i32) -> bool {
        match self.actors.iter_mut().find(|a| a.name == name) {
            Some(LevelActorNet {
                rep: LevelRep::Npc(rep),
                ..
            }) => {
                rep.hp.set(health);
                true
            }
            _ => false,
        }
    }

    /// Sets whether the firewall of the Titan's Arena base `name` stands (`CurrentGateState`, RE-TA-2); nothing for
    /// a name that is no base.
    pub(crate) fn set_arena_gate(&mut self, name: &str, up: bool) {
        let place = self
            .actors
            .binary_search_by(|actor| actor.name.as_str().cmp(name));
        if let Ok(index) = place
            && let Some(LevelActorNet {
                rep: LevelRep::TownArena(rep),
                ..
            }) = self.actors.get_mut(index)
        {
            rep.current_gate_state.set(up);
        }
    }

    /// Sets what the clients see of the gathering node `name` (Phase 5 Task 15b); nothing for a name that
    /// is no node.
    pub(crate) fn show_node(&mut self, name: &str, show: NodeShow) {
        let place = self
            .actors
            .binary_search_by(|actor| actor.name.as_str().cmp(name));
        if let Ok(index) = place
            && let Some(LevelActorNet {
                rep: LevelRep::GatheringNode(rep),
                ..
            }) = self.actors.get_mut(index)
        {
            rep.obje_status.set(show.status);
            rep.turn_item_current_count.set(show.left);
        }
    }

    /// Moves the gathering node `name` to `location`, with the facing the level gives it: its place in the
    /// replicated movement and where interest management measures it from. The place in the level actors
    /// and the location before, for the grid; `None` for a name that is no node.
    pub(crate) fn move_node(
        &mut self,
        name: &str,
        location: Vec3,
        yaw_deg: f32,
    ) -> Option<(usize, Vec3)> {
        let index = self
            .actors
            .binary_search_by(|actor| actor.name.as_str().cmp(name))
            .ok()?;
        let actor = self.actors.get_mut(index)?;
        let LevelRep::GatheringNode(rep) = &mut actor.rep else {
            return None;
        };
        // `FRepMovement` at the class defaults: whole centimetres, a byte per angle.
        let packed = |v: Vec3| {
            PackedVector::from_vector([f64::from(v.x), f64::from(v.y), f64::from(v.z)], 1)
        };
        rep.replicated_movement.set(RepMovement {
            simulated_physic_sleep: false,
            location: packed(location),
            rotation: RotatorBytes::from_degrees(0.0, f64::from(yaw_deg), 0.0),
            linear_velocity: packed(Vec3::ZERO),
            angular_velocity: None,
            server_frame: None,
            server_physics_handle: None,
            acceleration: None,
        });
        // A spawned node opens where it stands now, also when it opens again after it left the view.
        if let Some(spawn) = actor.spawn.as_mut() {
            spawn.location = location;
            spawn.yaw_deg = yaw_deg;
        }
        let before = actor.position.replace(location)?;
        Some((index, before))
    }

    /// Sets the turns a full gathering node `name` holds (`TurnItemMaxCount`, Phase 5 Task 1c): the client
    /// shows `TurnItemCurrentCount` against it. A build without the property never sends it (`absent` in
    /// the layer of 2026-12-04). Nothing for a name that is no node.
    pub(crate) fn set_node_turns(&mut self, name: &str, turns: u8) {
        let place = self
            .actors
            .binary_search_by(|actor| actor.name.as_str().cmp(name));
        if let Ok(index) = place
            && let Some(LevelActorNet {
                rep: LevelRep::GatheringNode(rep),
                ..
            }) = self.actors.get_mut(index)
        {
            rep.turn_item_max_count.set(turns);
        }
    }

    /// What the clients see of the gathering node `name`; `None` for a name that is no node.
    pub(crate) fn node_shown(&self, name: &str) -> Option<NodeShow> {
        let actor = self.actors.iter().find(|actor| actor.name == name)?;
        let LevelRep::GatheringNode(rep) = &actor.rep else {
            return None;
        };
        Some(NodeShow {
            status: *rep.obje_status.value()?,
            left: *rep.turn_item_current_count.value()?,
        })
    }

    /// The name of the actor a client's reference names, by its NetGUID (which the client uses once the
    /// actor's channel is open) or by its path; `None` for anything else.
    pub(crate) fn name_of_request(
        &self,
        cache: &NetGuidCache,
        request: &ObjectRef,
    ) -> Option<&str> {
        let guid = resolve(cache, request, 0)?;
        let index = *self.by_guid.get(&guid)?;
        self.actors.get(index).map(|actor| actor.name.as_str())
    }

    /// Marks which actors interest management opens and closes (`managed` of each index), when
    /// interest management is set up for the zone.
    pub(crate) fn set_interest_managed(&mut self, managed: impl Fn(usize, &LevelActorNet) -> bool) {
        for (index, actor) in self.actors.iter_mut().enumerate() {
            actor.interest_managed = managed(index, actor);
        }
    }

    /// The NPC whose runtime actor id is `actor_id` and its position in the level actors (a TCP
    /// 0x03/0x05 request); `None` for any other id.
    pub(crate) fn npc_entry_by_actor_id(&self, actor_id: u64) -> Option<(usize, &LevelActorNet)> {
        let index = *self.by_actor_id.get(&actor_id)?;
        self.actors.get(index).map(|actor| (index, actor))
    }

    /// Replicate phase: folds the actors' changes into their versions.
    pub(crate) fn fold(&mut self) {
        for actor in &mut self.actors {
            actor.versions.fold(actor.rep.as_dyn_mut());
        }
    }

    /// The NPC a client's `ServerGetNpcClinet` reference names: an `NPC_C` of this level, by its
    /// NetGUID or by its path (with the class checksum, if the client sent one). `None` for
    /// anything else.
    pub(crate) fn npc_of_request(
        &self,
        cache: &NetGuidCache,
        request: &ObjectRef,
    ) -> Option<usize> {
        let guid = resolve(cache, request, 0)?;
        let index = *self.by_guid.get(&guid)?;
        self.actors
            .get(index)
            .filter(|a| a.npc.is_some())
            .map(|_| index)
    }

    /// The `InitNpcClinet` of the NPC at `index`, from its seed; `None` without a seed.
    pub(crate) fn init_npc(&self, index: usize) -> Option<pc::InitNpcClinetParams> {
        let actor = self.actors.get(index)?;
        let seed = actor.npc.as_ref()?.seed.as_ref()?;
        Some(pc::InitNpcClinetParams {
            npc: Some(ObjectRef::new(actor.guid.0)),
            npc_name: Some(FString::new(&seed.name)),
            npc_type: Some(seed.npc_type),
            selling_grup: Some(seed.selling_group),
            npc_level: Some(seed.level),
            npc_title: Some(seed.title),
            box_drop_type: Some(seed.box_drop_type),
        })
    }
}

impl LevelActorNet {
    /// The NPC's entry of s2c 0x03/0x05 (see the module documentation), written from its state and
    /// seed; `Ok(None)` for an actor that is no NPC or an NPC without a seed (it has no HP).
    ///
    /// # Errors
    /// [`SpawnEntryError`] when a value does not fit its wire field.
    pub(crate) fn spawn_list_entry(
        &self,
    ) -> Result<Option<ActorSpawnFullListEntries>, SpawnEntryError> {
        let (Some(npc), LevelRep::Npc(rep)) = (&self.npc, &self.rep) else {
            return Ok(None);
        };
        let Some(seed) = &npc.seed else {
            return Ok(None);
        };
        let points = |value: Option<&i32>, field: &'static str| {
            value
                .and_then(|v| u32::try_from(*v).ok())
                .ok_or(SpawnEntryError::OutOfRange(field))
        };
        let mana = points(
            Some(&seed.maximum_mana.unwrap_or(MANA_UNOBSERVED)),
            "maximum_mana",
        )?;
        Ok(Some(ActorSpawnFullListEntries {
            selector: NPC_LIST_SELECTOR,
            actor_id: npc.actor_id.get(),
            character: ActorSpawnFullListEntriesCharacter {
                max_hp: points(rep.max_hp.value(), "MaxHp")?,
                hp: points(rep.hp.value(), "hp")?,
                // A placed NPC enters the world with full mana, as with full health.
                mana,
                max_mana: mana,
                nation: Nation::try_from(NPC_NATION).map_err(|_| SpawnEntryError::Nation)?,
                unit_type: UnitType::UnitNpc,
                full_body: None,
                short_body: None,
            },
            inner_sub: NPC_LIST_TAIL_KIND,
            post_state_value: None,
            post_state_byte: None,
            actor_name: Some(Vec::new()),
        }))
    }
}

/// The open state of a placed `NPC_C` (see the module documentation).
fn npc_rep(
    guid: NetGuid,
    controller: NetGuid,
    actor_id: ActorId,
    actor: &LevelActor,
    seed: Option<&NpcInitSeed>,
) -> NpcCRep {
    let mut rep = NpcCRep::default();
    rep.remote_role.set(ENetRole::RoleSimulatedProxy);
    rep.role.set(ENetRole::RoleAuthority);
    rep.owner.set(ObjectRef::new(controller.0));
    rep.instigator.set(ObjectRef::new(guid.0));
    rep.controller.set(ObjectRef::new(controller.0));
    rep.b_proxy_is_character_movement_active
        .set(facts::UDP_NPC_CHARACTER_MOVEMENT_ACTIVE);
    // `PackNetworkMovementMode` of a mode other than MOVE_Custom is the mode itself.
    rep.replicated_movement_mode
        .set(u8::from(EMovementMode::MoveWalking));
    rep.i_rep.set(actor_id.irep());
    if let Some(seed) = seed {
        // A placed NPC enters the world at full health.
        rep.hp.set(seed.maximum_health);
        rep.max_hp.set(seed.maximum_health);
    }
    if let Some(npc) = actor.npc_id {
        rep.spawn_s_sid.set(npc.0);
    }
    rep
}

/// Sets what the level gives this NPC beside its state. The text goes out with the flags every
/// recorded one has.
fn present(rep: &mut NpcCRep, values: &NpcPresentation) {
    if let Some(path) = &values.window_path {
        rep.npc_widget.set(SoftObjectPath(FString::new(path)));
    }
    if let Some(nation) = values.nation {
        rep.npc_nation.set(nation);
    }
    if let Some(text) = &values.description {
        rep.npc_description_msg.set(SourceText {
            flags: 0,
            // The official server sends the empty namespace as a string of its terminator alone, not
            // as one of length 0 (all 46 recorded texts).
            namespace: FString::from_ansi_units(vec![0]),
            key: FString::new(&text.key),
            source: FString::new(&text.source),
        });
    }
    if values.is_tutorial {
        rep.is_tutorial_npc.set(true);
    }
}

/// The static NetGUID a client reference names: a NetGUID of the cache, or the default NetGUID with
/// a path whose outer chain resolves and whose checksum (if sent) is the object's. `None` otherwise.
pub(super) fn resolve(
    cache: &NetGuidCache,
    reference: &ObjectRef,
    depth: usize,
) -> Option<NetGuid> {
    if depth > ObjectRef::MAX_DEPTH {
        return None;
    }
    let guid = NetGuid(reference.net_guid);
    if !guid.is_default() {
        return (guid.is_valid() && cache.lookup(guid).is_some()).then_some(guid);
    }
    let path = reference.export.as_ref()?.path.as_ref()?;
    let name = path.name.to_text().ok()?;
    let mut names = if path.outer.net_guid == NetGuid::NULL.0 {
        Vec::new()
    } else {
        let outer = resolve(cache, &path.outer, depth + 1)?;
        names_of(cache, outer)?
    };
    names.push(name);
    let mut chain = names.into_iter();
    let package = chain.next()?;
    let object = chain.fold(
        ObjectPath::package(&package, Load::NoLoad),
        |outer, name| outer.child(&name, Load::NoLoad, NetworkChecksum::NoReplicatedProperties),
    );
    let found = cache.find_static(&object)?;
    let known = cache.lookup(found)?.path.as_ref()?;
    match path.network_checksum {
        Some(checksum) if checksum != known.network_checksum => None,
        _ => Some(found),
    }
}

/// The folder of a World Partition level's cell packages under the level's own package: client
/// 17.0.0 cooks part of a level's actors into `<level>/_Generated_/<cell>` packages (the export of
/// build 2026-12-17, `docs/tools/ro-uexport.md` section 4; the packages the 17.0.0 client names in
/// `ServerUpdateLevelVisibility` in Dorion are all of this form).
const CELL_FOLDER: &str = "/_Generated_/";

/// The name of the actor `path` names directly in a persistent level of the zone's level `level`
/// (whose path is `level_object`): the level's own, named by NetGUID or by path, or the persistent
/// level of one of the level's World Partition cells, which the server never exports, so the client
/// can only name it by path. Client 17.0.0 places Dorion's anvil and fishing areas in cells (the
/// export of build 2026-12-17). `None` for anything else; the caller compares the name with its
/// table (R-PROTO-7).
pub(super) fn level_actor_name(
    cache: &NetGuidCache,
    (level, level_object): (NetGuid, &ObjectPath),
    path: &WirePath,
) -> Option<String> {
    let name = path.name.to_text().ok()?;
    let in_level = resolve(cache, &path.outer, 0) == Some(level)
        || cell_named(level_object, &path.outer).is_some();
    in_level.then_some(name)
}

/// The persistent level of the World Partition cell `cell` of `level_object`'s level: the names,
/// loads and checksums of `level_object` but the package, which is `<level package>/_Generated_/<cell>`
/// (K297).
pub(super) fn cell_level(level_object: &ObjectPath, cell: &str) -> ObjectPath {
    match level_object.outer.as_deref() {
        None => ObjectPath::package(
            &format!("{}{CELL_FOLDER}{cell}", level_object.name),
            level_object.load,
        ),
        Some(outer) => cell_level(outer, cell).child(
            &level_object.name,
            level_object.load,
            level_object.checksum,
        ),
    }
}

/// The cell whose persistent level `reference` names by path, of `level_object`'s level: the names of
/// `level_object` but the package, which is `<level package>/_Generated_/<cell>` with one non-empty
/// cell name. `None` for anything else.
pub(super) fn cell_named(level_object: &ObjectPath, reference: &ObjectRef) -> Option<String> {
    let mut expected = level_object;
    let mut at = reference;
    for _ in 0..=ObjectRef::MAX_DEPTH {
        let path = named_by_path(at)?;
        let name = path.name.to_text().ok()?;
        let Some(outer) = expected.outer.as_deref() else {
            if path.outer.net_guid != NetGuid::NULL.0 {
                return None;
            }
            return name
                .strip_prefix(expected.name.as_str())
                .and_then(|rest| rest.strip_prefix(CELL_FOLDER))
                .filter(|cell| !cell.is_empty() && !cell.contains('/'))
                .map(str::to_owned);
        };
        if name != expected.name {
            return None;
        }
        expected = outer;
        at = &path.outer;
    }
    None
}

/// The path of a reference by path: the default NetGUID with an export that carries a path.
fn named_by_path(reference: &ObjectRef) -> Option<&WirePath> {
    if reference.net_guid != ObjectRef::DEFAULT_GUID {
        return None;
    }
    reference.export.as_ref()?.path.as_ref()
}

/// The names of a static object and its outers, package first.
fn names_of(cache: &NetGuidCache, guid: NetGuid) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let mut at = guid;
    while at.is_valid() {
        if names.len() > ObjectRef::MAX_DEPTH {
            return None;
        }
        let path = cache.lookup(at)?.path.as_ref()?;
        names.push(path.name.to_text().ok()?);
        at = path.outer;
    }
    names.reverse();
    Some(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_content::{NpcDescription, Placement, Rotation};
    use ro_protocol::enums::MmoObjeStatus;

    /// A node of the Dill class (one of the 95 node classes of build 2026-12-17).
    const NODE: &str = "Herbalism_Lv2_Dill_C_3";
    const NODE_CLASS: &str = "Herbalism_Lv2_Dill_C";
    const LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";
    const NO_IDS: ActorIdRange = ActorIdRange {
        first: 257,
        last: 8999,
    };
    const PLAYERS: ActorIdRange = ActorIdRange {
        first: 9000,
        last: 9999,
    };
    const PLACED: PlacedForm = PlacedForm {
        npcs_spawned: false,
        nodes_spawned: false,
    };
    const SPAWNED: PlacedForm = PlacedForm {
        npcs_spawned: false,
        nodes_spawned: true,
    };

    fn node(class: Option<&str>) -> LevelActorSetup {
        LevelActorSetup {
            actor: LevelActor {
                actor_name: NODE.to_owned(),
                actor_class: udp::NATIVE_OBJECT_BASE_ACTOR_C.name.to_owned(),
                npc_id: None,
                placement: Some(Placement {
                    location_cm: Vec3::new(-191_928.0, -48_729.0, 512.0),
                    rotation: Rotation {
                        pitch_deg: 0.0,
                        yaw_deg: 45.0,
                        roll_deg: 0.0,
                    },
                }),
            },
            seed: None,
            is_spawned: false,
            presentation: None,
            blueprint_class: class.map(str::to_owned),
        }
    }

    fn actors(
        setups: Vec<LevelActorSetup>,
        form: PlacedForm,
    ) -> Result<(LevelActors, NetGuidCache), ZoneSetupError> {
        let mut cache = NetGuidCache::new();
        let level = ObjectPath::package(LEVEL, Load::NoLoad);
        let actors = LevelActors::new(setups, &level, &mut cache, NO_IDS, PLAYERS, form)?;
        Ok((actors, cache))
    }

    /// The name and the outer of a cached static object.
    fn named(cache: &NetGuidCache, guid: NetGuid) -> (FString, NetGuid, u32) {
        let path = cache.lookup(guid).unwrap().path.clone().unwrap();
        (path.name, path.outer, path.network_checksum)
    }

    /// Client build 2026-12-17 opens every node as a spawned actor made from its own class's default
    /// object, `/Game/MMO/MMOObje/MineObjects/<X>.Default__<X>_C`, exported with the base record's checksum
    /// (`docs/phase-5/re-gathering.md` section 1a).
    #[test]
    fn a_spawned_node_is_made_from_the_default_object_of_its_own_class() {
        let (actors, cache) = actors(vec![node(Some(NODE_CLASS))], SPAWNED).unwrap();
        let actor = &actors.actors()[0];
        assert!(
            actor.guid.is_dynamic(),
            "a spawned actor has a dynamic NetGUID"
        );
        let spawn = actor.spawn.unwrap();
        assert_eq!(spawn.location, Vec3::new(-191_928.0, -48_729.0, 512.0));
        assert_eq!(spawn.yaw_deg, 45.0);
        let (name, package, checksum) = named(&cache, spawn.archetype);
        assert_eq!(name, FString::new("Default__Herbalism_Lv2_Dill_C"));
        assert_eq!(Some(checksum), udp::NATIVE_OBJECT_BASE_ACTOR_C.checksum);
        let (package_name, outer, package_checksum) = named(&cache, package);
        assert_eq!(
            package_name,
            FString::new("/Game/MMO/MMOObje/MineObjects/Herbalism_Lv2_Dill")
        );
        assert_eq!((outer, package_checksum), (NetGuid::NULL, 0));
        // vacuum guard: the folder is the catalog's
        assert_eq!(
            facts::UDP_GATHERING_NODE_CLASS_PACKAGE_DIR,
            "/Game/MMO/MMOObje/MineObjects"
        );
    }

    /// Client build 2026-12-04 names a node by its path in the level, without spawn information.
    #[test]
    fn a_placed_node_is_named_by_its_path() {
        let (actors, cache) = actors(vec![node(Some(NODE_CLASS))], PLACED).unwrap();
        let actor = &actors.actors()[0];
        assert!(actor.spawn.is_none());
        assert!(!actor.guid.is_dynamic());
        assert_eq!(named(&cache, actor.guid).0, FString::new(NODE));
        // the node of the build the server is built for: the fact of its layer decides
        assert_eq!(
            PlacedForm::BUILD.nodes_spawned,
            facts::UDP_GATHERING_NODE_PLACED_IS_SPAWNED
        );
    }

    /// A spawned node needs its Blueprint class `<X>_C`: the setup is refused, not the node left out.
    #[test]
    fn a_spawned_node_without_its_class_is_refused() {
        for class in [
            None,
            Some(""),
            Some("_C"),
            Some("Herbalism_Lv2_Dill"),
            Some("A/B_C"),
        ] {
            assert_eq!(
                actors(vec![node(class)], SPAWNED).err(),
                Some(ZoneSetupError::NodeWithoutClass(NODE.to_owned())),
                "{class:?}"
            );
        }
        // the placed form does not need it
        assert!(actors(vec![node(None)], PLACED).is_ok());
    }

    /// A node the server moves opens where it stands now, also after it left a player's view; the open
    /// carries the turns of the full node.
    #[test]
    fn a_moved_node_opens_at_its_new_point_with_its_turns() {
        let (mut actors, _cache) = actors(vec![node(Some(NODE_CLASS))], SPAWNED).unwrap();
        let to = Vec3::new(-158_261.0, -27_174.0, 498.0);
        let before = actors.move_node(NODE, to, 90.0).map(|(_, from)| from);
        assert_eq!(before, Some(Vec3::new(-191_928.0, -48_729.0, 512.0)));
        let spawn = actors.actors()[0].spawn.unwrap();
        assert_eq!((spawn.location, spawn.yaw_deg), (to, 90.0));
        actors.set_node_turns(NODE, 6);
        actors.show_node(
            NODE,
            NodeShow {
                status: MmoObjeStatus::WaitPosses,
                left: 6,
            },
        );
        let turns = |actors: &LevelActors| match &actors.actors()[0].rep {
            LevelRep::GatheringNode(rep) => (
                rep.turn_item_max_count.value().copied(),
                rep.turn_item_current_count.value().copied(),
            ),
            _ => panic!("a node"),
        };
        assert_eq!(turns(&actors), (Some(6), Some(6)));
        // a name that is no node changes nothing
        actors.set_node_turns("Nobody", 9);
        assert_eq!(turns(&actors), (Some(6), Some(6)));
    }

    /// The four values of the level go into the state; an unset one stays unset (R-PROTO-1: nothing
    /// is made up), and the two the level never sets are never touched.
    #[test]
    fn an_npc_shows_what_the_level_gives_it_and_nothing_else() {
        let mut rep = NpcCRep::default();
        present(&mut rep, &NpcPresentation::default());
        assert_eq!(rep, NpcCRep::default());

        let values = NpcPresentation {
            window_path: Some("/Game/UI/WBP_List.WBP_List_C".to_owned()),
            nation: Some(Nation::Karus),
            description: Some(NpcDescription {
                key: "0123".to_owned(),
                source: "Welcome".to_owned(),
            }),
            is_tutorial: true,
        };
        present(&mut rep, &values);
        let window = SoftObjectPath(FString::new("/Game/UI/WBP_List.WBP_List_C"));
        assert_eq!(rep.npc_widget.value(), Some(&window));
        assert_eq!(rep.npc_nation.value(), Some(&Nation::Karus));
        let text = rep.npc_description_msg.value().unwrap();
        assert_eq!(text.source, FString::new("Welcome"));
        assert_eq!(text.key, FString::new("0123"));
        assert_eq!(
            (text.flags, &text.namespace),
            (0, &FString::from_ansi_units(vec![0]))
        );
        assert_eq!(rep.is_tutorial_npc.value(), Some(&true));
        assert_eq!(rep.greetings_sound.value(), None);
        assert_eq!(rep.npc_description_empty_msg.value(), None);
    }
}
