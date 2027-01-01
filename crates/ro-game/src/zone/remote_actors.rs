//! Remote players and interest-managed level actors on UDP (Phase 2 Task 19; spec 9.4–9.5).
//!
//! **What another connection gets.** A player's actors replicate to its own connection only
//! (`zone::udp_join`); every other connection gets only its pawn (`ModularPlayerCharacter_C`), as a
//! simulated proxy: the pawn's `MMOPlayerState_C` is `bOnlyRelevantToOwner` (R-15, catalog fact
//! `udp.relevancy.mmo_player_state_c.only_relevant_to_owner`), and the controller is relevant to
//! its owner only. The remote pawn is a projection of the subject's [`Player`]
//! ([`Player::replicate_remote`], R-ARCH-4) kept once per instance ([`RemotePawns`], beside the
//! level actors in [`ZoneNet`](super::world_actors::ZoneNet)); each connection tracks what it has
//! of it (`RepShadow` per channel, spec 9.4). The pawn's `Owner`, `Controller` and `PlayerState`
//! name the subject's controller and PlayerState, which the viewer's connection never opens: the
//! client keeps those references unmapped, as with the official server (49 captured remote pawn
//! opens of `zone-20261204-141121-multi`, prototype `data/pcap-actor-opens-walk.jsonl`, name
//! NetGUIDs that no bunch of the connection exports; none of them carries `mana` or `MaxMana`,
//! which supports their `owner_only` condition, G-P2-18).
//!
//! **Open and close by interest.** Interest management (`instance::visibility`, Task 14) tells
//! [`UdpChannels`], an [`AppearSink`], which subjects appear to and disappear from a viewer; the
//! sink records them in the viewer's UDP session, which opens and closes the channels in its
//! replicate phase from the projected state (Task 14 review M-3). A subject whose pawn does not
//! exist yet (its client has not joined) is opened once it does; a subject whose pawn changed (a new
//! UDP session of that player) is closed and opened again. The close is the channel close
//! (`EChannelCloseReason::Relevancy` when the subject went out of range, `Destroyed` when it left
//! the instance); `DestructionInfo` is not sent without evidence (plan Task 19 addition (5),
//! G-X-04). A placed level actor (a net-startup actor) is never closed once opened: out of view its
//! property updates wait, back in view they resume (Task 19 review I-2; observed in official
//! session 2, `docs/phase-2/blockers.md` R-01 #12, and the engine's startup-actor rule).
//!
//! **Relevancy of the classes** ([`class_relevancy`]): the catalog's relevancy facts (Task 16, the
//! class defaults read live, R-01). A pawn or `NPC_C` enters inside 80 m (the square root of
//! `NetCullDistanceSquared`), a hired `MerchantProxy_C` inside 80 m, `MerchantProxyLite_C` inside 150 m; `WorldSettings` and
//! `SocialGameState_C` are always relevant and opened at the join. A replicated level class
//! without relevancy facts is refused at boot ([`InterestTuning::setup`]) unless the configuration
//! names it among the classes opened at the join (the chat areas until Phase 2 Task 8a reads their
//! class defaults; guessed, `docs/phase-2/guessed-values.md`).
//!
//! **Update rate** ([`update_every_ticks`]): an actor's property updates go out at most at its
//! class's `NetUpdateFrequency` (pawn and `NPC_C` 5 Hz, `MMOPlayerState_C` 2 Hz,
//! `MerchantProxyLite_C` 100 Hz, R-01; closes G-P2-20); `SocialGameState_C` at the observed
//! `udp.net_update_hz`. A class without a known frequency is considered every tick. Opens and RPCs
//! are not paced.

use crate::instance::{
    AppearSink, DisappearReason, Instance, InterestRadii, InterestSetup, OpenBudget,
};
use crate::interest::{InterestConfig, InterestRadius};
use crate::npc::replicated::NAMED_BODY_CLASSES;
use crate::player::{Player, PlayerActorIds};
use crate::unit::{PlayerId, UnitRef};
use crate::zone::dynamic_actors::DynamicKind;
use glam::Vec3;
use ro_net_ue::NetGuid;
use ro_net_ue::replication::ChangeVersions;
use ro_protocol::enums::EChannelCloseReason;
use ro_protocol::facts;
use ro_protocol::udp::{self, ModularPlayerCharacterCRep};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const _: () = assert!(
    facts::UDP_RELEVANCY_WORLD_SETTINGS_ALWAYS_RELEVANT
        && facts::UDP_RELEVANCY_SOCIAL_GAME_STATE_C_ALWAYS_RELEVANT,
    "WorldSettings and SocialGameState_C are opened at the join"
);
const _: () = assert!(
    facts::UDP_RELEVANCY_MMO_PLAYER_STATE_C_ONLY_RELEVANT_TO_OWNER
        && !facts::UDP_RELEVANCY_MODULAR_PLAYER_CHARACTER_C_ONLY_RELEVANT_TO_OWNER,
    "only the pawn of a player is opened for other connections, never its PlayerState"
);

/// The relevancy of a replicated class: the catalog facts `udp.relevancy.<class>.*` (Task 16).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClassRelevancy {
    /// `NetCullDistanceSquared`, in cm²; `None` for a class the facts give only `bAlwaysRelevant`.
    pub net_cull_distance_sq: Option<i64>,
    /// `bAlwaysRelevant`.
    pub always_relevant: bool,
    /// `bOnlyRelevantToOwner`.
    pub only_relevant_to_owner: bool,
    /// `NetUpdateFrequency`, updates per second; `None` when not read.
    pub net_update_frequency: Option<f64>,
}

impl ClassRelevancy {
    /// The enter radius: the square root of `NetCullDistanceSquared`, rounded down; `None` without
    /// a cull distance or for a value outside `u32`.
    pub fn enter_radius(&self) -> Option<InterestRadius> {
        let squared = u64::try_from(self.net_cull_distance_sq?).ok()?;
        let enter_cm = u32::try_from(squared.isqrt()).ok()?;
        Some(InterestRadius { enter_cm })
    }
}

/// The relevancy facts of `class`; `None` for a class the catalog has none for.
pub fn class_relevancy(class: &str) -> Option<ClassRelevancy> {
    let measured = |sq, always, owner, hz| ClassRelevancy {
        net_cull_distance_sq: Some(sq),
        always_relevant: always,
        only_relevant_to_owner: owner,
        net_update_frequency: Some(hz),
    };
    let always = ClassRelevancy {
        net_cull_distance_sq: None,
        always_relevant: true,
        only_relevant_to_owner: false,
        net_update_frequency: None,
    };
    Some(match class {
        c if c == udp::MODULAR_PLAYER_CHARACTER_C.name => measured(
            facts::UDP_RELEVANCY_MODULAR_PLAYER_CHARACTER_C_NET_CULL_DISTANCE_SQ,
            facts::UDP_RELEVANCY_MODULAR_PLAYER_CHARACTER_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_MODULAR_PLAYER_CHARACTER_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_MODULAR_PLAYER_CHARACTER_C_NET_UPDATE_FREQUENCY,
        ),
        c if c == udp::MMO_PLAYER_STATE_C.name => measured(
            facts::UDP_RELEVANCY_MMO_PLAYER_STATE_C_NET_CULL_DISTANCE_SQ,
            facts::UDP_RELEVANCY_MMO_PLAYER_STATE_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_MMO_PLAYER_STATE_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_MMO_PLAYER_STATE_C_NET_UPDATE_FREQUENCY,
        ),
        c if c == udp::NPC_C.name => measured(
            facts::UDP_RELEVANCY_NPC_C_NET_CULL_DISTANCE_SQ,
            facts::UDP_RELEVANCY_NPC_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_NPC_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_NPC_C_NET_UPDATE_FREQUENCY,
        ),
        c if c == udp::BP_NPC_BASE_C.name => measured(
            facts::UDP_RELEVANCY_BP_NPC_BASE_C_NET_CULL_DISTANCE_SQ,
            facts::UDP_RELEVANCY_BP_NPC_BASE_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_BP_NPC_BASE_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_BP_NPC_BASE_C_NET_UPDATE_FREQUENCY,
        ),
        // A hired merchant (Phase 6): its class default object keeps the values of BP_NPC_Base_C.
        c if c == udp::MERCHANT_PROXY_C.name => measured(
            facts::UDP_RELEVANCY_MERCHANT_PROXY_C_NET_CULL_DISTANCE_SQ,
            facts::UDP_RELEVANCY_MERCHANT_PROXY_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_MERCHANT_PROXY_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_MERCHANT_PROXY_C_NET_UPDATE_FREQUENCY,
        ),
        c if c == udp::MERCHANT_PROXY_LITE_C.name => measured(
            facts::UDP_RELEVANCY_MERCHANT_PROXY_LITE_C_NET_CULL_DISTANCE_SQ,
            facts::UDP_RELEVANCY_MERCHANT_PROXY_LITE_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_MERCHANT_PROXY_LITE_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_MERCHANT_PROXY_LITE_C_NET_UPDATE_FREQUENCY,
        ),
        c if c == udp::SOCIAL_GAME_STATE_C.name => ClassRelevancy {
            // Its `NetUpdateFrequency` is not read; the observed rate (`udp.net_update_hz`).
            #[expect(
                clippy::cast_precision_loss,
                reason = "a small observed rate, exact in f64"
            )]
            net_update_frequency: Some(facts::UDP_NET_UPDATE_HZ as f64),
            ..always
        },
        c if c == udp::DROP_BOX_C.name => measured(
            facts::UDP_RELEVANCY_DROP_BOX_C_NET_CULL_DISTANCE_SQ,
            facts::UDP_RELEVANCY_DROP_BOX_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_DROP_BOX_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_DROP_BOX_C_NET_UPDATE_FREQUENCY,
        ),
        // The gathering nodes (Phase 5 Task 15b).
        c if c == udp::NATIVE_OBJECT_BASE_ACTOR_C.name => measured(
            facts::UDP_RELEVANCY_NATIVE_OBJECT_BASE_ACTOR_C_NET_CULL_DISTANCE_SQ,
            facts::UDP_RELEVANCY_NATIVE_OBJECT_BASE_ACTOR_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_NATIVE_OBJECT_BASE_ACTOR_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_NATIVE_OBJECT_BASE_ACTOR_C_NET_UPDATE_FREQUENCY,
        ),
        // The bases of Titan's Arena (RE-TA-1, RE-TA-6): the AActor defaults until a live read.
        c if c == udp::FIVE_CLANS_TOWN_ARENA_C.name => measured(
            facts::UDP_RELEVANCY_FIVE_CLANS_TOWN_ARENA_C_NET_CULL_DISTANCE_SQ,
            facts::UDP_RELEVANCY_FIVE_CLANS_TOWN_ARENA_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_FIVE_CLANS_TOWN_ARENA_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_FIVE_CLANS_TOWN_ARENA_C_NET_UPDATE_FREQUENCY,
        ),
        // The portal gates (BATCH21-L): the element classes keep BP_PortalGate_C's values (read live in all four).
        c if NAMED_BODY_CLASSES
            .iter()
            .any(|body| body.portal_gate && body.actor.name == c) =>
        {
            measured(
                facts::UDP_RELEVANCY_BP_PORTAL_GATE_C_NET_CULL_DISTANCE_SQ,
                facts::UDP_RELEVANCY_BP_PORTAL_GATE_C_ALWAYS_RELEVANT,
                facts::UDP_RELEVANCY_BP_PORTAL_GATE_C_ONLY_RELEVANT_TO_OWNER,
                facts::UDP_RELEVANCY_BP_PORTAL_GATE_C_NET_UPDATE_FREQUENCY,
            )
        }
        // The Monument of Fate (BATCH21-L): BP_NPC_Base_C's values until a live read of its class default object.
        c if c == udp::ROCO_MONIMENT_BASE_C.name => measured(
            facts::UDP_RELEVANCY_ROCO_MONIMENT_BASE_C_NET_CULL_DISTANCE_SQ,
            facts::UDP_RELEVANCY_ROCO_MONIMENT_BASE_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_ROCO_MONIMENT_BASE_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_ROCO_MONIMENT_BASE_C_NET_UPDATE_FREQUENCY,
        ),
        c if c == udp::PET_C.name => measured(
            facts::UDP_RELEVANCY_PET_C_NET_CULL_DISTANCE_SQ,
            facts::UDP_RELEVANCY_PET_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_PET_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_PET_C_NET_UPDATE_FREQUENCY,
        ),
        c if c == udp::WORLD_SETTINGS.name => always,
        _ => return None,
    })
}

/// How many ticks apart an actor of `class` is considered for property updates at `tick_hz`: its
/// `NetUpdateFrequency` as whole ticks, at least 1; 1 for a class without a known frequency.
pub fn update_every_ticks(class: &str, tick_hz: u32) -> u64 {
    let Some(hz) = class_relevancy(class).and_then(|r| r.net_update_frequency) else {
        return 1;
    };
    let every = (f64::from(tick_hz) / hz).floor();
    if !every.is_finite() || every < 1.0 {
        return 1;
    }
    if every >= f64::from(u32::MAX) {
        return u64::from(u32::MAX);
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a finite whole number in 1..u32::MAX, checked above"
    )]
    let every = every as u64;
    every
}

/// The `[interest]` configuration section: the tunables of interest management (all guessed,
/// `docs/phase-2/guessed-values.md`); the class radii come from the relevancy facts.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterestTuning {
    /// Grid cell, hysteresis, cap and update period.
    pub grid: InterestConfig,
    /// The appears per connection per tick.
    pub budget: OpenBudget,
    /// How long a subject stays visible beyond its exit radius, in milliseconds (`RelevantTimeout`).
    pub relevant_timeout_ms: u32,
    /// Replicated level classes the catalog has no relevancy facts for, opened at the join like
    /// an always-relevant class (guessed; Phase 2 Task 8a replaces each with its facts). A class
    /// named here that has facts is refused, so a stale entry cannot hide them.
    pub join_classes: Vec<String>,
}

/// Why an instance's interest management could not be set up from the facts.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RelevancyError {
    /// A replicated level class has no relevancy facts and is not opened at the join by
    /// configuration (plan Task 19 addition (4)).
    #[error(
        "replicated level class `{0}` has no relevancy facts and is not in interest.join_classes"
    )]
    NoRelevancy(String),
    /// A class in `interest.join_classes` has relevancy facts.
    #[error("class `{0}` in interest.join_classes has relevancy facts; remove it from the list")]
    JoinClassMeasured(String),
    /// A level class is relevant to its owner only; a placed actor has no owner.
    #[error("level class `{0}` is relevant to its owner only")]
    OwnerOnly(String),
    /// A class's cull distance does not give a radius.
    #[error("class `{0}` has no usable cull distance")]
    NoRadius(String),
}

impl InterestTuning {
    /// The interest setup of an instance whose level places actors of `level_classes`: the
    /// player pawn's radius, each level class's from its relevancy facts, and the radius of every
    /// kind of dynamic actor the instance may spawn (`zone::dynamic_actors::DynamicKind`, Phase 3
    /// Task 20). An always-relevant class and a class of [`join_classes`](Self::join_classes) get no
    /// radius: they are opened at the join.
    ///
    /// # Errors
    /// [`RelevancyError`] for a class without facts that is not opened at the join, a measured
    /// class in `join_classes`, an owner-only level or dynamic class, or a cull distance without a
    /// radius.
    pub fn setup<'a>(
        &self,
        level_classes: impl IntoIterator<Item = &'a str>,
    ) -> Result<InterestSetup, RelevancyError> {
        let pawn = udp::MODULAR_PLAYER_CHARACTER_C.name;
        let player_pawn = class_relevancy(pawn)
            .and_then(|r| r.enter_radius())
            .ok_or_else(|| RelevancyError::NoRadius(pawn.to_owned()))?;
        for class in &self.join_classes {
            if class_relevancy(class).is_some() {
                return Err(RelevancyError::JoinClassMeasured(class.clone()));
            }
        }
        let classes: BTreeSet<&str> = level_classes.into_iter().collect();
        let mut radii = BTreeMap::new();
        for class in classes {
            let Some(relevancy) = class_relevancy(class) else {
                if self.join_classes.iter().any(|c| c == class) {
                    continue;
                }
                return Err(RelevancyError::NoRelevancy(class.to_owned()));
            };
            if relevancy.only_relevant_to_owner {
                return Err(RelevancyError::OwnerOnly(class.to_owned()));
            }
            if relevancy.always_relevant {
                continue;
            }
            let radius = relevancy
                .enter_radius()
                .ok_or_else(|| RelevancyError::NoRadius(class.to_owned()))?;
            radii.insert(class.to_owned(), radius);
        }
        let mut dynamic_classes = BTreeMap::new();
        // Every kind's class, and the classes a spawned NPC's point or template may name (BATCH21-L).
        let named = NAMED_BODY_CLASSES.iter().map(|body| body.actor.name);
        for class in DynamicKind::ALL
            .iter()
            .map(|kind| kind.class().name)
            .chain(named)
        {
            let relevancy = class_relevancy(class)
                .ok_or_else(|| RelevancyError::NoRelevancy(class.to_owned()))?;
            if relevancy.only_relevant_to_owner {
                return Err(RelevancyError::OwnerOnly(class.to_owned()));
            }
            let radius = relevancy
                .enter_radius()
                .ok_or_else(|| RelevancyError::NoRadius(class.to_owned()))?;
            dynamic_classes.insert(class.to_owned(), radius);
        }
        Ok(InterestSetup {
            config: self.grid,
            budget: self.budget,
            relevant_timeout_ms: self.relevant_timeout_ms,
            radii: InterestRadii {
                player_pawn,
                level_classes: radii,
                dynamic_classes,
            },
        })
    }
}

/// The close reason of a channel whose subject disappeared.
pub(crate) fn close_reason(reason: DisappearReason) -> EChannelCloseReason {
    match reason {
        DisappearReason::OutOfRange => EChannelCloseReason::Relevancy,
        DisappearReason::Left | DisappearReason::Removed => EChannelCloseReason::Destroyed,
    }
}

/// One player's pawn as other connections see it.
#[derive(Debug)]
pub(crate) struct RemotePawn {
    /// The pawn's NetGUID (the subject's session assigned it).
    pub(crate) guid: NetGuid,
    pub(crate) rep: ModularPlayerCharacterCRep,
    pub(crate) versions: ChangeVersions,
    /// Where the pawn is and its facing, for the spawn information of an open.
    pub(crate) location: Vec3,
    pub(crate) yaw_deg: f32,
}

/// The pawns of the instance's players as other connections see them (apply-phase projections).
#[derive(Debug, Default)]
pub(crate) struct RemotePawns {
    pawns: HashMap<PlayerId, RemotePawn>,
    /// The players projected in this tick (kept for its allocation, R-RUST-7).
    present: HashSet<PlayerId>,
}

impl RemotePawns {
    /// Apply phase, end: projects every player whose actors exist (`ids`) into its remote pawn; a
    /// pawn whose NetGUID changed starts anew (its connections reopen it), a player without actors
    /// or gone has none.
    pub(crate) fn project<'a>(
        &mut self,
        players: impl Iterator<Item = (PlayerId, &'a Player, PlayerActorIds)>,
    ) {
        self.present.clear();
        for (id, player, ids) in players {
            self.present.insert(id);
            let pawn = self
                .pawns
                .entry(id)
                .and_modify(|p| {
                    if p.guid != ids.pawn {
                        *p = RemotePawn::new(ids.pawn);
                    }
                })
                .or_insert_with(|| RemotePawn::new(ids.pawn));
            player.replicate_remote(&ids, &mut pawn.rep);
            pawn.location = player.unit.position;
            pawn.yaw_deg = player.unit.yaw_deg;
        }
        let present = &self.present;
        self.pawns.retain(|id, _| present.contains(id));
    }

    /// Replicate phase: folds the pawns' changes into their versions.
    pub(crate) fn fold(&mut self) {
        for pawn in self.pawns.values_mut() {
            pawn.versions.fold(&mut pawn.rep);
        }
    }

    /// The remote pawn of `player`, if its actors exist.
    pub(crate) fn get(&self, player: PlayerId) -> Option<&RemotePawn> {
        self.pawns.get(&player)
    }
}

impl RemotePawn {
    fn new(guid: NetGuid) -> Self {
        let class = &udp::MODULAR_PLAYER_CHARACTER_C;
        Self {
            guid,
            rep: ModularPlayerCharacterCRep::default(),
            versions: ChangeVersions::new(class),
            location: Vec3::ZERO,
            yaw_deg: 0.0,
        }
    }
}

/// The [`AppearSink`] of the UDP actor channels: records every visibility change in the viewer's
/// UDP session, which opens and closes the channels in its replicate phase (remote pawns, level
/// actors and, since Phase 3 Task 20, the dynamic actors). A viewer without a session has nothing to
/// open (test players; a reset viewer gets its appears again once ready).
#[derive(Debug, Default)]
pub(crate) struct UdpChannels;

impl AppearSink for UdpChannels {
    fn appear(&mut self, viewer: PlayerId, subject: UnitRef, ctx: &mut Instance) {
        if let Some(session) = ctx.udp_session_mut(viewer) {
            session.show(subject);
        }
    }

    fn disappear(
        &mut self,
        viewer: PlayerId,
        subject: UnitRef,
        reason: DisappearReason,
        ctx: &mut Instance,
    ) {
        if let Some(session) = ctx.udp_session_mut(viewer) {
            session.hide(subject, reason);
        }
    }
}
