//! The session's actor bookkeeping: actor keys, actor channels, the player's own actors, the join
//! stage, queued replies and the send records kept for export commits.

use crate::player::{PlayerActorIds, PlayerReplicated};
use crate::unit::{PlayerId, UnitRef};
use crate::zone::dynamic_actors::DynamicKind;
use ro_net_ue::replication::{
    ChangeVersions, NewActor, PlayerControllerInit, RepFlags, RepShadow, SpawnInfo,
};
use ro_net_ue::{BunchId, ChannelIndex, NetGuid};
use ro_protocol::enums::EGmModeType;
use ro_protocol::rep::FieldMask;
use ro_protocol::tables::ClassInfo;

/// The replicated actors a connection has channels for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum ActorKey {
    Controller,
    State,
    Pawn,
    GameState,
    WorldSettings,
    /// A placed actor of the level, by its position in the zone's level actors.
    Level(usize),
    /// Another player's pawn (Phase 2 Task 19).
    Remote(PlayerId),
    /// A dynamic actor the instance spawned, by its unit (Phase 3 Task 20: spawned NPCs).
    Dynamic(UnitRef),
}

impl ActorKey {
    /// Whether the client owns the actor: the engine sends a server RPC on no other
    /// (`AActor::GetNetConnection`).
    pub(super) fn is_own(self) -> bool {
        matches!(self, Self::Controller | Self::State | Self::Pawn)
    }

    /// The kind of actor, for the log lines of its channel.
    pub(super) fn kind(self) -> &'static str {
        match self {
            Self::Controller => "controller",
            Self::State => "player_state",
            Self::Pawn => "own_pawn",
            Self::GameState => "game_state",
            Self::WorldSettings => "world_settings",
            Self::Level(_) => "level_actor",
            Self::Remote(_) => "remote_pawn",
            Self::Dynamic(unit) => DynamicKind::of(unit).map_or("dynamic", DynamicKind::log_name),
        }
    }

    /// The channel of a subject interest management shows; `None` for a unit that is no actor of
    /// the world.
    pub(super) fn of(subject: UnitRef) -> Option<Self> {
        match subject {
            UnitRef::Player(id) => Some(Self::Remote(id)),
            UnitRef::Level(index) => Some(Self::Level(index.get())),
            dynamic => DynamicKind::of(dynamic).map(|_| Self::Dynamic(dynamic)),
        }
    }

    /// The subject of a channel interest management opened; `None` for the connection's own
    /// actors and the world actors.
    pub(super) fn subject(self) -> Option<UnitRef> {
        match self {
            Self::Remote(id) => Some(UnitRef::Player(id)),
            Self::Level(index) => crate::unit::LevelActorIndex::new(index).map(UnitRef::Level),
            Self::Dynamic(unit) => Some(unit),
            Self::Controller | Self::State | Self::Pawn | Self::GameState | Self::WorldSettings => {
                None
            }
        }
    }

    /// `FReplicationFlags` of the actor for its player's connection (`DataChannel.cpp:3798-3844`):
    /// the connection owns its PlayerController, pawn and PlayerState; the controller and the
    /// possessed pawn are autonomous, everything else (another player's pawn included) simulated.
    pub(super) fn flags(self, net_initial: bool) -> RepFlags {
        let owner = self.is_own();
        let autonomous = matches!(self, Self::Controller | Self::Pawn);
        RepFlags {
            net_initial,
            net_owner: owner,
            net_simulated: !autonomous,
            rep_physics: false,
        }
    }
}

/// One actor channel of the connection and what the client has of the actor.
#[derive(Debug)]
pub(super) struct ActorChannel {
    pub(super) channel: ChannelIndex,
    pub(super) class: &'static ClassInfo,
    /// The actor's NetGUID (a remote pawn's changes with a new session of its player).
    pub(super) guid: NetGuid,
    /// Ticks between two property updates of its class (`NetUpdateFrequency`), fixed at the open.
    pub(super) every: u64,
    /// Its phase in that period: the NetGUID of an actor interest management shows (the actors of a
    /// class spread over the period, review M-1), 0 for the player's own actors and the world
    /// actors, whose updates follow the zone's tick cadence (the game state's clock).
    pub(super) phase: u64,
    /// A placed level actor out of the player's view: its channel stays open, its property updates
    /// wait until it is shown again.
    pub(super) out_of_view: bool,
    pub(super) shadow: RepShadow,
    /// Property sends queued and not yet out: their fields at their versions.
    pub(super) queued: Vec<(BunchId, FieldMask, ChangeVersions)>,
}

impl ActorChannel {
    pub(super) fn new(
        channel: ChannelIndex,
        class: &'static ClassInfo,
        guid: NetGuid,
        every: u64,
        phase: u64,
    ) -> Self {
        Self {
            channel,
            class,
            guid,
            every,
            phase,
            out_of_view: false,
            shadow: RepShadow::new(class),
            queued: Vec::new(),
        }
    }

    /// The fields the client does not have in their current version and no queued send carries.
    pub(super) fn pending(&self, versions: &ChangeVersions) -> FieldMask {
        let mut mask = self.shadow.pending(versions);
        for (_, queued, snapshot) in &self.queued {
            for index in queued.iter() {
                if snapshot.version(index) == versions.version(index) {
                    mask.remove(index);
                }
            }
        }
        mask
    }
}

/// The player's actors of this connection.
#[derive(Debug)]
pub(super) struct PlayerActors {
    pub(super) ids: PlayerActorIds,
    pub(super) rep: PlayerReplicated,
    pub(super) controller: ChangeVersions,
    pub(super) pawn: ChangeVersions,
    pub(super) state: ChangeVersions,
    pub(super) hud: NetGuid,
    /// The controller's `SocialSystemComponent` sub-object: a dynamic sub-object exported by name
    /// under the controller at its first mention, which the official server makes at frame 1547
    /// (the reply to `AuthorizeEnterGame`), so it gets its NetGUID then.
    pub(super) social: Option<NetGuid>,
    /// The controller's `CharacterHelperComponent` sub-object, exported the same way at the first answer
    /// to its `ServerGetStatus` (official frame 1917 of the 2026-12-04 capture).
    pub(super) helper: Option<NetGuid>,
    /// Archetypes (`Default__<Class>`) of the controller, PlayerState, pawn and game state.
    pub(super) archetypes: [NetGuid; 4],
}

/// Where the join stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    /// NMT_Welcome sent; NMT_Join comes next.
    Welcomed,
    /// NMT_Join arrived; the join is written in the next replicate phase.
    Joining,
    /// The join is written.
    Joined,
}

/// A reply to a client call, written in the replicate phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reply {
    RetryRestart,
    ViewTarget,
    LoadPlayer,
    ZoneName,
    /// Everything before leaves in its own datagrams.
    Flush,
    ServerTime,
    EventStatusMap,
    QuestState,
    ExternalBonus,
    /// `InitNpcClinet` of the level actor at this position.
    InitNpc(usize),
    /// `MulticatNewGmMode` on a pawn channel: the connection's own pawn (`None`) or another
    /// player's (Phase 2 Task 29).
    GmMode(Option<PlayerId>, EGmModeType),
    /// `Client_ReceiveSystemMessage` with the zone-entry line, on the controller's
    /// `SocialSystemComponent` sub-object (K136: official frame 1547, between
    /// `ClientSetViewTarget` and `Client_LoadPlayer`).
    ZoneEntryMessage,
}

/// What an actor's open writes before its properties, and the default sub-objects after them.
#[derive(Debug, Clone)]
pub(super) struct Open {
    pub(super) actor: NewActor,
    pub(super) init: Option<PlayerControllerInit>,
    /// Stably named sub-objects announced with an empty content block.
    pub(super) sub_objects: Vec<NetGuid>,
}

impl Open {
    pub(super) fn actor(actor: NetGuid, spawn: Option<SpawnInfo>) -> Self {
        Self {
            actor: NewActor { actor, spawn },
            init: None,
            sub_objects: Vec::new(),
        }
    }
}

/// A send call and what its transmissions report back to.
#[derive(Debug, Default)]
pub(super) struct SentRecord {
    pub(super) exports: Vec<Vec<NetGuid>>,
    pub(super) props: Option<ActorKey>,
}
