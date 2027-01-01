//! The spawned NPCs of an instance (plan Phase 3 Task 18): population at instance start, the
//! compute pass of the spawn queue and the apply of the NPC effects.

use super::Instance;
use crate::ai::AiClocks;
use crate::effect::Effect;
use crate::instance::ActorIdRange;
use crate::npc::boss::{GLOBAL_MAIN_ZONE, is_global_main_zone};
use crate::npc::replicated::{BodyClass, GATE_ACTOR_CLASS, class_name_of_path, named_body_class};
use crate::npc::{
    Npc, NpcAnimationKind, NpcArena, NpcConfig, NpcKey, NpcLife, NpcNet, SpawnManager, SpawnSlot,
    Vitals,
};
use crate::unit::UnitRef;
use crate::world::{ChannelNo, wire_zone_number};
use crate::zone::dynamic_actors::DynamicKind;
use crate::zone::world_actors::ZoneNet;
use crate::zone::world_actors::{fact_class, persistent_level};
use ro_content::{Placement, SpawnPointId, SpawnerClass};
use ro_net_ue::netguid::{Load, NetworkChecksum};
use ro_protocol::facts;
use ro_protocol::tables::ClassInfo;
use ro_util::NpcId;
use std::sync::Arc;
use std::time::Instant;

impl Instance {
    /// Populates the NPCs of the instance's level at instance start, between ticks (like
    /// [`Instance::set_zone`]): the spawn manager of the instance's channel schedules the first
    /// spawns ([`SpawnManager::populate`]) and the spawns that happen at once are applied now. The
    /// level is the one the instance's world loads: a room on an event level spawns that level's points (K399 (1):
    /// the castle war's room of zone 5000 on `L_CastleDefenceWar`, whose default level is Narungard); without a world,
    /// the zone's default level (`content.zone_map`). Spawned bodies take their actor ids from `actor_ids`.
    pub fn populate_npcs(&mut self, config: NpcConfig, actor_ids: ActorIdRange) {
        let content = Arc::clone(&self.session.content);
        let level_path = match self.zone() {
            Some(zone) => zone.level_path.clone(),
            None => match content.zones.default_level(self.def.zone) {
                Some(level) => level.level_path.clone(),
                None => {
                    tracing::warn!(
                        zone_id = self.def.zone.0,
                        "zone without a default level: no NPC is spawned"
                    );
                    return;
                }
            },
        };
        let now = self.clock.now();
        let global_main_zone = self.is_global_main_zone();
        self.spawns = SpawnManager::new(self.def.channel, global_main_zone, actor_ids, config);
        let mut effects =
            self.spawns
                .populate(self.def.zone, &level_path, &content, &mut self.rng, now);
        self.report_monsters_without_attack_delay();
        self.tick_at = now;
        self.apply(&mut effects);
    }

    /// [`Instance::populate_npcs`] with the spawned NPCs' actor-id range of the zone (K148,
    /// [`ZoneNet::spawned_npc_actor_ids`]); nothing is spawned, with a warning, without a zone or
    /// with an empty range.
    pub fn populate_zone_npcs(&mut self, config: NpcConfig) {
        match self.zone().and_then(ZoneNet::spawned_npc_actor_ids) {
            Some(ids) => self.populate_npcs(config, ids),
            None => tracing::warn!(
                instance_id = self.id().0,
                "the spawned NPCs' actor-id range is empty: no NPC is spawned"
            ),
        }
    }

    /// Whether the instance's zone is a global main zone (`npc::boss::is_global_main_zone`): from
    /// the s2c 0x35 global-server byte this server sends (`ServerEvents::global_server`) and the
    /// instance's zone number on the wire.
    fn is_global_main_zone(&self) -> bool {
        let global_server = self.session.events.global_server;
        let current = ChannelNo::new(self.def.channel)
            .and_then(|channel| wire_zone_number(self.def.zone, channel));
        if global_server && GLOBAL_MAIN_ZONE.is_none() {
            tracing::warn!(
                zone_id = self.def.zone.0,
                "a global server without a global main zone: every boss takes the channel roll"
            );
        }
        current.is_some_and(|zone| is_global_main_zone(global_server, zone, GLOBAL_MAIN_ZONE))
    }

    /// The spawned NPCs.
    pub fn npcs(&self) -> &NpcArena {
        &self.npcs
    }

    /// A spawned NPC by its arena key; `None` for a stale key.
    pub fn npc(&self, key: NpcKey) -> Option<&Npc> {
        self.npcs.get(key)
    }

    /// The spawn schedule.
    pub fn spawns(&self) -> &SpawnManager {
        &self.spawns
    }

    /// Mutable access to a spawned NPC between ticks, outside apply. Test support only (state a test
    /// sets up); production changes state in the apply phase only.
    #[doc(hidden)]
    pub fn npc_mut(&mut self, key: NpcKey) -> Option<&mut Npc> {
        self.npcs.get_mut(key)
    }

    /// Compute: the effects of the spawn wakes due at `now`.
    pub(super) fn compute_npcs(&self, now: Instant, out: &mut Vec<Effect>) {
        self.spawns.due_into(now, out);
    }

    /// Apply of [`Effect::NpcAnimation`]: the NPC's s2c 0x26 ([`Npc::animation_record`]) to every
    /// player that sees it (G-P3-70; the observers hold the actor the record names).
    pub(super) fn apply_npc_animation(&mut self, key: NpcKey, kind: NpcAnimationKind) {
        let Some(msg) = self.npcs.get(key).map(|npc| npc.animation_record(kind)) else {
            return;
        };
        for viewer in self.observers_of(UnitRef::Npc(key)) {
            self.apply_effect(Effect::SendTcp {
                unit: UnitRef::Player(viewer),
                msg: msg.clone(),
            });
        }
    }

    /// Apply of [`Effect::SpawnNpc`]: claims the slot's due wake and creates the body. A boss that
    /// waited takes the upper-channel roll first; a failed roll waits another full delay. A monster
    /// without combat values, or without an actor id left, is not spawned (logged).
    pub(super) fn spawn_npc(
        &mut self,
        point: &SpawnPointId,
        entry: u16,
        npc: NpcId,
        placement: Placement,
    ) {
        let now = self.tick_at;
        let Some(claim) = self.spawns.claim_spawn(point, entry, now) else {
            tracing::debug!(point = %point, entry, "npc spawn without a due wake: nothing spawned");
            return;
        };
        if claim.rolls && !self.spawns.passes_channel_roll(&mut self.rng) {
            self.spawns.retry_spawn(claim.body, now, &mut self.rng);
            tracing::debug!(
                point = %point,
                npc_id = npc.0,
                channel = self.def.channel,
                "boss roll failed on an upper channel: it waits another delay"
            );
            return;
        }
        let slot = SpawnSlot {
            point: point.clone(),
            entry,
        };
        let placement = self.spawn_placement(npc, point, placement);
        match self.create_body(npc, slot, placement) {
            Ok(key) => {
                self.spawns.register(key, claim.body);
                self.anchor_npc(key);
                // Task 20: the body is an interest subject from its spawn on.
                self.file_dynamic(UnitRef::Npc(key));
            }
            Err(BodyRefused::NoCombatValues) => {
                tracing::warn!(point = %point, npc_id = npc.0, "npc without combat values: not spawned");
                self.dungeon_body_gone(point);
            }
            Err(BodyRefused::NoActorId) => {
                tracing::warn!(
                    point = %point,
                    npc_id = npc.0,
                    "no actor id left for a spawned npc: not spawned"
                );
                self.dungeon_body_gone(point);
            }
        }
    }

    /// Apply phase: creates a body of `npc` of `slot` at `placement`, whose location is the one it
    /// stands at (the caller puts it on the ground, `ground.rs`; Task 18; a GM's spawn, Task 32): its
    /// vitals, an actor id of the spawned NPCs' allocator (K148), its clocks, NetGUIDs and streams,
    /// its box drop type, its regeneration clock. The caller registers it with the spawn manager and
    /// files it as an interest subject.
    pub(super) fn create_body(
        &mut self,
        npc: NpcId,
        slot: SpawnSlot,
        placement: Placement,
    ) -> Result<NpcKey, BodyRefused> {
        let now = self.tick_at;
        let vitals = self.vitals_of(npc).ok_or(BodyRefused::NoCombatValues)?;
        let actor_id = self
            .spawns
            .allocate_actor_id()
            .map_err(|_| BodyRefused::NoActorId)?;
        let clocks = AiClocks::random(&mut self.rng, now);
        // CW-DOOR: a castle gate's body replicates on the door the level places; every other body is a spawned actor.
        let is_gate = self
            .spawns
            .point_of(&slot.point)
            .is_some_and(|point| point.class == SpawnerClass::CastleWarDoor);
        let net = if is_gate {
            self.allocate_gate_net(npc, &slot.point)
        } else {
            // BATCH21-L: a point that names its actor's class (a portal's `PortalClass`) spawns that class.
            let class = self.body_class_of(npc, &slot.point);
            self.allocate_body_net(npc, class)
        };
        // The client's two streams of the body (Task 24), seeded from the stream seed the injected
        // RNG drew for its clocks (no extra draw); a respawn keeps them (the same actor).
        let streams = crate::random_stream::UnitStreams::seeded(stream_seed_of(clocks.stream_seed));
        // The montage stream (G-P3-70) from the seed's other half: no extra draw either.
        let montage_stream =
            crate::random_stream::FRandomStream::with_seed(montage_seed_of(clocks.stream_seed));
        // A guard tower stands for its nation (Phase 11 BATCH21-M): its faction is the nation's, which its monster
        // entry sends (the D6A-V recording's `Tower` entries carry nation 1) and the target rules read.
        let guard = self.session.content.spawns.guard_tower_of(&slot.point);
        let mut body = Npc::spawned(npc, slot, actor_id, vitals, placement, clocks, net);
        if let Some(guard) = guard {
            body.guard = Some(guard);
            body.unit.faction = crate::unit::Faction(guard.nation);
        }
        body.unit.streams = streams;
        body.montage_stream = montage_stream;
        // Task 30: the box drop type of the body, from its title (stream B; no draw while the
        // runtime flag is off).
        let settings = crate::loot::LootSettings::from_mechanics(&self.session.content.mechanics);
        let title = self
            .session
            .content
            .npc_stats
            .get(npc)
            .and_then(|s| s.title.map(|t| t.value))
            .unwrap_or(0);
        body.box_drop_type =
            super::loot::box_drop_type_at_spawn(title, &settings, &mut body.unit.streams.b);
        if body.guard.is_some() {
            body.init = self.npc_init(npc, body.box_drop_type);
        }
        let key = self.npcs.insert(body);
        // Its regeneration clock (Task 29): the first tick one interval after the spawn; a respawn
        // keeps it (the same actor).
        self.start_regen_clock(UnitRef::Npc(key), now);
        Ok(key)
    }

    /// The `InitNpcClinet` of a guard tower's body of `npc` (Phase 11 BATCH21-M, RE 924a958e6): its stat row's
    /// `npc_type` (content 1041: 62, which the client's `isGuardTower()` reads), name (else the template's), level and
    /// title (else the template's), its selling group or none, and the body's `box_drop_type`. `None` without a stat row,
    /// a level or an `npc_type`: then the body sends none.
    fn npc_init(&self, npc: NpcId, box_drop_type: u8) -> Option<crate::npc::NpcInit> {
        let content = &self.session.content;
        let stat = content.npc_stats.get(npc)?;
        let template = content.npcs.template(npc);
        let name = match (&stat.name, template) {
            (Some(name), _) => name.value.clone(),
            (None, Some(template)) => template.name.clone(),
            (None, None) => return None,
        };
        Some(crate::npc::NpcInit {
            name,
            npc_type: stat.npc_type?.value,
            selling_group: stat.selling_group.map_or(0, |group| group.value),
            level: stat.level?.value,
            title: stat
                .title
                .map(|title| title.value)
                .or_else(|| template.map(|t| t.npc_title))
                .unwrap_or_default(),
            box_drop_type,
        })
    }

    /// The class of the actor of a body of `npc` at `point` (BATCH21-L): the class the point names (a portal's
    /// `PortalClass`, `content.spawn_point.parameters.portal_class`), else the class its template names (the Monument
    /// of Fate's `RocoMoniment_Base_C`, `npc_template.actor_class_path`), when the catalog holds its net layout; else a
    /// spawned NPC's `BP_NPC_Base_C`. A class the point names that the catalog does not hold keeps `BP_NPC_Base_C`
    /// (logged): the body stays targetable, as before the class was known.
    fn body_class_of(&self, npc: NpcId, point: &SpawnPointId) -> BodyClass {
        let content = &self.session.content;
        if let Some(name) = content.spawns.actor_class_of(point) {
            return named_body_class(name).unwrap_or_else(|| {
                tracing::warn!(
                    point = %point,
                    npc_id = npc.0,
                    class = name,
                    "the point names an actor class without a net layout in the catalog: spawned as BP_NPC_Base_C"
                );
                BodyClass::SPAWNED_NPC
            });
        }
        content
            .npcs
            .template(npc)
            .and_then(|template| named_body_class(class_name_of_path(&template.actor_class_path)))
            .unwrap_or(BodyClass::SPAWNED_NPC)
    }

    /// The NetGUIDs of a new spawned body of `npc` whose actor is of `class` ([`Self::allocate_npc_net`] with the
    /// archetype of `class`).
    fn allocate_body_net(&mut self, npc: NpcId, class: BodyClass) -> NpcNet {
        let mut net = self.allocate_net(npc, class.actor);
        net.class = class;
        net
    }

    /// The NetGUIDs of a new body of `npc` (Task 20): its actor and its AI controller from the
    /// world's cache, and the archetype of its `kind`'s class at the first body (a spawned NPC, or a
    /// pet: Phase 4 Task 13). Without a world, or when the cache refuses (logged), the body is not
    /// replicated.
    pub(super) fn allocate_npc_net(&mut self, npc: NpcId, kind: DynamicKind) -> NpcNet {
        self.allocate_net(npc, kind.class())
    }

    /// The NetGUIDs of a new body of `npc` whose actor is of `class`, with the archetype of `class` at its first body.
    fn allocate_net(&mut self, npc: NpcId, class: &'static ClassInfo) -> NpcNet {
        let Some(zone) = self.zone.as_deref_mut() else {
            return NpcNet::default();
        };
        let allocated = zone
            .dynamic
            .ensure_class_archetype(class, &mut zone.cache)
            .and_then(|_| fact_class(facts::UDP_NPC_BEHAVIOR_COMPONENT_CLASS))
            .map_err(|error| error.to_string())
            .and_then(|behavior| {
                NpcNet::allocate(&mut zone.cache, behavior).map_err(|error| error.to_string())
            });
        allocated.unwrap_or_else(|error| {
            tracing::error!(npc_id = npc.0, %error, "spawned npc without a NetGUID: not replicated");
            NpcNet::default()
        })
    }

    /// The NetGUIDs of a castle gate's body of `npc` at `point` (CW-DOOR): the static NetGUID of the door the level
    /// places under the point's name (`<level>/<world>/PersistentLevel/<name>`, the door's class checksum), and a
    /// dynamic one for its AI controller. Without a world, for a point of another level, or when the cache refuses
    /// (logged), the body is not replicated.
    fn allocate_gate_net(&mut self, npc: NpcId, point: &SpawnPointId) -> NpcNet {
        let Some(zone) = self.zone.as_deref_mut() else {
            return NpcNet::default();
        };
        if point.level_path != zone.level_path {
            tracing::error!(npc_id = npc.0, point = %point, "castle gate of another level: not replicated");
            return NpcNet::default();
        }
        let allocated = persistent_level(&zone.level_path)
            .map(|level| {
                level.child(
                    &point.slot_object_name,
                    Load::NoLoad,
                    NetworkChecksum::Class(GATE_ACTOR_CLASS),
                )
            })
            .map_err(|error| error.to_string())
            .and_then(|path| {
                NpcNet::allocate_gate(&mut zone.cache, &path).map_err(|error| error.to_string())
            });
        allocated.unwrap_or_else(|error| {
            tracing::error!(npc_id = npc.0, %error, "castle gate without a NetGUID: not replicated");
            NpcNet::default()
        })
    }

    /// Apply phase: the NPC `key` stands at `position`, facing `yaw_deg`, moving with `velocity`
    /// (cm/s; `None` or zero when it stands): its canonical unit changes and it is refiled in the
    /// interest grid. The one movement hook of a spawned NPC: Task 21's apply of
    /// [`Effect::NpcMove`] calls it; the NPC's movement broadcast follows from the unit
    /// (`npc::broadcast`).
    pub(crate) fn move_npc(
        &mut self,
        key: NpcKey,
        position: glam::Vec3,
        yaw_deg: f32,
        velocity: Option<glam::Vec3>,
    ) {
        let Some(npc) = self.npcs.get_mut(key) else {
            return;
        };
        npc.unit.position = position;
        npc.unit.yaw_deg = yaw_deg;
        npc.unit.motion.velocity = velocity;
        self.refile_dynamic(UnitRef::Npc(key));
    }

    /// [`Self::move_npc`] between ticks. Test support only: production moves an NPC in the apply of
    /// its move (Task 21).
    #[doc(hidden)]
    pub fn set_npc_motion(
        &mut self,
        key: NpcKey,
        position: glam::Vec3,
        yaw_deg: f32,
        velocity: Option<glam::Vec3>,
    ) {
        self.move_npc(key, position, yaw_deg, velocity);
    }

    /// The vitals a body of `npc` spawns with: its combat-ready stat row's maxima (an unobserved
    /// maximum MP is 0, as the TCP entry of a level NPC sends it); `None` without combat values or
    /// with a maximum HP that is not positive.
    pub(super) fn vitals_of(&self, npc: NpcId) -> Option<Vitals> {
        let stat = self
            .session
            .content
            .npc_stats
            .get(npc)
            .filter(|s| s.is_combat_ready())?;
        let max_health = stat.maximum_health?.value;
        if max_health <= 0 {
            return None;
        }
        let max_mana = match stat.maximum_mana {
            Some(mana) if mana.value < 0 => {
                tracing::warn!(
                    npc_id = npc.0,
                    maximum_mana = mana.value,
                    "npc_stat maximum_mana is negative: the body spawns with 0 MP"
                );
                0
            }
            Some(mana) => mana.value,
            None => 0,
        };
        Some(Vitals {
            max_health,
            max_mana,
        })
    }

    /// Apply of [`Effect::RespawnNpc`]: claims the body's due respawn and revives it with the reset
    /// list, at its new placement on the ground (Phase 4 Task 4b). A waiting boss takes the upper-channel roll first; a failed roll waits another full
    /// delay.
    pub(super) fn respawn_npc(&mut self, key: NpcKey, placement: Placement) {
        let now = self.tick_at;
        if !self.spawns.claim_respawn(key, now) {
            tracing::debug!(npc = ?key, "npc respawn without a due wake: nothing revived");
            return;
        }
        if self.spawns.is_waiting_boss(key) && !self.spawns.passes_channel_roll(&mut self.rng) {
            let at = self.spawns.retry_respawn(key, now, &mut self.rng);
            if let (Some(at), Some(npc)) = (at, self.npcs.get_mut(key)) {
                npc.life = NpcLife::AwaitingRespawn { at };
            }
            tracing::debug!(
                npc = ?key,
                channel = self.def.channel,
                "boss roll failed on an upper channel: it waits another delay"
            );
            return;
        }
        let clocks = AiClocks::random(&mut self.rng, now);
        // Phase 4 Task 4b: the new placement on the ground, as at the spawn.
        let placement = match self.npcs.get(key) {
            Some(npc) => self.spawn_placement(npc.template, &npc.spawn.point, placement),
            None => placement,
        };
        if let Some(npc) = self.npcs.get_mut(key) {
            npc.revive(placement, clocks);
        }
        // Task 20: the same actor at its new placement (no close; its observers keep the channel).
        self.refile_dynamic(UnitRef::Npc(key));
        self.anchor_npc(key);
        self.portal_came_back(key);
    }

    /// Brings the dead body `key` back now, at a fresh placement of its spawn point, with its full vitals (the castle
    /// war's gates when the crystal falls, K390 (3)): its corpse end and its respawn are taken back. A living body and
    /// one without a spawn point stay as they are.
    pub(super) fn bring_back_npc(&mut self, key: NpcKey) {
        if self
            .npcs
            .get(key)
            .is_none_or(|npc| matches!(npc.life, NpcLife::Alive))
        {
            return;
        }
        let Some(placement) = self.spawns.bring_back(key, &mut self.rng) else {
            return;
        };
        let clocks = AiClocks::random(&mut self.rng, self.tick_at);
        let placement = match self.npcs.get(key) {
            Some(npc) => self.spawn_placement(npc.template, &npc.spawn.point, placement),
            None => placement,
        };
        if let Some(npc) = self.npcs.get_mut(key) {
            npc.revive(placement, clocks);
        }
        self.refile_dynamic(UnitRef::Npc(key));
        self.anchor_npc(key);
        self.portal_came_back(key);
    }

    /// Apply phase: the body `key` came back; a portal gate's `SpawnInit` goes to every connection that holds its
    /// channel (the multicast; BATCH21-L, `zone::udp_join::portal`), as its FX went dark with its death. Nothing for
    /// another body.
    fn portal_came_back(&mut self, key: NpcKey) {
        if !self
            .npcs
            .get(key)
            .is_some_and(|npc| npc.net.class.portal_gate)
        {
            return;
        }
        let players: Vec<crate::unit::PlayerId> = self.players.keys().collect();
        for player in players {
            if let Some(session) = self.udp_session_mut(player) {
                session.queue_portal_spawn_init(key);
            }
        }
    }

    /// `placement`, drawn at the spawn point `point` for a body of `template`, with the location the
    /// body stands at there ([`Instance::npc_spawned`]).
    fn spawn_placement(
        &self,
        template: NpcId,
        point: &SpawnPointId,
        placement: Placement,
    ) -> Placement {
        let spot = placement.location_cm;
        let slot = self.spawns.slot_anchor(point, spot).unwrap_or(spot);
        Placement {
            location_cm: self.npc_spawned(template, slot, spot),
            ..placement
        }
    }

    /// Anchors the leash of the body `key` at its spawn point's position (Task 21; for a boss point
    /// with locations, the location it was placed in), where its AI measures the slot distance.
    fn anchor_npc(&mut self, key: NpcKey) {
        let Some(npc) = self.npcs.get_mut(key) else {
            return;
        };
        if let Some(anchor) = self.spawns.slot_anchor(&npc.spawn.point, npc.memory.home) {
            npc.memory.anchor = anchor;
        }
    }

    /// Apply of [`Effect::NpcCorpseEnd`]: the corpse is gone and the body waits for its respawn.
    pub(super) fn npc_corpse_end(&mut self, key: NpcKey) {
        let Some(respawn_at) = self.spawns.claim_corpse_end(key, self.tick_at) else {
            return;
        };
        if let Some(npc) = self.npcs.get_mut(key)
            && matches!(npc.life, NpcLife::Corpse { .. })
        {
            npc.life = NpcLife::AwaitingRespawn { at: respawn_at };
        }
    }

    /// Apply of [`Effect::DespawnNpc`]: the NPC and every wake that names it go; its key is stale.
    pub(super) fn despawn_npc(&mut self, key: NpcKey) {
        self.spawns.forget(key);
        // Task 20: it disappears for its observers in this tick (their channels close).
        self.unfile_dynamic(UnitRef::Npc(key));
        if let Some(npc) = self.npcs.remove(key) {
            tracing::debug!(
                npc_id = npc.template.0,
                actor_id = npc.actor_id.get(),
                "npc removed"
            );
        }
    }

    /// Apply of [`Effect::Kill`]. A spawned NPC that is alive becomes a corpse, and its corpse end
    /// and respawn are stamped once ([`SpawnManager`]); a second kill of the body does nothing. Its
    /// observers get `NPC_C.DeathNotify`, then the reward funnel runs (Task 26). A player's death is
    /// [`Instance::kill_player`].
    pub(super) fn kill(&mut self, unit: UnitRef, killer: Option<UnitRef>) {
        // Task 25: a death closes the open cast and drops the over-time slots and the charges.
        self.magic_on_death(unit);
        let key = match unit {
            UnitRef::Npc(key) => key,
            UnitRef::Player(id) => {
                self.kill_player(id, killer);
                return;
            }
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {
                // A placed level actor or a loot box has no unit core that could die (spec 9.1).
                tracing::debug!(
                    ?unit,
                    ?killer,
                    "kill of a placed level actor: nothing to kill"
                );
                return;
            }
        };
        let now = self.tick_at;
        if !self.npcs.get(key).is_some_and(Npc::is_alive) {
            return;
        }
        // Task 28: a death ends every buff and the freeze.
        self.buffs_on_death(unit);
        let Some(corpse_until) = self.spawns.schedule_after_death(key, now, &mut self.rng) else {
            tracing::warn!(npc = ?key, "killed npc without spawn bookkeeping: left as it is");
            return;
        };
        let owner = self.loot_owner(key, killer);
        let credit = self
            .npcs
            .get_mut(key)
            .and_then(|npc| npc.die(now, corpse_until).then_some((npc.template, owner)));
        // The reward funnel of the death (Task 24 hands the loot owner of mode 0, D-4; Tasks 26, 27
        // and 30 add their parts), after the death's multicast (Task 26).
        if let Some((template, owner)) = credit {
            if let Some(killer) = killer {
                self.kill_passive(killer);
            }
            self.npc_death_notify(key);
            let by = match killer {
                Some(UnitRef::Player(id)) => Some(id),
                _ => owner,
            };
            self.event_unit_died(key, by);
            self.apply_effect(Effect::KillCredit {
                npc: key,
                template,
                owner,
            });
        }
    }
}

/// Why no body was created ([`Instance::create_body`]); nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BodyRefused {
    /// The NPC has no combat-ready stat row, or a maximum HP that is not positive.
    NoCombatValues,
    /// The spawned NPCs' actor ids are used up (K148).
    NoActorId,
}

/// The 32-bit seed of a body's streams: the high half of the stream seed of its clocks.
fn stream_seed_of(stream_seed: u64) -> u32 {
    u32::try_from(stream_seed >> 32).unwrap_or(u32::MAX)
}

/// The 32-bit seed of a body's montage stream (G-P3-70): the low half of the stream seed of its
/// clocks, the half [`stream_seed_of`] leaves.
fn montage_seed_of(stream_seed: u64) -> u32 {
    u32::try_from(stream_seed & u64::from(u32::MAX)).unwrap_or(u32::MAX)
}
