//! The replication state of an instance's world (spec 9.4): the NetGUID cache, the level, and the
//! two world actors every client opens at its join, `SocialGameState_C` (the game state) and the
//! level's `WorldSettings`. One [`ZoneNet`] per instance; the per-connection side is
//! [`UdpSession`](super::udp_join::UdpSession).
//!
//! The game state carries the world clock (`ReplicatedWorldTimeSecondsDouble`, sent at
//! `udp.net_update_hz`, K91 (2)), the match state and the zone's world systems (taxes, king and
//! castle-war state, the zone's other channels). Phase 1 has none of those systems: their fields
//! keep the class default (not sent) unless the [`ZoneSetup`] provides values. The values the
//! server always sets are the engine's (roles, game mode and spectator classes, begun play, match
//! state, clocks) and the instance's channel.
//!
//! The level's other placed replicated actors (chat areas and NPCs, Task 35) are
//! [`LevelActors`](super::level_actors), part of the same world; so are the players' pawns as
//! other connections see them ([`RemotePawns`](super::remote_actors), Phase 2 Task 19).
//!
//! Property updates of an actor are considered every [`update_every_ticks`] ticks of its class
//! (its `NetUpdateFrequency`, Phase 2 Task 19), counted by the instance's ticks.

use super::channel_info;
use super::dynamic_actors::DynamicActors;
use super::level_actors::{LevelActors, PlacedForm};
use super::remote_actors::{RemotePawns, update_every_ticks};
use super::str_eq;
use crate::event::castle_war::owner::CastleOwner;
use crate::instance::ActorIdRange;
use crate::unit::LevelActorIndex;
use crate::world::ranking::service::KingHolders;
use crate::world::{ChannelListUpdate, ChannelNo, wire_zone_number};
use glam::Vec3;
use ro_content::KingTitleId;
use ro_net_ue::netguid::{Load, NetGuidError, NetworkChecksum, ObjectPath};
use ro_net_ue::replication::ChangeVersions;
use ro_net_ue::{NetGuid, NetGuidCache};
use ro_protocol::enums::ENetRole;
use ro_protocol::rep::{Rep, Replicated};
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::{SocialGameStateCRep, WorldSettingsRep};
use ro_protocol::ue::{Name, ObjectRef};
use ro_protocol::{FString, facts};
use ro_util::ZoneId;
use std::time::Instant;

mod localized;
mod setup;

pub use setup::ZoneSetup;
pub(crate) use setup::persistent_level;
pub(crate) use setup::{WorldActor, archetype, class_object, fact_class, node_archetype};

const _: () = assert!(
    str_eq(facts::UDP_NETGUID_SCOPE, "instance"),
    "one NetGUID cache per instance"
);

/// Why the world replication state could not be set up.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ZoneSetupError {
    /// The content has no definition of the zone.
    #[error("zone {0} has no definition in the content")]
    NoDefinition(i32),
    /// The zone number is provisional (negative, Phase 5 Task 5b): the zone is prepared but cannot be served
    /// until its real number is known.
    #[error("zone {0} has a provisional number and cannot be served")]
    Provisional(i32),
    /// The content has no default level for the zone.
    #[error("zone {0} has no default level in the content")]
    NoLevel(i32),
    /// A class the catalog fact names is not in the build layer.
    #[error("class `{0}` is not in the catalog")]
    UnknownClass(&'static str),
    /// A class path is not `<package>.<name>`.
    #[error("class `{0}` has a path without a package")]
    ClassPath(&'static str),
    /// The level path is not a package path.
    #[error("level path `{0}` has no name")]
    LevelPath(String),
    /// The channel number does not fit the replicated `int32`.
    #[error("channel {0} out of range")]
    Channel(u32),
    /// The NetGUID cache refused an object.
    #[error("netguid: {0}")]
    NetGuid(#[from] NetGuidError),
    /// A placed level actor of a class the server has no model of.
    #[error("level actor class `{0}` has no model in the server")]
    LevelActorClass(String),
    /// Two placed level actors have the same name.
    #[error("level actor `{0}` given twice")]
    DuplicateLevelActor(String),
    /// A level NPC the client takes as a spawned actor (an event NPC, or with client 17.0.0 every one) has no
    /// place in the content.
    #[error("level NPC `{0}` has no place to be spawned at")]
    NpcWithoutPlace(String),
    /// A gathering node the client takes as a spawned actor (client 17.0.0) has no Blueprint class of the
    /// form `<X>_C` to be made from (`content.map_gathering_node.node_class`).
    #[error("gathering node `{0}` has no Blueprint class <X>_C to be spawned from")]
    NodeWithoutClass(String),
    /// The NPC actor-id range has fewer ids than the level has NPCs.
    #[error("the NPC actor-id range has no room for {npcs} NPCs")]
    NpcActorIds {
        /// The level's NPCs.
        npcs: usize,
    },
    /// The WorldSettings name given differs from the level's WorldSettings row in the content.
    #[error("WorldSettings `{given}` is not the level's `{level}`")]
    WorldSettingsName {
        /// The name given.
        given: String,
        /// The name of the level's row.
        level: String,
    },
    /// The level's NPC actor ids overlap the players' actor-id range (K94 P5: one id space).
    #[error("NPC actor ids {first}..={last} overlap the players' actor-id range")]
    ActorIdOverlap {
        /// The first NPC id.
        first: u64,
        /// The last NPC id.
        last: u64,
    },
    /// The spawned NPCs' actor-id range overlaps the range of another kind of actor (K148: the
    /// placed NPCs', the players').
    #[error("the spawned NPCs' actor ids overlap the {other} actor-id range")]
    SpawnedActorIdOverlap {
        /// The other range: `placed NPCs'` or `players'`.
        other: &'static str,
    },
    /// Interest management cannot be set up from the relevancy facts (Phase 2 Task 19): a
    /// replicated level class without facts, among others.
    #[error("interest: {0}")]
    Relevancy(#[from] crate::zone::remote_actors::RelevancyError),
    /// The interest configuration is refused.
    #[error("interest: {0}")]
    Interest(#[from] crate::instance::InterestSetupError),
}

/// The world replication state of one instance.
#[derive(Debug)]
pub struct ZoneNet {
    pub(crate) zone: ZoneId,
    pub(crate) zone_name: String,
    pub(crate) channel: u32,
    /// The channel number of `channel`, validated at the setup.
    channel_no: ChannelNo,
    /// The zone number the client is sent for this channel: `zone + channel - 1` (K113 Q2).
    pub(crate) wire_zone: ZoneId,
    /// The generation of the last channel list applied ([`ChannelListUpdate`]); an older one is
    /// ignored.
    channel_generation: u64,
    /// The zone's open channels of that list (Task 28: the destinations of a channel change);
    /// this channel alone until World's first list.
    open_channels: Vec<ChannelNo>,
    pub(crate) is_event_zone: bool,
    pub(crate) level_path: String,
    /// The packages of the level's streaming sublevels ([`super::streaming`]), set with the world by
    /// the instance, which holds the content; empty for an ordinary level.
    pub(crate) sublevels: Vec<String>,
    pub(crate) cache: NetGuidCache,
    /// The persistent level: the level every spawned actor names.
    pub(crate) level: NetGuid,
    pub(crate) game_state: WorldActor<SocialGameStateCRep>,
    pub(crate) world_settings: Option<WorldActor<WorldSettingsRep>>,
    /// The path of the persistent level.
    level_object: ObjectPath,
    /// The level's other placed actors (Task 35).
    pub(crate) level_actors: LevelActors,
    /// The players' pawns as other connections see them (Phase 2 Task 19).
    pub(crate) remote: RemotePawns,
    /// The actors the instance spawns, as connections see them (Phase 3 Task 20).
    pub(crate) dynamic: DynamicActors,
    /// The quest assets the instance's players were told of (Phase 5 Task 9a).
    pub(crate) quest_assets: crate::quest::wire::QuestAssets,
    /// The running events of the server, as the director last told them (Phase 7 Task 5).
    pub(crate) event_status: std::sync::Arc<Vec<crate::event::message::StatusLine>>,
    /// The status of Sevenfold, as the director last told it (K390 (3)); a player that asks for the events hears it.
    pub(crate) sevenfold: Option<crate::event::sevenfold::SevenfoldView>,
    /// The status of the castle war, as the director last told it (K390 (3)).
    pub(crate) castle_war: Option<crate::event::castle_war::war::CastleWarView>,
    /// The actor ids of the NPCs the instance spawns (K148).
    spawned_actor_ids: ActorIdRange,
    /// The instance's ticks per second, for the classes' update periods.
    tick_hz: u32,
    start: Instant,
    world_time_at_start_s: f64,
    elapsed_at_start_s: i32,
    /// Ticks between two property updates of the game state (`tick_hz / udp.net_update_hz`).
    update_every: u64,
    ticks: u64,
    /// The NetGUID of the class `ModularPlayerCharacter_C` as the message class of `ClientReceiveLocalizedMessage`,
    /// once a session needed it ([`ZoneNet::ensure_localized_message_class`]).
    localized_message_class: Option<NetGuid>,
}

impl ZoneNet {
    /// The level's placed actors that have a position: index, class name and position, in
    /// actor-name order (interest management files them in its grid, Task 14).
    pub fn placed_level_actors(
        &self,
    ) -> impl Iterator<Item = (LevelActorIndex, &'static str, Vec3)> + '_ {
        self.level_actors
            .actors()
            .iter()
            .enumerate()
            .filter_map(|(i, actor)| {
                Some((LevelActorIndex::new(i)?, actor.class.name, actor.position?))
            })
    }

    /// The actor ids the instance's spawned NPCs take (Phase 3 Task 18; K148): the configured range
    /// of the NPCs created by a spawner (monsters and bosses), with an allocator of its own,
    /// disjoint from the placed NPCs' and the players' ranges ([`ZoneNet::new`] refuses an overlap).
    /// The official server counts its monsters after the level NPCs in one sequence below the
    /// players: the captured monster actor ids are 396 to 905 (`docs/phase-3/observation-offline.md`
    /// §1.3), the level NPCs' 259 to 297 and the players' from 1862 (`docs/phase-1/blockers.md`
    /// "K94 P5"); the client does not depend on those numbers (it keys its actors by kind and id,
    /// `docs/phase-3/blockers.md` "Actor id space (K147/K148)"). `None` for an empty range.
    pub fn spawned_npc_actor_ids(&self) -> Option<ActorIdRange> {
        (!self.spawned_actor_ids.is_empty()).then_some(self.spawned_actor_ids)
    }

    /// The actor ids of the level's placed NPCs, in actor-name order.
    pub fn level_npc_actor_ids(&self) -> impl Iterator<Item = crate::unit::ActorId> + '_ {
        self.level_actors.npc_actor_ids()
    }

    /// The actor name of a placed level actor (`content.map_replicated_actor`), for logs and tests.
    pub fn level_actor_name(&self, index: LevelActorIndex) -> Option<&str> {
        self.level_actors.get(index.get()).map(|a| a.name.as_str())
    }

    /// The NetGUID of the placed level actor `name`: the one the client names it by, a dynamic one where the build
    /// spawns its NPCs (fact `udp.npc.placed_is_spawned`, client 17.0.0). For tools and tests.
    pub fn level_actor_guid(&self, name: &str) -> Option<NetGuid> {
        self.level_actors
            .actors()
            .iter()
            .find(|actor| actor.name == name)
            .map(|actor| actor.guid)
    }

    /// The class name and position of the placed level actor `index`, if it has a position.
    pub fn level_actor_placement(&self, index: LevelActorIndex) -> Option<(&'static str, Vec3)> {
        let actor = self.level_actors.get(index.get())?;
        Some((actor.class.name, actor.position?))
    }

    /// The world of a new instance at `now`, ticking at `tick_hz`, whose players take their actor
    /// ids from `players`. The NetGUIDs of the world are assigned here, in this order: the level
    /// chain, the game mode and spectator classes, the game state actor, the WorldSettings actor,
    /// the level's other placed actors in actor-name order ([`LevelActors`]).
    ///
    /// # Errors
    /// [`ZoneSetupError`] when a class or path is missing, the cache refuses an object, the
    /// level's NPCs cannot take their actor ids, or the spawned NPCs' range overlaps the placed
    /// NPCs' or the players' range.
    pub fn new(
        setup: ZoneSetup,
        now: Instant,
        tick_hz: u32,
        players: ActorIdRange,
    ) -> Result<Self, ZoneSetupError> {
        Self::with_placed_form(setup, now, tick_hz, players, PlacedForm::BUILD)
    }

    /// [`ZoneNet::new`] with the form in which the client takes the level's NPCs: `npcs_spawned`
    /// opens them as spawned actors (client build 2026-12-17), otherwise as placed ones
    /// ([`LevelActors`]); the gathering nodes keep the form of the build. [`ZoneNet::new`] takes the
    /// form of the client build the server is built for (fact `udp.npc.placed_is_spawned`); only
    /// tests choose.
    ///
    /// # Errors
    /// As [`ZoneNet::new`].
    pub fn with_npc_form(
        setup: ZoneSetup,
        now: Instant,
        tick_hz: u32,
        players: ActorIdRange,
        npcs_spawned: bool,
    ) -> Result<Self, ZoneSetupError> {
        let form = PlacedForm {
            npcs_spawned,
            ..PlacedForm::BUILD
        };
        Self::with_placed_form(setup, now, tick_hz, players, form)
    }

    /// [`ZoneNet::new`] with the form in which the client takes the level's NPCs and gathering nodes
    /// given ([`PlacedForm`]); only tests choose.
    ///
    /// # Errors
    /// As [`ZoneNet::new`].
    pub fn with_placed_form(
        setup: ZoneSetup,
        now: Instant,
        tick_hz: u32,
        players: ActorIdRange,
        form: PlacedForm,
    ) -> Result<Self, ZoneSetupError> {
        let ZoneSetup {
            zone,
            zone_name,
            channel,
            channel_rules,
            is_event_zone,
            level_path,
            world_settings,
            level_actors,
            npc_actor_ids,
            spawned_actor_ids,
            game_state,
            game_state_fields,
            world_time_at_start_s,
            elapsed_at_start_s,
            netguids: mut cache,
        } = setup;
        for (other, range) in [("placed NPCs'", npc_actor_ids), ("players'", players)] {
            if spawned_actor_ids.overlaps(range) {
                return Err(ZoneSetupError::SpawnedActorIdOverlap { other });
            }
        }
        let level_object = persistent_level(&level_path)?;
        let level = cache.assign_static(&level_object)?;
        let game_mode = cache.assign_static(&class_object(fact_class(
            facts::UDP_GAME_STATE_GAME_MODE_CLASS,
        )?)?)?;
        let spectator = cache.assign_static(&class_object(fact_class(
            facts::UDP_GAME_STATE_SPECTATOR_CLASS,
        )?)?)?;
        let game_state_guid = cache.assign_dynamic()?;
        let world_settings = match world_settings {
            Some(name) => {
                let class: &'static ClassInfo = &ro_protocol::udp::WORLD_SETTINGS;
                let path =
                    level_object
                        .clone()
                        .child(&name, Load::NoLoad, NetworkChecksum::Class(class));
                let guid = cache.assign_static(&path)?;
                let mut rep = WorldSettingsRep::default();
                rep.remote_role.set(ENetRole::RoleSimulatedProxy);
                rep.role.set(ENetRole::RoleAuthority);
                // A catalog float of the physics default; exact in f32.
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "the cataloged gravity (-980) is exact in f32"
                )]
                rep.world_gravity_z
                    .set(facts::UDP_WORLD_SETTINGS_WORLD_GRAVITY_Z as f32);
                let mut versions = ChangeVersions::new(rep.class());
                versions.fold(&mut rep);
                Some(WorldActor {
                    guid,
                    rep,
                    versions,
                })
            }
            None => None,
        };
        let level_actors = LevelActors::new(
            level_actors,
            &level_object,
            &mut cache,
            npc_actor_ids,
            players,
            form,
        )?;

        let mut rep = game_state;
        let mut versions = ChangeVersions::new(rep.class());
        versions.touch(&game_state_fields);
        rep.remote_role.set(ENetRole::RoleSimulatedProxy);
        rep.role.set(ENetRole::RoleAuthority);
        rep.game_mode_class.set(ObjectRef::new(game_mode.0));
        rep.spectator_class.set(ObjectRef::new(spectator.0));
        rep.b_replicated_has_begun_play.set(true);
        rep.match_state.set(Name::Text {
            name: FString::new(facts::UDP_GAME_STATE_MATCH_STATE_IN_PROGRESS),
            number: 0,
        });
        let channel_no = u16::try_from(channel)
            .ok()
            .and_then(ChannelNo::new)
            .ok_or(ZoneSetupError::Channel(channel))?;
        let wire_zone =
            wire_zone_number(zone, channel_no).ok_or(ZoneSetupError::Channel(channel))?;
        // `CurrentChannelSpesificRules`: the channel id always (the observed 1 on every channel,
        // official Dorion 2 included); a flag only when it is set (false is the class default the
        // client already has, as on the official channel 1).
        let current = channel_info::rules_data(channel_rules);
        rep.current_channel_spesific_rules_channel_id
            .set(current.channel_id);
        for (flag, field) in [
            (
                current.is_row_enable,
                &mut rep.current_channel_spesific_rules_is_row_enable,
            ),
            (
                current.is_crafting_disabled,
                &mut rep.current_channel_spesific_rules_is_crafting_disabled,
            ),
            (
                current.is_fishing_disabled,
                &mut rep.current_channel_spesific_rules_is_fishing_disabled,
            ),
            (
                current.is_all_drop_disabled,
                &mut rep.current_channel_spesific_rules_is_all_drop_disabled,
            ),
            (
                current.is_item_drop_disabled,
                &mut rep.current_channel_spesific_rules_is_item_drop_disabled,
            ),
            (
                current.is_gold_drop_disabled,
                &mut rep.current_channel_spesific_rules_is_gold_drop_disabled,
            ),
        ] {
            if flag {
                field.set(true);
            }
        }
        // One source with the per-class periods (Task 19 review M-6).
        let update_every = update_every_ticks(ro_protocol::udp::SOCIAL_GAME_STATE_C.name, tick_hz);
        let mut net = Self {
            zone,
            zone_name,
            channel,
            channel_no,
            wire_zone,
            channel_generation: 0,
            open_channels: vec![channel_no],
            is_event_zone,
            level_path,
            sublevels: Vec::new(),
            cache,
            level,
            game_state: WorldActor {
                guid: game_state_guid,
                rep,
                versions,
            },
            world_settings,
            level_object,
            level_actors,
            remote: RemotePawns::default(),
            dynamic: DynamicActors::default(),
            quest_assets: crate::quest::wire::QuestAssets::default(),
            event_status: std::sync::Arc::default(),
            sevenfold: None,
            castle_war: None,
            spawned_actor_ids,
            tick_hz,
            start: now,
            world_time_at_start_s,
            elapsed_at_start_s,
            update_every,
            ticks: 0,
            localized_message_class: None,
        };
        net.set_clocks(now);
        net.game_state.versions.fold(&mut net.game_state.rep);
        Ok(net)
    }

    /// The zone.
    pub fn zone(&self) -> ZoneId {
        self.zone
    }

    /// The package of the zone's level: NMT_Welcome's LevelName (`UdpSession::attach`).
    pub fn level_path(&self) -> &str {
        &self.level_path
    }

    /// The zone number the client is sent for this channel (K113 Q2).
    pub fn wire_zone(&self) -> ZoneId {
        self.wire_zone
    }

    /// The `zoneChannelInfo` value the game state replicates; `None` while it was never set (a
    /// single-channel zone: the field keeps its class default, an empty array, and is not sent).
    pub fn zone_channel_info(&self) -> Option<&[ro_protocol::structs::ZoneNetworkChannel]> {
        self.game_state
            .rep
            .zone_channel_info
            .value()
            .map(Vec::as_slice)
    }

    /// The game state actor's replicated values (read-only; the channel tests read
    /// `CurrentChannelSpesificRules` from it).
    pub fn game_state(&self) -> &SocialGameStateCRep {
        &self.game_state.rep
    }

    /// Apply phase: the zone's channel list World sent ([`InstanceInput::ChannelList`]) becomes
    /// `zoneChannelInfo`: the zone's other channels, as officially (empty for a single-channel
    /// zone, [`channel_info::zone_channel_info`]); a changed value replicates with the
    /// game state's next update. A list older than the last one applied is ignored (World's sends
    /// are not ordered). While the zone has had a single channel only, the field stays unset: its
    /// class default is the empty array the client already has.
    ///
    /// [`InstanceInput::ChannelList`]: crate::instance::InstanceInput::ChannelList
    pub(crate) fn set_channel_list(&mut self, update: &ChannelListUpdate) {
        if update.generation <= self.channel_generation {
            return;
        }
        self.channel_generation = update.generation;
        self.open_channels = update.list.iter().map(|e| e.key.channel).collect();
        let value = channel_info::zone_channel_info(&update.list, self.channel_no);
        let field = &mut self.game_state.rep.zone_channel_info;
        if field.value().is_none() && value.is_empty() {
            return;
        }
        field.set(value);
    }

    /// Apply phase: who holds the titles of the kings (Phase 7 Task 26): the king of each nation, then the list of its
    /// 16 titles in the client's order. A field nobody was ever named in keeps its class default, 0. The tax beside the
    /// king is not sent: it is not known what the client does with it.
    pub(crate) fn set_kings(&mut self, holders: &KingHolders) {
        let rep = &mut self.game_state.rep;
        let set = |field: &mut Rep<i32>, holder: i32| {
            if holder != 0 || field.value().is_some() {
                field.set(holder);
            }
        };
        let [lunaskar, ..] = holders.lunaskar;
        let [protean, ..] = holders.protean;
        set(
            &mut rep.king_system_info_lunaskar_king_system_details_character_id,
            lunaskar,
        );
        set(
            &mut rep.king_system_info_protean_king_system_details_character_id,
            protean,
        );
        let places: [(
            &[i32; KingTitleId::COUNT],
            [&mut Rep<i32>; KingTitleId::COUNT],
        ); 2] = [
            (
                &holders.lunaskar,
                [
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_king,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_queen,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_prince,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_general,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_warlord,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_archmage,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_healer,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_guard_captain,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_bounty_hunter,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_gatherer,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_crafter,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_gambler,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_trader,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_greedy,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_scholar,
                    &mut rep.king_title_owner_info_lunaskar_title_data_title_foolish,
                ],
            ),
            (
                &holders.protean,
                [
                    &mut rep.king_title_owner_info_protean_title_data_title_king,
                    &mut rep.king_title_owner_info_protean_title_data_title_queen,
                    &mut rep.king_title_owner_info_protean_title_data_title_prince,
                    &mut rep.king_title_owner_info_protean_title_data_title_general,
                    &mut rep.king_title_owner_info_protean_title_data_title_warlord,
                    &mut rep.king_title_owner_info_protean_title_data_title_archmage,
                    &mut rep.king_title_owner_info_protean_title_data_title_healer,
                    &mut rep.king_title_owner_info_protean_title_data_title_guard_captain,
                    &mut rep.king_title_owner_info_protean_title_data_title_bounty_hunter,
                    &mut rep.king_title_owner_info_protean_title_data_title_gatherer,
                    &mut rep.king_title_owner_info_protean_title_data_title_crafter,
                    &mut rep.king_title_owner_info_protean_title_data_title_gambler,
                    &mut rep.king_title_owner_info_protean_title_data_title_trader,
                    &mut rep.king_title_owner_info_protean_title_data_title_greedy,
                    &mut rep.king_title_owner_info_protean_title_data_title_scholar,
                    &mut rep.king_title_owner_info_protean_title_data_title_foolish,
                ],
            ),
        ];
        for (numbers, fields) in places {
            for (field, holder) in fields.into_iter().zip(numbers) {
                set(field, *holder);
            }
        }
    }

    /// Apply phase: who holds the castle (Phase 7 Task 26, [`CastleOwner`]): `CDWOptions.OwnerClanId` and
    /// `CDWOptions.OwnerClanAllianceID`, and the same clan and alliance in `m_iHearthOfCrystalOwnerClan` and
    /// `m_iHearthOfCrystalOwnerClanAlliance`, the holder of the castle's "Hearth of the Castle" monument (inferred,
    /// `docs/phase-4/re-p7r2-hearth-of-crystal.md`: the name pairs with `OwnHearthOfCastleCrystal`; the client has
    /// no setter, the server writes the member and it replicates). A field that was never set keeps its class
    /// default, 0; the tax fields beside them are not sent (Task 23b).
    pub(crate) fn set_castle(&mut self, owner: CastleOwner) {
        let rep = &mut self.game_state.rep;
        let (clan, alliance) = owner.wire();
        for (field, value) in [
            (&mut rep.cdw_options_owner_clan_id, clan),
            (&mut rep.cdw_options_owner_clan_alliance_id, alliance),
            (&mut rep.m_i_hearth_of_crystal_owner_clan, clan),
            (&mut rep.m_i_hearth_of_crystal_owner_clan_alliance, alliance),
        ] {
            if value != 0 || field.value().is_some() {
                field.set(value);
            }
        }
    }

    /// This channel (Task 28).
    pub(crate) fn channel_no(&self) -> ChannelNo {
        self.channel_no
    }

    /// The zone's open channels of World's last list; this channel alone before it (Task 28).
    pub(crate) fn open_channels(&self) -> &[ChannelNo] {
        &self.open_channels
    }

    /// The anvil of `anvils` (the level's, `content.map_anvil`) a client's upgrade request names, with
    /// its NetGUID ([`super::anvils`]). Apply phase only.
    pub(crate) fn anvil_of_request(
        &mut self,
        anvils: &[ro_content::Anvil],
        reference: &ObjectRef,
    ) -> Option<(usize, NetGuid)> {
        super::anvils::of_request(
            &mut self.cache,
            (self.level, &self.level_object),
            anvils,
            reference,
        )
    }

    /// The name of the actor of the persistent level, or of a World Partition cell of the level, that a
    /// client's `reference` names by path ([`super::level_actors::level_actor_name`]); `None` for
    /// anything else. The caller compares it with the level's table (R-PROTO-7).
    pub(crate) fn named_level_actor(&self, reference: &ObjectRef) -> Option<String> {
        let path = reference.export.as_ref()?.path.as_ref()?;
        super::level_actors::level_actor_name(&self.cache, (self.level, &self.level_object), path)
    }

    /// What the clients see of the gathering node `name` (Phase 5 Task 15b), for logs and tests.
    pub fn gathering_node(&self, name: &str) -> Option<crate::gathering::node::NodeShow> {
        self.level_actors.node_shown(name)
    }

    /// Where the gathering node `name` stands (Phase 5 Task 15b), for logs and tests.
    pub fn gathering_node_place(&self, name: &str) -> Option<Vec3> {
        self.level_actors.node_shown(name)?;
        let mut actors = self.level_actors.actors().iter();
        actors.find(|actor| actor.name == name)?.position
    }

    /// The name of the placed actor a client's `reference` names: one the server replicates by its NetGUID
    /// or path, else as [`Self::named_level_actor`].
    pub(crate) fn level_actor_of_request(&self, reference: &ObjectRef) -> Option<String> {
        self.level_actors
            .name_of_request(&self.cache, reference)
            .map(str::to_owned)
            .or_else(|| self.named_level_actor(reference))
    }

    /// The NetGUID of the data asset `path`, which the client loads by it. Apply phase only.
    pub(crate) fn asset_guid(&mut self, path: &ObjectPath) -> Option<NetGuid> {
        self.cache.assign_static(path).ok()
    }

    /// Gives the asset of `quest` its NetGUID, if it has none yet, so that the records can name the quest;
    /// whether it has one now. The names are those of the content, so their number is bounded. Apply phase
    /// only.
    pub(crate) fn learn_quest(&mut self, quest: &ro_content::Quest) -> bool {
        if self.quest_assets.knows(quest.id) {
            return true;
        }
        let guid = crate::craft::fishing::asset_object(&quest.asset_path)
            .and_then(|path| self.asset_guid(&path));
        if let Some(guid) = guid {
            self.quest_assets.learn(quest, guid);
        }
        guid.is_some()
    }

    /// The instance's NetGUID cache.
    pub fn netguids(&self) -> &NetGuidCache {
        &self.cache
    }

    /// The game state actor's NetGUID.
    pub fn game_state_guid(&self) -> NetGuid {
        self.game_state.guid
    }

    fn set_clocks(&mut self, now: Instant) {
        let running = now.saturating_duration_since(self.start);
        let rep = &mut self.game_state.rep;
        rep.replicated_world_time_seconds_double
            .set(self.world_time_at_start_s + running.as_secs_f64());
        let elapsed = i32::try_from(running.as_secs())
            .ok()
            .and_then(|s| self.elapsed_at_start_s.checked_add(s))
            .unwrap_or(i32::MAX);
        rep.elapsed_time.set(elapsed);
    }

    /// Apply phase, once per tick: counts the tick and, on a property update tick of the game
    /// state (every `update_every` ticks, `udp.net_update_hz`), projects the world clocks into it.
    /// Returns whether this tick updates the game state.
    pub(crate) fn begin_tick(&mut self, now: Instant) -> bool {
        self.ticks = self.ticks.wrapping_add(1);
        let update = self.ticks.is_multiple_of(self.update_every);
        if update {
            self.set_clocks(now);
        }
        update
    }

    /// Replicate phase, once per tick: folds the world actors' changes into their versions, so
    /// every connection compares against the same versions.
    pub(crate) fn fold(&mut self) {
        self.game_state.versions.fold(&mut self.game_state.rep);
        if let Some(ws) = &mut self.world_settings {
            ws.versions.fold(&mut ws.rep);
        }
        self.level_actors.fold();
        self.remote.fold();
        self.dynamic.fold();
    }

    /// The world clock at `now`, in seconds: `ReplicatedWorldTimeSecondsDouble` of the game state
    /// (the world time at the start plus the time since), the clock of the server-written movement
    /// states (Phase 3 Task 20).
    pub(crate) fn world_time_s(&self, now: Instant) -> f64 {
        self.world_time_at_start_s + now.saturating_duration_since(self.start).as_secs_f64()
    }

    /// Ticks between two property updates of an actor of `class` ([`update_every_ticks`]).
    pub(crate) fn update_every(&self, class: &str) -> u64 {
        update_every_ticks(class, self.tick_hz)
    }

    /// Whether this tick considers the property updates of an actor whose class updates every
    /// `every` ticks, at `phase` in that period (the session spreads the actors interest management
    /// shows by their NetGUID, as the engine spreads actors by a random first update time; Task 19
    /// review M-1).
    pub(crate) fn update_due(&self, every: u64, phase: u64) -> bool {
        self.ticks.wrapping_add(phase).is_multiple_of(every.max(1))
    }
}
