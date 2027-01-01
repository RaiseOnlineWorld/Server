//! The spawn manager of an instance (plan Phase 3 Task 18): which bodies the level spawns, when,
//! and where.
//!
//! **What spawns.** The points of the instance's level that the selection by zone, level and channel
//! keeps ([`ro_content::SpawnTable::spawnable_for`], D-10 as ruled, G-P3-40): the enabled
//! `BP_SpawnerSlot_C` and `bossSpawner_C` points of the enabled level groups, each with the entries
//! whose monster has combat values and times. Time bosses, hour-window bosses, towers, monuments, portals and dungeon
//! slots are not among them (Phase 7, or listed only). An event brings its own groups and takes them away
//! again (`npc::attach`).
//!
//! **When.** [`SpawnManager::populate`] at instance start schedules the first spawns instead of
//! spawning at once: a field slot's bodies `SpawnFirstDelayMs` after the start (15 s, Rise's
//! "15 s after the level begins", verified), a boss after its boss delay (`npc::boss`); only a
//! dungeon boss appears at once. The schedule is one time-ordered queue of wakes; every tick
//! [`SpawnManager::due`] reads the wakes that are due, without a sweep over every NPC (R-RUST-7), and
//! proposes one effect per wake. The apply of that effect claims its wake (the k-th effect of a slot
//! takes the k-th due wake of that slot, in queue order), so a late tick releases each due body
//! once, never a burst, and a wake is never released twice (HDKO's lesson: a stamp that is not
//! cleared revives the body on every pass, `hdko/game/unit/Npc.cpp:240-243`). Nothing is persisted
//! (K64 D4).
//!
//! **Where.** `npc::placement` draws the spot and the facing (K98 O-3, seeded).
//!
//! Every draw comes from the instance's seeded RNG (R-ARCH-8) at instance start or in the apply
//! phase; compute only reads (R-ARCH-2).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Instant;

use glam::Vec3;
use ro_content::{
    Content, CountKey, MechanicSettings, MsKey, SpawnEntryDef, SpawnPointDef, SpawnPointId,
    SpawnerClass,
};
use ro_util::{NpcId, ZoneId};
use slotmap::SecondaryMap;

use super::attach::Attachment;
use super::boss::{self, BossStart};
use super::placement;
use super::queue::{Body, Wake, WakeQueue};
use super::respawn::after;
use super::{NpcConfig, NpcKey};
use crate::effect::Effect;
use crate::instance::{ActorIdAllocator, ActorIdRange};

/// The spawn constants of `content.mechanic_setting` (K146, `mechanic_setting.md` §2), read once
/// when the manager is populated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnSettings {
    /// `SpawnFirstDelayMs`: the first spawn of a field slot after the instance start, ms.
    pub first_delay_ms: u32,
    /// `BossUpperChannelFrom`: the first channel on which a boss spawns only on a passed roll.
    pub boss_upper_channel_from: u16,
    /// `BossUpperChannelRollMax`: the roll is drawn in `0..=boss_roll_max`.
    pub boss_roll_max: u32,
    /// `BossUpperChannelPassMax`: the boss spawns when the roll is at most this.
    pub boss_pass_max: u32,
}

impl SpawnSettings {
    /// The settings of the loaded mechanic keys. The load's range checks keep each key inside its
    /// type; the fallbacks are never taken.
    pub fn from_mechanics(mechanics: &MechanicSettings) -> Self {
        let count = |key| u32::try_from(mechanics.count(key)).unwrap_or(u32::MAX);
        Self {
            first_delay_ms: mechanics.ms(MsKey::SpawnFirstDelayMs),
            boss_upper_channel_from: u16::try_from(mechanics.count(CountKey::BossUpperChannelFrom))
                .unwrap_or(u16::MAX),
            boss_roll_max: count(CountKey::BossUpperChannelRollMax),
            boss_pass_max: count(CountKey::BossUpperChannelPassMax),
        }
    }
}

/// The spawn schedule of one instance: the level's spawnable points, the queue of wakes, the
/// bookkeeping of every spawned body and the actor ids of spawned NPCs.
#[derive(Debug)]
pub struct SpawnManager {
    /// The instance's channel, from 1 (the upper-channel boss roll).
    pub(super) channel: u16,
    /// Whether the instance's zone is a global main zone (`npc::boss::is_global_main_zone`).
    pub(super) global_main_zone: bool,
    config: Option<NpcConfig>,
    pub(super) settings: Option<SpawnSettings>,
    /// The level the manager was populated for; empty before.
    pub(super) level_path: String,
    /// The groups that spawn now, by code; a group that is not here respawns nothing (`npc::attach`).
    pub(super) groups: BTreeMap<String, Attachment>,
    /// When each point of an hour window may spawn again.
    pub(super) window_waits: BTreeMap<usize, Instant>,
    /// The level's own groups an event holds off while it runs (`npc::attach`, Death Valley's Deathmatch mode).
    pub(super) held_off: BTreeMap<super::SpawnOwner, BTreeSet<String>>,
    /// The spawnable points of the level and of every group an event ever brought, each with its
    /// spawnable entries. A point is never removed, so a body's position in the list stays valid.
    pub(super) points: Vec<SpawnPointDef>,
    pub(super) by_id: HashMap<SpawnPointId, usize>,
    pub(super) queue: WakeQueue,
    /// The bookkeeping of every spawned body.
    pub(super) bodies: SecondaryMap<NpcKey, Body>,
    /// The bodies a GM spawned (Phase 3 Task 32) with their corpse time, ms: no spawn point, never
    /// a respawn ([`SpawnManager::register_gm`]).
    pub(super) gm_bodies: SecondaryMap<NpcKey, u32>,
    pub(super) actor_ids: ActorIdAllocator,
    id_capacity: u64,
}

/// An allocator without an id: a manager that was not populated spawns nothing.
fn no_actor_ids() -> ActorIdAllocator {
    let (first, last) = (1, 0);
    ActorIdAllocator::new(first..=last)
}

impl Default for SpawnManager {
    fn default() -> Self {
        Self::empty()
    }
}

impl SpawnManager {
    /// A manager that spawns nothing (an instance whose NPCs were not populated).
    pub fn empty() -> Self {
        Self {
            channel: 0,
            global_main_zone: false,
            config: None,
            settings: None,
            level_path: String::new(),
            groups: BTreeMap::new(),
            window_waits: BTreeMap::new(),
            held_off: BTreeMap::new(),
            points: Vec::new(),
            by_id: HashMap::new(),
            queue: WakeQueue::default(),
            bodies: SecondaryMap::new(),
            gm_bodies: SecondaryMap::new(),
            actor_ids: no_actor_ids(),
            id_capacity: 0,
        }
    }

    /// A manager for channel `channel` (from 1) of a zone that is a global main zone or not
    /// (`npc::boss::is_global_main_zone`), whose bodies take their actor ids from `actor_ids`.
    pub fn new(
        channel: u16,
        global_main_zone: bool,
        actor_ids: ActorIdRange,
        config: NpcConfig,
    ) -> Self {
        let id_capacity = actor_ids
            .last
            .checked_sub(actor_ids.first)
            .map_or(0, |n| n.saturating_add(1));
        Self {
            channel,
            global_main_zone,
            config: Some(config),
            actor_ids: ActorIdAllocator::new(actor_ids.ids()),
            id_capacity,
            ..Self::empty()
        }
    }

    /// Schedules the first spawns of `level_path` at instance start `now` (see the module docs), of the
    /// groups `zone` spawns there on the manager's channel, and returns the spawns that happen at once
    /// (dungeon bosses), for the caller to apply now. Warns
    /// when the bodies counted exceed `[npc] max_per_instance` or the actor ids of spawned NPCs.
    pub fn populate(
        &mut self,
        zone: ZoneId,
        level_path: &str,
        content: &Content,
        rng: &mut impl rand::Rng,
        now: Instant,
    ) -> Vec<Effect> {
        let settings = SpawnSettings::from_mechanics(&content.mechanics);
        self.settings = Some(settings);
        level_path.clone_into(&mut self.level_path);
        let elsewhere = content
            .spawns
            .groups_elsewhere(zone, level_path, self.channel);
        if !elsewhere.is_empty() {
            tracing::info!(
                level_path,
                zone_id = zone.0,
                channel = self.channel,
                groups = ?elsewhere,
                "spawn groups of other zones or channels left out"
            );
        }
        let Some(level) =
            content
                .spawns
                .spawnable_for(zone, level_path, self.channel, &content.npc_stats)
        else {
            tracing::info!(level_path, "level has no spawn point: no NPC spawns");
            return Vec::new();
        };
        self.points = level.spawnable;
        self.by_id = self
            .points
            .iter()
            .enumerate()
            .map(|(index, point)| (point.id.clone(), index))
            .collect();
        self.groups = self
            .points
            .iter()
            .map(|point| (point.group.code.clone(), Attachment::LEVEL))
            .collect();
        let mut at_once = Vec::new();
        let mut bodies: u64 = 0;
        for point in 0..self.points.len() {
            let Some(def) = self.points.get(point) else {
                continue;
            };
            let (class, entries, id) = (def.class, def.entries.clone(), def.id.clone());
            for (index, entry) in entries.iter().enumerate() {
                let Ok(entry_index) = u16::try_from(index) else {
                    tracing::warn!(point = %id, "spawn point with more than 65535 entries");
                    break;
                };
                for _ in 0..entry.count {
                    let counted = self.schedule_first(
                        point,
                        entry_index,
                        class,
                        entry,
                        &settings,
                        rng,
                        now,
                        &mut at_once,
                    );
                    bodies = bodies.saturating_add(u64::from(counted));
                }
            }
        }
        self.warn_capacity(level_path, bodies);
        tracing::info!(
            level_path,
            points = self.points.len(),
            bodies,
            at_once = at_once.len(),
            "npc spawns scheduled"
        );
        at_once
    }

    /// Schedules the first spawn of one body; `true` when the body will spawn.
    #[allow(
        clippy::too_many_arguments,
        reason = "one body's schedule: slot, class, entry, settings, rng, time and the at-once list"
    )]
    pub(super) fn schedule_first(
        &mut self,
        point: usize,
        entry_index: u16,
        class: SpawnerClass,
        entry: &SpawnEntryDef,
        settings: &SpawnSettings,
        rng: &mut impl rand::Rng,
        now: Instant,
        at_once: &mut Vec<Effect>,
    ) -> bool {
        let field = Body {
            point,
            entry: entry_index,
            boss_respawn_ms: None,
        };
        let Some(def) = self.points.get(point) else {
            return false;
        };
        match class {
            // A placed pawn of a world event spawns like a field slot of one body at its place (K390 (3)); so do a
            // monument and a portal, on their boss points (K415 (10), `SpawnerClass::stands_with_its_level`), and a
            // guard tower at its place (Phase 11 BATCH21-M).
            SpawnerClass::FieldSlot
            | SpawnerClass::CastleWarCrystal
            | SpawnerClass::CastleWarDoor
            | SpawnerClass::SevenfoldMonument
            | SpawnerClass::FiveClanCrystal
            | SpawnerClass::Monument
            | SpawnerClass::Portal
            | SpawnerClass::Tower => {
                let placement = placement::draw(def, rng);
                self.queue.push(
                    after(now, settings.first_delay_ms),
                    Wake::Spawn {
                        body: field,
                        rolls: false,
                        placement,
                    },
                );
                true
            }
            SpawnerClass::Boss => match boss::start(def, entry, rng) {
                BossStart::AtOnce => {
                    let placement = placement::draw(def, rng);
                    let wake = Wake::Spawn {
                        body: field,
                        rolls: false,
                        placement,
                    };
                    at_once.extend(self.effect_of(&wake));
                    self.queue.push(now, wake);
                    true
                }
                BossStart::Waits {
                    respawn_time_ms,
                    wait_ms,
                } => {
                    let placement = placement::draw(def, rng);
                    let body = Body {
                        boss_respawn_ms: Some(respawn_time_ms),
                        ..field
                    };
                    // Rise kills the boss at begin-play through its death path (HP = -1,
                    // OnDeathServer), so the first wait follows the corpse time like every wait
                    // after a death (the registered corpse-then-delay order, `npc::respawn`).
                    self.queue.push(
                        after(after(now, entry.corpse_ms), wait_ms),
                        Wake::Spawn {
                            body,
                            rolls: true,
                            placement,
                        },
                    );
                    true
                }
                BossStart::Never => {
                    tracing::debug!(
                        point = %def.id,
                        "boss point without map npc: removed at start, never spawns"
                    );
                    false
                }
            },
            // The selection keeps field slots and boss points only (D-10 as ruled).
            _ => false,
        }
    }

    fn warn_capacity(&self, level_path: &str, bodies: u64) {
        if let Some(config) = self.config
            && bodies > u64::from(config.max_per_instance.get())
        {
            tracing::warn!(
                level_path,
                bodies,
                max_per_instance = config.max_per_instance.get(),
                "the level spawns more NPCs than [npc] max_per_instance"
            );
        }
        if bodies > self.id_capacity {
            tracing::warn!(
                level_path,
                bodies,
                actor_ids = self.id_capacity,
                "the level spawns more NPCs than there are actor ids for them: the rest is not spawned"
            );
        }
    }

    /// The effects of the wakes due at `now`, in time order (compute; read-only).
    pub fn due(&self, now: Instant) -> Vec<Effect> {
        let mut out = Vec::new();
        self.due_into(now, &mut out);
        out
    }

    /// [`SpawnManager::due`] into the compute pass's effect buffer, without a temporary list.
    pub fn due_into(&self, now: Instant, out: &mut Vec<Effect>) {
        out.extend(self.queue.due(now).filter_map(|wake| self.effect_of(wake)));
    }

    /// When the next wake is due, if any.
    pub fn next_due_at(&self) -> Option<Instant> {
        self.queue.next_due_at()
    }

    /// The actor id the next spawned body takes; `None` once the range is spent (Task 31 fix round
    /// 1: what the placed actors of type 18 must leave untouched).
    pub fn next_actor_id(&self) -> Option<u64> {
        self.actor_ids.peek()
    }

    /// Number of scheduled wakes.
    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// When the respawn of `npc` is scheduled, if it is.
    pub fn respawn_due_at(&self, npc: NpcKey) -> Option<Instant> {
        self.queue.respawn_due_at(npc)
    }

    /// Whether `npc` is a body a GM spawned (Phase 3 Task 32).
    pub fn is_gm_body(&self, npc: NpcKey) -> bool {
        self.gm_bodies.contains_key(npc)
    }

    /// The corpse time of a body of `template` a GM spawns, ms: the `DisappearTime` of the first
    /// entry of the level's spawnable points that names it, 0 when none does (guessed, registered:
    /// a GM's request carries no corpse time the server serves).
    pub(crate) fn gm_corpse_ms(&self, template: NpcId) -> u32 {
        self.points
            .iter()
            .flat_map(|point| point.entries.iter())
            .find(|entry| entry.npc == template)
            .map_or(0, |entry| entry.corpse_ms)
    }

    /// The `RespawnTime` a waiting boss body drew at instance start, ms; `None` for every other
    /// body.
    pub fn boss_respawn_ms(&self, npc: NpcKey) -> Option<u32> {
        self.bodies.get(npc).and_then(|b| b.boss_respawn_ms)
    }

    /// The templates the level's spawnable points name, in point and entry order (repeats
    /// included).
    pub(crate) fn templates(&self) -> impl Iterator<Item = NpcId> + '_ {
        self.points
            .iter()
            .flat_map(|point| point.entries.iter().map(|entry| entry.npc))
    }

    /// The point a body of `point` placed at `placed` is anchored to: the point's position, or, for
    /// a point with locations (a boss point), the centre of the location nearest to the placement
    /// (the one it was drawn in). `None` for a point the manager does not hold.
    pub(crate) fn slot_anchor(&self, point: &SpawnPointId, placed: Vec3) -> Option<Vec3> {
        let def = self.points.get(*self.by_id.get(point)?)?;
        let distance = |at: Vec3| (at - placed).truncate().length_squared();
        let nearest = def
            .locations
            .iter()
            .map(|location| location.placement.location_cm)
            .min_by(|a, b| distance(*a).total_cmp(&distance(*b)));
        Some(nearest.unwrap_or(def.placement.location_cm))
    }

    /// The spawnable points of the level (and of the groups an event brought), in their order.
    pub(crate) fn points(&self) -> &[SpawnPointDef] {
        &self.points
    }

    /// The point `id`, if this instance spawns it.
    pub(crate) fn point_of(&self, id: &SpawnPointId) -> Option<&SpawnPointDef> {
        self.points.get(*self.by_id.get(id)?)
    }

    /// The channel the manager rolls for.
    pub fn channel(&self) -> u16 {
        self.channel
    }

    /// The spawn constants, once populated.
    pub fn settings(&self) -> Option<&SpawnSettings> {
        self.settings.as_ref()
    }

    /// The effect a wake proposes when it is due.
    pub(super) fn effect_of(&self, wake: &Wake) -> Option<Effect> {
        Some(match wake {
            Wake::Spawn {
                body, placement, ..
            } => {
                let point = self.points.get(body.point)?;
                let entry = point.entries.get(usize::from(body.entry))?;
                Effect::SpawnNpc {
                    point: point.id.clone(),
                    entry: body.entry,
                    npc: entry.npc,
                    placement: *placement,
                }
            }
            Wake::CorpseEnd { npc, .. } => Effect::NpcCorpseEnd { npc: *npc },
            Wake::Respawn { npc, placement } => Effect::RespawnNpc {
                npc: *npc,
                placement: *placement,
            },
            Wake::Despawn { npc } => Effect::DespawnNpc { npc: *npc },
        })
    }
}
