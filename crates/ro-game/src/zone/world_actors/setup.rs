//! The zone's replication setup ([`ZoneSetup`]) built from the content, and the class and
//! archetype paths of the world actors.

use super::ZoneSetupError;
use crate::instance::ActorIdRange;
use crate::nav::GroundHeight;
use crate::npc::half_height_cm;
use crate::social::market::MarketRules;
use crate::world::ChannelRules;
use crate::zone::level_actors::LevelActorSetup;
use ro_content::{Content, LevelActor, Placement};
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
    /// Values of the game state's world systems: the rates of the market (Phase 6 Task 16).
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

/// Placed replicated actors the server does not open (R-PROTO-1: their meaning is not resolved), so the client
/// keeps the copy its level holds. `BP_JailEscape_C`: the new portal of `L_JailIsland` in client build
/// 2026-12-17 (`docs/phase-5/maps.md` section 7), the gate of Exile Island ([`crate::jail::GATE_CLASS`],
/// Phase 8 Task 19).
const NOT_OPENED_CLASSES: [&str; 1] = [crate::jail::GATE_CLASS];

impl ZoneSetup {
    /// The setup of a room's server: `GameShopTax` at the room's rate (`MarketRoomMerchantTaxPercent`; 3.0 on the
    /// official room servers of Land of Despair, 2026-12-26, and of the Snowball War, 2026-12-25, against 2.0 on
    /// every other zone server). The marketplace rates (`GameAHTax`) stay.
    pub fn room_market_taxes(&mut self, content: &Content) {
        let rules = MarketRules::from_mechanics(&content.mechanics);
        self.game_state
            .game_shop_tax
            .set(percent_rate(rules.room_merchant_tax_percent));
    }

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
    /// [`ZoneSetupError`] when the zone number is provisional, the content lacks the zone's definition or
    /// default level, or `world_settings` names another actor than the level's WorldSettings row.
    pub fn from_content(
        content: &Content,
        zone: ZoneId,
        channel: u32,
        world_settings: Option<String>,
        npc_actor_ids: ActorIdRange,
        spawned_actor_ids: ActorIdRange,
    ) -> Result<Self, ZoneSetupError> {
        if zone.is_provisional() {
            return Err(ZoneSetupError::Provisional(zone.0));
        }
        if content.zones.definition(zone).is_none() {
            return Err(ZoneSetupError::NoDefinition(zone.0));
        }
        let level = content
            .zones
            .default_level(zone)
            .ok_or(ZoneSetupError::NoLevel(zone.0))?;
        Self::for_level(
            content,
            zone,
            &level.level_path,
            channel,
            world_settings,
            npc_actor_ids,
            spawned_actor_ids,
        )
    }

    /// [`Self::from_content`] for another level of the zone than its default one: the room of an event that
    /// names its level (Phase 7 Task 4a).
    ///
    /// # Errors
    /// As [`Self::from_content`]; [`ZoneSetupError::NoLevel`] when `level_path` is no level of the zone.
    pub fn for_level(
        content: &Content,
        zone: ZoneId,
        level_path: &str,
        channel: u32,
        world_settings: Option<String>,
        npc_actor_ids: ActorIdRange,
        spawned_actor_ids: ActorIdRange,
    ) -> Result<Self, ZoneSetupError> {
        if zone.is_provisional() {
            return Err(ZoneSetupError::Provisional(zone.0));
        }
        let definition = content
            .zones
            .definition(zone)
            .ok_or(ZoneSetupError::NoDefinition(zone.0))?;
        let level = content
            .zones
            .levels(zone)
            .find(|level| level.level_path == level_path)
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
            // The client has the gate of Exile Island from its own level file. Its class has no net data in
            // the catalog, and nothing of it is replicated by us, so it gets no channel.
            .filter(|a| !NOT_OPENED_CLASSES.contains(&a.actor_class.as_str()))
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
                is_spawned: false,
                blueprint_class: None,
            })
            // The gathering nodes (Phase 5 Task 15b), under the record of their base class.
            .chain(
                content
                    .gathering
                    .nodes(&level.level_path)
                    .map(|node| LevelActorSetup {
                        actor: LevelActor {
                            actor_name: node.actor_name.clone(),
                            actor_class: ro_protocol::udp::NATIVE_OBJECT_BASE_ACTOR_C
                                .name
                                .to_owned(),
                            npc_id: None,
                            placement: Some(node.placement),
                        },
                        seed: None,
                        is_spawned: false,
                        presentation: None,
                        blueprint_class: Some(node.class.clone()),
                    }),
            )
            .chain(event_npcs(content, &level.level_path))
            .chain(town_arenas(content, &level.level_path))
            .collect();
        let channel_rules = u16::try_from(channel)
            .ok()
            .and_then(|n| content.channel_rules.rule(zone, n))
            .copied()
            .unwrap_or_default();
        // K351: the taxes the window shows are the settings the market charges.
        let (game_state, game_state_fields) =
            market_taxes(&MarketRules::from_mechanics(&content.mechanics));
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
            game_state,
            game_state_fields,
            world_time_at_start_s: 0.0,
            elapsed_at_start_s: 0,
            netguids: NetGuidCache::new(),
        })
    }
}

/// The premium kinds `GameAHTax` has a rate for (10 in the recording of 2026-12-22): the client's window
/// shows no rate at all with fewer than 8.
const TAXED_KINDS: usize = 10;

/// The place of the rate the window of the own orders shows for taking all of them back (client bytecode);
/// that is free, officially too (0.0 in the recording).
const TAKE_BACK_KIND: usize = 5;

/// A whole percent as the game state's rate fields carry it (the settings hold whole percents far below 2^16).
fn percent_rate(percent: u32) -> f32 {
    f32::from(u16::try_from(percent).unwrap_or(u16::MAX))
}

/// The game state with the rates the market takes, which the setup window of a stall and of a marketplace
/// order shows (`SellingPazar.PazarTax`), and the fields it sets. Every premium pays the same here.
fn market_taxes(rules: &MarketRules) -> (SocialGameStateCRep, FieldMask) {
    let rate = percent_rate;
    let mut state = SocialGameStateCRep::default();
    state.game_shop_tax.set(rate(rules.merchant_tax_percent));
    let rate_of = |kind| {
        if kind == TAKE_BACK_KIND {
            0.0
        } else {
            rate(rules.tax_percent)
        }
    };
    state
        .game_ah_tax
        .set((0..TAXED_KINDS).map(rate_of).collect());
    let mut fields = FieldMask::empty();
    let class = &ro_protocol::udp::SOCIAL_GAME_STATE_C;
    for (index, field) in class.fields.iter().enumerate() {
        if matches!(field.name, "GameShopTax" | "GameAHTax") {
            fields.insert(index);
        }
    }
    (state, fields)
}

/// The event NPCs that are switched on in `level_path`, each on the ground of its point (Phase 5 Task 15a).
fn event_npcs<'c>(
    content: &'c Content,
    level_path: &'c str,
) -> impl Iterator<Item = LevelActorSetup> + 'c {
    let events = content.spawns.event_npcs(level_path);
    events.map(move |(point, npc)| {
        let at = point.placement.location_cm;
        let ground = GroundHeight::ground_at(&content.ground, level_path, at.x, at.y, at.z);
        let half_height = content.npcs.template(npc).map_or(0.0, half_height_cm);
        LevelActorSetup {
            actor: LevelActor {
                actor_name: point.id.slot_object_name.clone(),
                actor_class: ro_protocol::udp::NPC_C.name.to_owned(),
                npc_id: Some(npc),
                placement: Some(Placement {
                    location_cm: at.with_z(ground.unwrap_or(at.z) + half_height),
                    ..point.placement
                }),
            },
            seed: content.npcs.init_seed(npc).cloned(),
            is_spawned: true,
            // `content.map_npc_presentation` holds what a level file gives its NPCs; an event NPC is in none.
            presentation: None,
            blueprint_class: None,
        }
    })
}

/// The bases of Titan's Arena in `level_path`: the five `FiveClansTownArena_C` placed in `L_ClanBoss_5v5` (level
/// export v11; RE-TA-6 read them as spawned at run time, which the export corrects), named by the settings of the
/// Five Clan event fought in the level. Each is a placed actor, opened by its path; its place is its box's centre (for
/// interest management only, never on the wire).
fn town_arenas<'c>(
    content: &'c Content,
    level_path: &'c str,
) -> impl Iterator<Item = LevelActorSetup> + 'c {
    let bases = content
        .events
        .definitions()
        .find_map(|definition| match &definition.config {
            ro_content::event::config::EventConfig::FiveClan(config)
                if definition
                    .zone
                    .and_then(|zone| content.zones.default_level(zone))
                    .is_some_and(|level| level.level_path == level_path) =>
            {
                Some(config.bases.as_slice())
            }
            _ => None,
        })
        .unwrap_or(&[]);
    bases.iter().map(|base| {
        let [x, y, z] = base.center_cm.map(|v| v as f32);
        LevelActorSetup {
            actor: LevelActor {
                actor_name: base.arena.clone(),
                actor_class: ro_protocol::udp::FIVE_CLANS_TOWN_ARENA_C.name.to_owned(),
                npc_id: None,
                placement: Some(Placement {
                    location_cm: glam::Vec3::new(x, y, z),
                    rotation: ro_content::Rotation {
                        pitch_deg: 0.0,
                        yaw_deg: base.yaw_deg as f32,
                        roll_deg: 0.0,
                    },
                }),
            },
            seed: None,
            is_spawned: false,
            presentation: None,
            blueprint_class: None,
        }
    })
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

/// The archetype of the gathering node `name` of the Blueprint class `node_class` (`<X>_C`), under the record
/// `record` of its base class: the class default object `Default__<X>_C` in the package `<X>` of the folder
/// `udp.gathering_node.class_package_dir`, with the record's checksum (the node classes add no replicated
/// property; every archetype export of the recording of 2026-12-22 carries it, `docs/phase-5/re-gathering.md`
/// section 1a).
pub(crate) fn node_archetype(
    name: &str,
    node_class: Option<&str>,
    record: &'static ClassInfo,
) -> Result<ObjectPath, ZoneSetupError> {
    let class = node_class
        .filter(|class| !class.contains(['/', '.']))
        .ok_or_else(|| ZoneSetupError::NodeWithoutClass(name.to_owned()))?;
    let package = class
        .strip_suffix("_C")
        .filter(|package| !package.is_empty())
        .ok_or_else(|| ZoneSetupError::NodeWithoutClass(name.to_owned()))?;
    let dir = facts::UDP_GATHERING_NODE_CLASS_PACKAGE_DIR;
    Ok(
        ObjectPath::package(&format!("{dir}/{package}"), Load::Loadable).child(
            &format!("{}{class}", facts::UDP_NETGUID_DEFAULT_OBJECT_PREFIX),
            Load::Loadable,
            NetworkChecksum::Class(record),
        ),
    )
}

/// A class of the build layer by the name a catalog fact gives.
pub(crate) fn fact_class(name: &'static str) -> Result<&'static ClassInfo, ZoneSetupError> {
    class_info(name).ok_or(ZoneSetupError::UnknownClass(name))
}

/// The persistent level of the world in package `level_path`: `<package>/<world>/PersistentLevel`,
/// none of them loadable by the client and none with replicated properties.
pub(crate) fn persistent_level(level_path: &str) -> Result<ObjectPath, ZoneSetupError> {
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
