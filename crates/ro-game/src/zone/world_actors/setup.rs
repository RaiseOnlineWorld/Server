//! The zone's replication setup ([`ZoneSetup`]) built from the content, and the class and
//! archetype paths of the world actors.

use super::ZoneSetupError;
use crate::instance::ActorIdRange;
use crate::world::ChannelRules;
use crate::zone::level_actors::LevelActorSetup;
use ro_content::{Content, LevelActor};
use ro_net_ue::netguid::{Load, NetworkChecksum, ObjectPath};
use ro_net_ue::replication::ChangeVersions;
use ro_net_ue::rpc::class_info;
use ro_net_ue::{NetGuid, NetGuidCache};
use ro_protocol::facts;
use ro_protocol::rep::FieldMask;
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::SocialGameStateCRep;
use ro_util::ZoneId;

/// What an instance's world replication is built from (configuration and content, R-ARCH-8/9).
#[derive(Debug)]
pub struct ZoneSetup {
    /// The zone.
    pub zone: ZoneId,
    /// The zone's display name without the channel (`zone_definition.zone_name`).
    pub zone_name: String,
    /// The instance's channel number, from 1 (its game-server row's, K113 Q2).
    pub channel: u32,
    /// The channel's rules (`content.zone_channel_rule`; every flag false without a row):
    /// `CurrentChannelSpesificRules` of the game state.
    pub channel_rules: ChannelRules,
    /// Whether the zone is an event zone (`zone_definition.is_event_zone`).
    pub is_event_zone: bool,
    /// The package of the zone's default level (`zone_map.level_path`): NMT_Welcome's LevelName.
    pub level_path: String,
    /// The name of the level's `WorldSettings` actor (a level actor, Task 22 `map_replicated_actor`);
    /// `None`: no WorldSettings channel is opened.
    pub world_settings: Option<String>,
    /// The level's other placed replicated actors, opened for every player (Task 35, K106): the
    /// `content.map_replicated_actor` rows but `WorldSettings`, each NPC with its init seed.
    pub level_actors: Vec<LevelActorSetup>,
    /// The runtime actor ids (`IRep`) the level's NPCs take, in actor-name order (configuration,
    /// R-ARCH-8); must not overlap the players' range (K94 P5).
    pub npc_actor_ids: ActorIdRange,
    /// The runtime actor ids of the NPCs the instance's spawners create, monsters and bosses
    /// (configuration, K148): one allocator of its own, disjoint from the placed NPCs' range and
    /// from the players' ([`ZoneNet::spawned_npc_actor_ids`]).
    pub spawned_actor_ids: ActorIdRange,
    /// Values of the game state's world systems; Phase 1 has none (`SocialGameStateCRep::default`).
    /// Production fills it only from the server's own world systems; only tests may fill it from
    /// a fixture (R-PROTO-9: no capture value reaches production through this seam).
    pub game_state: SocialGameStateCRep,
    /// The fields of `game_state` that differ from the class defaults and are sent on the open.
    pub game_state_fields: FieldMask,
    /// `ReplicatedWorldTimeSecondsDouble` when the instance starts (a new world starts at 0).
    pub world_time_at_start_s: f64,
    /// `ElapsedTime` (whole seconds of the running match) when the instance starts.
    pub elapsed_at_start_s: i32,
    /// The instance's NetGUID cache (its allocator is injected, R-ARCH-8).
    pub netguids: NetGuidCache,
}

impl ZoneSetup {
    /// The classes of the level's placed actors (`level_actors`), each once.
    pub fn level_classes(&self) -> std::collections::BTreeSet<&str> {
        self.level_actors
            .iter()
            .map(|setup| setup.actor.actor_class.as_str())
            .collect()
    }

    /// The setup of channel `channel` of `zone` from the content, without world-system values: the
    /// placed actors of the zone's default level with the init seeds of their NPCs; the NPCs take
    /// their actor ids from `npc_actor_ids`, the NPCs the instance spawns theirs from
    /// `spawned_actor_ids` (K148). The WorldSettings actor is the level's
    /// `map_replicated_actor` row of class `WorldSettings`; `world_settings` may name it (the
    /// caller's expectation, checked against the row) or be `None` (the row decides; no row, no
    /// WorldSettings channel).
    ///
    /// # Errors
    /// [`ZoneSetupError`] when the content lacks the zone's definition or default level, or
    /// `world_settings` names another actor than the level's WorldSettings row.
    pub fn from_content(
        content: &Content,
        zone: ZoneId,
        channel: u32,
        world_settings: Option<String>,
        npc_actor_ids: ActorIdRange,
        spawned_actor_ids: ActorIdRange,
    ) -> Result<Self, ZoneSetupError> {
        let definition = content
            .zones
            .definition(zone)
            .ok_or(ZoneSetupError::NoDefinition(zone.0))?;
        let level = content
            .zones
            .default_level(zone)
            .ok_or(ZoneSetupError::NoLevel(zone.0))?;
        let placed = content.npcs.level_actors(&level.level_path);
        let is_world_settings =
            |a: &&LevelActor| a.actor_class == ro_protocol::udp::WORLD_SETTINGS.name;
        let row = placed
            .iter()
            .find(is_world_settings)
            .map(|a| a.actor_name.clone());
        let world_settings = match (world_settings, row) {
            (Some(given), Some(level)) if given != level => {
                return Err(ZoneSetupError::WorldSettingsName { given, level });
            }
            (given, row) => given.or(row),
        };
        let level_actors = placed
            .iter()
            .filter(|a| !is_world_settings(a))
            .map(|actor| LevelActorSetup {
                presentation: content
                    .npcs
                    .presentation(&level.level_path, &actor.actor_name)
                    .cloned(),
                actor: actor.clone(),
                seed: actor
                    .npc_id
                    .and_then(|npc| content.npcs.init_seed(npc))
                    .cloned(),
            })
            .collect();
        let channel_rules = u16::try_from(channel)
            .ok()
            .and_then(|n| content.channel_rules.rule(zone, n))
            .copied()
            .unwrap_or_default();
        Ok(Self {
            zone,
            zone_name: definition.zone_name.clone(),
            channel,
            channel_rules,
            is_event_zone: definition.is_event_zone,
            level_path: level.level_path.clone(),
            world_settings,
            level_actors,
            npc_actor_ids,
            spawned_actor_ids,
            game_state: SocialGameStateCRep::default(),
            game_state_fields: FieldMask::empty(),
            world_time_at_start_s: 0.0,
            elapsed_at_start_s: 0,
            netguids: NetGuidCache::new(),
        })
    }
}

/// A replicated actor of the world: its NetGUID, its state and the change versions of its fields.
#[derive(Debug)]
pub(crate) struct WorldActor<R> {
    pub guid: NetGuid,
    pub rep: R,
    pub versions: ChangeVersions,
}

/// The class object of `class` (`/Pkg/Path.Class_C`): the class in its package, loadable.
pub(crate) fn class_object(class: &'static ClassInfo) -> Result<ObjectPath, ZoneSetupError> {
    let (package, name) = class
        .path
        .rsplit_once('.')
        .ok_or(ZoneSetupError::ClassPath(class.name))?;
    Ok(ObjectPath::package(package, Load::Loadable).child(
        name,
        Load::Loadable,
        NetworkChecksum::Class(class),
    ))
}

/// The archetype of an actor of `class`: its class default object `Default__<Class>` in the class's
/// package (every captured dynamic open names it).
pub(crate) fn archetype(class: &'static ClassInfo) -> Result<ObjectPath, ZoneSetupError> {
    let (package, name) = class
        .path
        .rsplit_once('.')
        .ok_or(ZoneSetupError::ClassPath(class.name))?;
    Ok(ObjectPath::package(package, Load::Loadable).child(
        &format!("{}{name}", facts::UDP_NETGUID_DEFAULT_OBJECT_PREFIX),
        Load::Loadable,
        NetworkChecksum::Class(class),
    ))
}

/// A class of the build layer by the name a catalog fact gives.
pub(crate) fn fact_class(name: &'static str) -> Result<&'static ClassInfo, ZoneSetupError> {
    class_info(name).ok_or(ZoneSetupError::UnknownClass(name))
}

/// The persistent level of the world in package `level_path`: `<package>/<world>/PersistentLevel`,
/// none of them loadable by the client and none with replicated properties.
pub(super) fn persistent_level(level_path: &str) -> Result<ObjectPath, ZoneSetupError> {
    let world = level_path
        .rsplit('/')
        .next()
        .filter(|w| !w.is_empty())
        .ok_or_else(|| ZoneSetupError::LevelPath(level_path.to_owned()))?;
    Ok(ObjectPath::package(level_path, Load::NoLoad)
        .child(world, Load::NoLoad, NetworkChecksum::NoReplicatedProperties)
        .child(
            facts::UDP_LEVEL_PERSISTENT_LEVEL_NAME,
            Load::NoLoad,
            NetworkChecksum::NoReplicatedProperties,
        ))
}
