//! The dynamic actors of an instance's world on UDP (plan Phase 3 Task 20, pre-flight M5): every
//! actor the server spawns at run time and opens for a connection when it enters the player's view,
//! with its spawn information, and closes again when it leaves it (`G-P3-21`).
//!
//! **One path for every kind.** What differs between the kinds of dynamic actors is behind
//! [`DynamicKind`]: the unit references that are one ([`DynamicKind::of`]), the class of the actor
//! and with it its interest radius and update rate (the class's relevancy facts), the close
//! reason ([`DynamicKind::close_reason`]) and the projection of the actor's state
//! ([`DynamicActors::project`]). Interest management (`instance::visibility`) and the observer
//! index (`instance::observers`) see only unit references and these answers, and the UDP session
//! opens, updates and closes every kind alike (`zone::udp_join`, `ActorKey::Dynamic`). Spawned
//! NPCs (`UnitRef::Npc`, `BP_NPC_Base_C`) are the first kind; the loot box (`UnitRef::LootBox`,
//! `DropBox_C`, Phase 3 Task 30) the second, a hired merchant and the figure of a player's orders in the
//! marketplace (`UnitRef::Merchant`, Phase 6 Tasks 16b and 17) the third and fourth, a summoned pet (`UnitRef::Pet`,
//! `Pet_C`, Phase 4 Task 13) the fifth; they close as a loot box does (`guessed`; the pet observed).
//!
//! A loot box's channel closes with `Destroyed` when its life ends (the box is removed) and with
//! `Relevancy` when it leaves the viewer (official session 2026-12-12, `official-session-mining.md`
//! §12: both reasons on `DropBox_C` channels).
//!
//! **Projection.** At the end of every apply the instance projects each dynamic actor into its
//! entry here (R-ARCH-4): the entity writes its replicated state ([`crate::npc::Npc::replicate`]) and
//! where it stands, for the spawn information of an open. A kind's actors that no longer exist
//! leave; every connection closes their channels (`zone::udp_join`). The NetGUID of an actor is the
//! entity's own (allocated once when it spawned), so a reopen names the same NetGUID.
//!
//! **Close reason.** A spawned NPC's channel closes with `Relevancy`: all 139 captured closes of a
//! `BP_NPC_Base_C` channel carry it, kills included (`docs/phase-3/observation-offline.md` §6), and
//! the channel stays open through the death, the corpse's end (`bHidden`) and the respawn. A body
//! that never respawns (removed after its corpse time) was not captured; its channel closes with
//! `Relevancy` too, the only reason seen on the class (guessed, `docs/phase-3/guessed-values.md`).
//!
//! **A castle gate** (CW-DOOR) is a spawned NPC's body whose actor the level places: its entry here is
//! [`DynamicActor::is_placed`], opened by its path without spawn information, with the door's class and its state
//! ([`DynamicRep::Gate`]). Its channel closes as a spawned NPC's does: the client keeps the door it loaded with the
//! level.

use std::collections::BTreeMap;

use glam::Vec3;
use ro_net_ue::replication::ChangeVersions;
use ro_net_ue::{NetGuid, NetGuidCache};
use ro_protocol::enums::EChannelCloseReason;
use ro_protocol::rep::Replicated;
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::{
    self as classes, BpCastleDefenseWarInteractableDoorCRep, BpNpcBaseCRep, DropBoxCRep,
    MerchantProxyCRep, MerchantProxyLiteCRep,
};

use super::world_actors::{ZoneSetupError, archetype};
use crate::instance::DisappearReason;
use crate::loot::{LootBox, LootBoxId};
use crate::npc::NpcArena;
use crate::npc::replicated::{
    GATE_ACTOR_CLASS, GATE_RPC_NET_CACHE_CLASS, NPC_ACTOR_CLASS, RPC_NET_CACHE_CLASS,
};
use crate::pet::Pets;
use crate::social::market::{MerchantKey, MerchantKind};
use crate::stall::merchant::{Body, Standing};
use crate::unit::UnitRef;

/// A kind of dynamic actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DynamicKind {
    /// A spawned NPC (`UnitRef::Npc`): an actor of `BP_NPC_Base_C`.
    Npc,
    /// A loot box (`UnitRef::LootBox`): an actor of `DropBox_C` (Task 30).
    LootBox,
    /// A hired merchant (`UnitRef::Merchant`): an actor of `MerchantProxy_C`.
    Hired,
    /// The orders of a player (`UnitRef::Merchant`): an actor of `MerchantProxyLite_C`.
    Orders,
    /// A pet (`UnitRef::Pet`): an actor of `Pet_C` (Phase 4 Task 13).
    Pet,
}

impl DynamicKind {
    /// Every kind.
    pub const ALL: [Self; 5] = [
        Self::Npc,
        Self::LootBox,
        Self::Hired,
        Self::Orders,
        Self::Pet,
    ];

    /// The kind of `unit`, if it is a dynamic actor.
    pub fn of(unit: UnitRef) -> Option<Self> {
        match unit {
            UnitRef::Npc(_) => Some(Self::Npc),
            UnitRef::LootBox(_) => Some(Self::LootBox),
            UnitRef::Merchant(key) => match key.kind {
                MerchantKind::Hired => Some(Self::Hired),
                MerchantKind::Orders => Some(Self::Orders),
                // The player itself shows it.
                MerchantKind::Attended => None,
            },
            UnitRef::Pet(_) => Some(Self::Pet),
            UnitRef::Player(_) | UnitRef::Level(_) => None,
        }
    }

    /// The class of the kind's actors.
    pub fn class(self) -> &'static ClassInfo {
        match self {
            Self::Npc => NPC_ACTOR_CLASS,
            Self::LootBox => &classes::DROP_BOX_C,
            Self::Hired => &classes::MERCHANT_PROXY_C,
            Self::Orders => &classes::MERCHANT_PROXY_LITE_C,
            Self::Pet => &classes::PET_C,
        }
    }

    /// The kind's name in the appear and disappear lines and the channel lines.
    pub fn log_name(self) -> &'static str {
        match self {
            Self::Npc => "spawned_npc",
            Self::LootBox => "loot_box",
            Self::Hired => "hired_merchant",
            Self::Orders => "market_orders",
            Self::Pet => "pet",
        }
    }

    /// The close reason of a channel whose actor of this kind disappeared (see the module
    /// documentation).
    pub fn close_reason(self, reason: DisappearReason) -> EChannelCloseReason {
        match (self, reason) {
            // A pet that is called back: `Destroyed`, as the actor it is ends (observed: three
            // closes of the recording of 2026-12-22).
            (
                Self::LootBox | Self::Hired | Self::Orders | Self::Pet,
                DisappearReason::Left | DisappearReason::Removed,
            ) => EChannelCloseReason::Destroyed,
            (
                Self::Npc,
                DisappearReason::OutOfRange | DisappearReason::Left | DisappearReason::Removed,
            ) => EChannelCloseReason::Relevancy,
            (
                Self::LootBox | Self::Hired | Self::Orders | Self::Pet,
                DisappearReason::OutOfRange,
            ) => EChannelCloseReason::Relevancy,
        }
    }
}

/// The replicated state of a dynamic actor, by kind.
#[derive(Debug)]
pub(crate) enum DynamicRep {
    /// A spawned NPC, or a pet: `Pet_C` owns no net field (`crate::pet::wire`).
    Npc(Box<BpNpcBaseCRep>),
    /// A castle gate's placed door (CW-DOOR).
    Gate(Box<BpCastleDefenseWarInteractableDoorCRep>),
    LootBox(Box<DropBoxCRep>),
    Hired(Box<MerchantProxyCRep>),
    Orders(Box<MerchantProxyLiteCRep>),
}

impl DynamicRep {
    pub(crate) fn as_dyn(&self) -> &dyn Replicated {
        match self {
            Self::Npc(rep) => rep.as_ref(),
            Self::Gate(rep) => rep.as_ref(),
            Self::LootBox(rep) => rep.as_ref(),
            Self::Hired(rep) => rep.as_ref(),
            Self::Orders(rep) => rep.as_ref(),
        }
    }

    fn as_dyn_mut(&mut self) -> &mut dyn Replicated {
        match self {
            Self::Npc(rep) => rep.as_mut(),
            Self::Gate(rep) => rep.as_mut(),
            Self::LootBox(rep) => rep.as_mut(),
            Self::Hired(rep) => rep.as_mut(),
            Self::Orders(rep) => rep.as_mut(),
        }
    }
}

/// One dynamic actor as the connections see it.
#[derive(Debug)]
pub(crate) struct DynamicActor {
    pub(crate) kind: DynamicKind,
    /// The actor's NetGUID (the entity's own).
    pub(crate) guid: NetGuid,
    pub(crate) rep: DynamicRep,
    pub(crate) versions: ChangeVersions,
    /// Its default sub-objects, announced with an empty content block in its open.
    pub(crate) sub_objects: Vec<NetGuid>,
    /// Where it stands, its facing and its velocity, for the spawn information of an open.
    pub(crate) location: Vec3,
    pub(crate) yaw_deg: f32,
    pub(crate) velocity: Option<Vec3>,
    /// The NetGUID of an actor whose channel a connection must have open before it opens this one: a
    /// pet's client looks its owner up when the pet appears.
    pub(crate) after: Option<NetGuid>,
    /// Its actor is placed in the level and loaded by the client with it (a castle gate, CW-DOOR): opened by its path,
    /// without spawn information.
    pub(crate) is_placed: bool,
}

impl DynamicActor {
    /// The class whose records an RPC on the actor's channel is written with: `NPC_C`'s records with the cache size of
    /// a spawned NPC's or a castle gate's class (G-P3-36); `None` for an actor that is no NPC body.
    pub(crate) fn npc_rpc_class(&self) -> Option<&'static ClassInfo> {
        match self.rep {
            DynamicRep::Npc(_) => Some(RPC_NET_CACHE_CLASS),
            DynamicRep::Gate(_) => Some(GATE_RPC_NET_CACHE_CLASS),
            DynamicRep::LootBox(_) | DynamicRep::Hired(_) | DynamicRep::Orders(_) => None,
        }
    }
}

/// The dynamic actors of an instance (apply-phase projections) and the archetypes of their
/// classes.
#[derive(Debug, Default)]
pub(crate) struct DynamicActors {
    actors: BTreeMap<UnitRef, DynamicActor>,
    /// The archetype (`Default__<Class>`) NetGUID of each kind that has had an actor.
    archetypes: Vec<(DynamicKind, NetGuid)>,
}

impl DynamicActors {
    /// The archetype NetGUID of `kind` from the instance's cache, assigned at the kind's first actor
    /// (an instance that never spawns one keeps the NetGUIDs of the world as before).
    ///
    /// # Errors
    /// [`ZoneSetupError`] when the class path is not a package path or the cache refuses it.
    pub(crate) fn ensure_archetype(
        &mut self,
        kind: DynamicKind,
        cache: &mut NetGuidCache,
    ) -> Result<NetGuid, ZoneSetupError> {
        if let Some(guid) = self.archetype(kind) {
            return Ok(guid);
        }
        let guid = cache.assign_static(&archetype(kind.class())?)?;
        self.archetypes.push((kind, guid));
        Ok(guid)
    }

    /// The archetype NetGUID of `kind`.
    pub(crate) fn archetype(&self, kind: DynamicKind) -> Option<NetGuid> {
        self.archetypes
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, guid)| *guid)
    }

    /// The actor of `unit`, if it exists.
    pub(crate) fn get(&self, unit: UnitRef) -> Option<&DynamicActor> {
        self.actors.get(&unit)
    }

    /// Apply phase, end: projects every replicated spawned NPC, loot box, merchant and pet into its actor (the
    /// entity writes its state, R-ARCH-4); one that is gone leaves. A body keeps its NetGUID for its
    /// life, so an entry is replaced only when the arena reused a key for a new body.
    pub(crate) fn project(
        &mut self,
        npcs: &NpcArena,
        boxes: &BTreeMap<LootBoxId, LootBox>,
        merchants: &BTreeMap<MerchantKey, Standing>,
        pets: &Pets,
    ) {
        self.actors.retain(|unit, actor| match (unit, actor.kind) {
            (UnitRef::Npc(key), DynamicKind::Npc) => npcs
                .get(*key)
                .is_some_and(|npc| npc.net.net_guid == actor.guid),
            (UnitRef::LootBox(id), DynamicKind::LootBox) => {
                boxes.get(id).is_some_and(|b| b.net_guid == actor.guid)
            }
            (UnitRef::Merchant(key), DynamicKind::Hired | DynamicKind::Orders) => merchants
                .get(key)
                .is_some_and(|standing| standing.net_guid() == actor.guid),
            (UnitRef::Pet(id), DynamicKind::Pet) => pets
                .get(*id)
                .is_some_and(|pet| pet.net.net_guid == actor.guid),
            _ => false,
        });
        for (id, bx) in boxes {
            if !bx.net_guid.is_dynamic() {
                continue;
            }
            let actor = self
                .actors
                .entry(UnitRef::LootBox(*id))
                .or_insert_with(|| DynamicActor {
                    kind: DynamicKind::LootBox,
                    guid: bx.net_guid,
                    rep: DynamicRep::LootBox(Box::default()),
                    versions: ChangeVersions::new(DynamicKind::LootBox.class()),
                    sub_objects: Vec::new(),
                    location: bx.position,
                    yaw_deg: 0.0,
                    velocity: None,
                    after: None,
                    is_placed: false,
                });
            if let DynamicRep::LootBox(rep) = &mut actor.rep {
                bx.replicate(rep);
            }
        }
        for (key, standing) in merchants {
            if !standing.net_guid().is_dynamic() {
                continue;
            }
            let actor = self
                .actors
                .entry(UnitRef::Merchant(*key))
                .or_insert_with(|| {
                    let (kind, rep, sub_objects) = match &standing.body {
                        Body::Hired(net, _) => {
                            let rep = DynamicRep::Hired(Box::default());
                            (DynamicKind::Hired, rep, vec![net.behavior])
                        }
                        Body::Orders(_) => {
                            let rep = DynamicRep::Orders(Box::default());
                            (DynamicKind::Orders, rep, Vec::new())
                        }
                    };
                    DynamicActor {
                        kind,
                        guid: standing.net_guid(),
                        rep,
                        versions: ChangeVersions::new(kind.class()),
                        sub_objects,
                        location: standing.position(),
                        yaw_deg: standing.yaw_deg(),
                        velocity: None,
                        after: None,
                        is_placed: false,
                    }
                });
            match &mut actor.rep {
                DynamicRep::Hired(rep) => standing.replicate_hired(rep),
                DynamicRep::Orders(rep) => standing.replicate_orders(rep),
                DynamicRep::Npc(_) | DynamicRep::Gate(_) | DynamicRep::LootBox(_) => {}
            }
        }
        for pet in pets.iter().filter(|pet| pet.net.is_replicated()) {
            let actor = self
                .actors
                .entry(UnitRef::Pet(pet.id))
                .or_insert_with(|| DynamicActor {
                    kind: DynamicKind::Pet,
                    guid: pet.net.net_guid,
                    rep: DynamicRep::Npc(Box::default()),
                    versions: ChangeVersions::new(NPC_ACTOR_CLASS),
                    sub_objects: vec![pet.net.behavior],
                    location: pet.position,
                    yaw_deg: pet.yaw_deg,
                    velocity: None,
                    after: None,
                    is_placed: false,
                });
            if let DynamicRep::Npc(rep) = &mut actor.rep {
                pet.replicate(rep);
            }
            actor.location = pet.position;
            actor.yaw_deg = pet.yaw_deg;
            actor.velocity = pet.velocity;
            actor.after = Some(pet.owner_pawn);
        }
        for (key, npc) in npcs.iter() {
            if !npc.net.is_replicated() {
                continue;
            }
            let actor = self.actors.entry(UnitRef::Npc(key)).or_insert_with(|| {
                // CW-DOOR: a castle gate replicates on its placed door, with the door's class.
                let (rep, class, sub_objects) = match npc.net.gate {
                    Some(_) => (
                        DynamicRep::Gate(Box::default()),
                        GATE_ACTOR_CLASS,
                        Vec::new(),
                    ),
                    None => (
                        DynamicRep::Npc(Box::default()),
                        DynamicKind::Npc.class(),
                        vec![npc.net.behavior],
                    ),
                };
                DynamicActor {
                    kind: DynamicKind::Npc,
                    guid: npc.net.net_guid,
                    rep,
                    versions: ChangeVersions::new(class),
                    sub_objects,
                    location: npc.unit.position,
                    yaw_deg: npc.unit.yaw_deg,
                    velocity: None,
                    after: None,
                    is_placed: npc.net.gate.is_some(),
                }
            });
            match &mut actor.rep {
                DynamicRep::Npc(rep) => npc.replicate(rep),
                DynamicRep::Gate(rep) => npc.replicate_gate(rep),
                DynamicRep::LootBox(_) | DynamicRep::Hired(_) | DynamicRep::Orders(_) => {}
            }
            actor.location = npc.unit.position;
            actor.yaw_deg = npc.unit.yaw_deg;
            actor.velocity = npc.unit.motion.velocity;
        }
    }

    /// Replicate phase: folds the actors' changes into their versions.
    pub(crate) fn fold(&mut self) {
        for actor in self.actors.values_mut() {
            actor.versions.fold(actor.rep.as_dyn_mut());
        }
    }
}
