//! Spawn groups that come and go while the instance runs (Phase 7 Task 8, G-P3-40;
//! `docs/data/event-spawn-model.md` section 3): an event brings a group and takes it away again.
//!
//! - **One owner.** A group is there once: whoever brought it takes it away. The level's own groups belong
//!   to no event and cannot be brought or taken away.
//! - **Limits hold for events too.** A group that is switched off, or that its channel columns keep off this
//!   channel, is refused; so is a group that needs more actor ids than are free (K148), as a whole.
//! - **Next tick.** Bringing a group only schedules its bodies; none stands before the next tick.
//! - **One body per place.** A body that outlived its group ([`Leave::Killed`]) takes its place again when the
//!   group comes back: a boss nobody killed yesterday does not stand there twice today.
//! - **Nothing stored (K64 D4).** A restart forgets groups and clocks. Whoever still runs brings the group
//!   again, and its bosses wait a fresh delay, like every boss.
//!
//! Every function runs in the apply phase (R-ARCH-2).

use std::collections::BTreeSet;
use std::time::Instant;

use rand::RngExt;
use ro_content::{Content, SpawnEntryDef, SpawnPointDef, SpawnerClass};

use super::placement;
use super::queue::{Body, Retired, Wake};
use super::respawn::after;
use super::{NpcKey, SpawnManager};

/// Who brought a spawn group into an instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SpawnOwner {
    /// An occurrence of an event (`game.event_run.event_run_id`).
    EventRun(i64),
    /// The run of a room (`game.event_room_run.event_room_run_id`).
    RoomRun(i64),
}

/// How the bodies of a group appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachMode {
    /// As if the level had just started: a field slot after `SpawnFirstDelayMs`, a boss after its own delay
    /// and with the roll of the upper channels, and both respawn. Entries without times spawn nothing.
    AsPlaced,
    /// Every body at once and once only: no delay, no roll, no respawn (a time boss, whose event decides
    /// the minute). Entries without times spawn too, one body each.
    Once {
        /// How long a corpse of an entry without times stays, ms.
        corpse_ms: u32,
    },
    /// The bosses of an hour window (`bossTimeSpawner_C`): each point spawns at once, and again when the wait
    /// it drew at its last spawn is over. A boss that still lives then has no second one beside it: the next
    /// comes after its corpse (`guessed`; the spawner's own rule is only that the wait begins with the spawn).
    Window {
        /// How long a corpse stays, ms.
        corpse_ms: u32,
        /// The shortest wait between two spawns, ms.
        minimum_ms: u32,
        /// The longest, ms.
        maximum_ms: u32,
    },
}

/// What happens to the living bodies of a group that is taken away (`event_spawn.despawn_on_end`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    /// They vanish, without a kill: no loot, no experience. Corpses vanish with them.
    Now,
    /// They stay until they are killed, and nobody respawns.
    Killed,
}

/// Why a group was not brought. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AttachRefused {
    /// The instance spawns no NPC at all.
    #[error("the instance's NPCs were not populated")]
    NotPopulated,
    /// The instance's level has no point of the group.
    #[error("the level has no point of the group")]
    UnknownGroup,
    /// `spawn_group.is_enabled` is false.
    #[error("the group is switched off")]
    Disabled,
    /// The channel columns of the group keep it off this channel.
    #[error("the group does not stand on this channel")]
    OtherChannel,
    /// The level's default or an event has it there already.
    #[error("the group is there already")]
    AlreadyThere,
    /// No point of the group has a body this mode can spawn.
    #[error("no point of the group can spawn a body")]
    NothingToSpawn,
    /// The spawned NPCs' actor ids do not suffice (K148).
    #[error("the group needs {needed} actor ids, {free} are free")]
    ActorIds {
        /// What the group needs.
        needed: u64,
        /// What is left beside the bodies that are still to come.
        free: u64,
    },
}

/// A group that spawns now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Attachment {
    /// Who brought it; `None` = the level's own.
    owner: Option<SpawnOwner>,
    /// Whether its bodies come back.
    respawns: bool,
    /// The wait between two spawns of a point, ms, in an hour window.
    wait: Option<(u32, u32)>,
}

impl Attachment {
    /// A group the zone spawns by default.
    pub(super) const LEVEL: Self = Self {
        owner: None,
        respawns: true,
        wait: None,
    };
}

/// The bodies one entry of a point still needs.
struct Missing {
    point: usize,
    entry: u16,
    class: SpawnerClass,
    def: SpawnEntryDef,
    bodies: u16,
}

impl SpawnManager {
    /// The actor ids left beside the bodies whose first spawn is still to come.
    pub fn free_actor_ids(&self) -> u64 {
        let waiting = u64::try_from(self.queue.first_spawns()).unwrap_or(u64::MAX);
        self.actor_ids.remaining().saturating_sub(waiting)
    }

    /// Who brought group `code`; `None` when it is the level's own or not there.
    pub fn group_owner(&self, code: &str) -> Option<SpawnOwner> {
        self.groups.get(code).and_then(|group| group.owner)
    }

    /// Whether the bodies of group `code` come back after their death.
    pub(super) fn group_respawns(&self, code: &str) -> bool {
        self.groups.get(code).is_some_and(|group| group.respawns)
    }

    /// When a dead body of `point` comes back in an hour window: when the wait of its last spawn is over, and
    /// not before `earliest`. Draws the wait that begins then. `None` = the group is none of a window.
    pub(super) fn next_in_window(
        &mut self,
        code: &str,
        point: usize,
        earliest: Instant,
        rng: &mut impl rand::Rng,
    ) -> Option<Instant> {
        let (minimum_ms, maximum_ms) = self.groups.get(code)?.wait?;
        let at = self
            .window_waits
            .get(&point)
            .map_or(earliest, |ready| earliest.max(*ready));
        let wait = if maximum_ms > minimum_ms {
            rng.random_range(minimum_ms..=maximum_ms)
        } else {
            minimum_ms
        };
        self.window_waits.insert(point, after(at, wait));
        Some(at)
    }

    /// Brings group `code` for `owner` at `now` and returns the number of bodies scheduled; 0 when bodies
    /// that outlived its last visit hold every place.
    ///
    /// # Errors
    /// [`AttachRefused`]; nothing changed then, and nothing was drawn from `rng`.
    pub(crate) fn attach_group(
        &mut self,
        code: &str,
        owner: SpawnOwner,
        mode: AttachMode,
        content: &Content,
        rng: &mut impl rand::Rng,
        now: Instant,
    ) -> Result<u64, AttachRefused> {
        let settings = self.settings.ok_or(AttachRefused::NotPopulated)?;
        if self.groups.contains_key(code) {
            return Err(AttachRefused::AlreadyThere);
        }
        let mut known = content
            .spawns
            .group_points(&self.level_path, code)
            .peekable();
        let first = known.peek().ok_or(AttachRefused::UnknownGroup)?;
        if !first.group.is_enabled {
            return Err(AttachRefused::Disabled);
        }
        if !content.spawns.group_allows(code, self.channel) {
            return Err(AttachRefused::OtherChannel);
        }
        let points: Vec<SpawnPointDef> = known
            .filter_map(|point| spawnable(point, mode, content))
            .collect();
        if points.is_empty() {
            return Err(AttachRefused::NothingToSpawn);
        }
        let needed = points.iter().fold(0_u64, |sum, point| {
            sum.saturating_add(self.missing_at(point).map(|m| u64::from(m.1)).sum())
        });
        let free = self.free_actor_ids();
        if needed > free {
            return Err(AttachRefused::ActorIds { needed, free });
        }
        // Nothing is refused from here on.
        self.groups.insert(
            code.to_owned(),
            Attachment {
                owner: Some(owner),
                respawns: mode == AttachMode::AsPlaced,
                wait: match mode {
                    AttachMode::Window {
                        minimum_ms,
                        maximum_ms,
                        ..
                    } => Some((minimum_ms, maximum_ms)),
                    AttachMode::AsPlaced | AttachMode::Once { .. } => None,
                },
            },
        );
        let mut missing = Vec::new();
        for def in points {
            let bodies: Vec<(u16, u16)> = self.missing_at(&def).collect();
            let (class, entries) = (def.class, def.entries.clone());
            let point = self.hold_point(def);
            for (entry, bodies) in bodies {
                if let Some(def) = entries.get(usize::from(entry)) {
                    missing.push(Missing {
                        point,
                        entry,
                        class,
                        def: *def,
                        bodies,
                    });
                }
            }
        }
        let mut scheduled = 0_u64;
        for need in missing {
            for _ in 0..need.bodies {
                let counted = match mode {
                    // The effects of the bodies that appear at once are not used: their wakes are due now,
                    // and the next tick reads them.
                    AttachMode::AsPlaced => self.schedule_first(
                        need.point,
                        need.entry,
                        need.class,
                        &need.def,
                        &settings,
                        rng,
                        now,
                        &mut Vec::new(),
                    ),
                    AttachMode::Once { .. } => self.schedule_now(need.point, need.entry, rng, now),
                    AttachMode::Window { .. } => {
                        self.next_in_window(code, need.point, now, rng);
                        self.schedule_now(need.point, need.entry, rng, now)
                    }
                };
                scheduled = scheduled.saturating_add(u64::from(counted));
            }
        }
        Ok(scheduled)
    }

    /// Takes away every group `owner` brought and returns the bodies to remove now; the caller removes
    /// them. With [`Leave::Killed`] these are only the ones that waited for their respawn.
    pub(crate) fn detach_owner(&mut self, owner: SpawnOwner, leave: Leave) -> Vec<NpcKey> {
        let codes: BTreeSet<String> = self
            .groups
            .iter()
            .filter(|(_, group)| group.owner == Some(owner))
            .map(|(code, _)| code.clone())
            .collect();
        self.detach(&codes, leave)
    }

    /// [`Self::detach_owner`] for the one group `code`; nothing when `owner` did not bring it.
    pub(crate) fn detach_group(
        &mut self,
        code: &str,
        owner: SpawnOwner,
        leave: Leave,
    ) -> Vec<NpcKey> {
        if self.group_owner(code) != Some(owner) {
            return Vec::new();
        }
        self.detach(&BTreeSet::from([code.to_owned()]), leave)
    }

    fn detach(&mut self, codes: &BTreeSet<String>, leave: Leave) -> Vec<NpcKey> {
        self.detach_but(codes, leave, |_| false)
    }

    /// [`Self::detach`], but the bodies of the points `keeps` names stand on, and their spawns still come.
    fn detach_but(
        &mut self,
        codes: &BTreeSet<String>,
        leave: Leave,
        keeps: impl Fn(&SpawnPointDef) -> bool,
    ) -> Vec<NpcKey> {
        self.groups.retain(|code, _| !codes.contains(code));
        let points: BTreeSet<usize> = self
            .points
            .iter()
            .enumerate()
            .filter(|(_, point)| codes.contains(&point.group.code) && !keeps(point))
            .map(|(index, _)| index)
            .collect();
        self.queue.drop_spawns(|body| points.contains(&body.point));
        self.window_waits.retain(|point, _| !points.contains(point));
        let mut bodies: Vec<NpcKey> = self
            .bodies
            .iter()
            .filter(|(_, body)| points.contains(&body.point))
            .map(|(key, _)| key)
            .collect();
        if leave == Leave::Killed {
            bodies.retain(|npc| self.queue.retire(*npc) == Retired::Waiting);
        }
        bodies
    }

    /// Holds the level's own groups off for `owner` (an event during which the zone has no monsters: Death
    /// Valley's Deathmatch mode, official guide F 20151) and returns their bodies to remove now: their spawns and
    /// respawns are dropped, the groups of events stay. The placed pawns of the world events stay too
    /// ([`SpawnerClass::is_event_pawn`]: the Sevenfold monument stands on Death Valley's level, and a Sevenfold
    /// occurrence waits for its fall; review r2-lifecycle-2); one that dies meanwhile comes back with the release.
    /// Nothing when `owner` holds them already.
    pub(crate) fn hold_off_level_groups(&mut self, owner: SpawnOwner) -> Vec<NpcKey> {
        if self.held_off.contains_key(&owner) {
            return Vec::new();
        }
        let codes: BTreeSet<String> = self
            .groups
            .iter()
            .filter(|(_, group)| group.owner.is_none())
            .map(|(code, _)| code.clone())
            .collect();
        let bodies = self.detach_but(&codes, Leave::Now, |point| point.class.is_event_pawn());
        self.held_off.insert(owner, codes);
        bodies
    }

    /// Brings back the level's own groups that `owner` held off, as at the instance's start (each body after
    /// the first delay of its point), and returns the bodies scheduled.
    pub(crate) fn release_level_groups(
        &mut self,
        owner: SpawnOwner,
        rng: &mut impl rand::Rng,
        now: Instant,
    ) -> u64 {
        let (Some(codes), Some(settings)) = (self.held_off.remove(&owner), self.settings) else {
            return 0;
        };
        for code in &codes {
            self.groups.insert(code.clone(), Attachment::LEVEL);
        }
        let mut scheduled = 0_u64;
        for point in 0..self.points.len() {
            let Some(def) = self.points.get(point) else {
                continue;
            };
            if !codes.contains(&def.group.code) {
                continue;
            }
            let (class, entries) = (def.class, def.entries.clone());
            let missing: Vec<(u16, u16)> = self.missing_at(def).collect();
            for (entry, bodies) in missing {
                let Some(spawn) = entries.get(usize::from(entry)).copied() else {
                    continue;
                };
                for _ in 0..bodies {
                    let counted = self.schedule_first(
                        point,
                        entry,
                        class,
                        &spawn,
                        &settings,
                        rng,
                        now,
                        &mut Vec::new(),
                    );
                    scheduled = scheduled.saturating_add(u64::from(counted));
                }
            }
        }
        scheduled
    }

    /// The entries of `def` that lack bodies, as (entry, bodies): the entry's count less the living ones of
    /// an earlier visit of its group.
    fn missing_at<'a>(&'a self, def: &'a SpawnPointDef) -> impl Iterator<Item = (u16, u16)> + 'a {
        let point = self.by_id.get(&def.id).copied();
        (0_u16..).zip(&def.entries).map(move |(entry, spawn)| {
            let living = self
                .bodies
                .iter()
                .filter(|(npc, body)| {
                    Some(body.point) == point && body.entry == entry && !self.queue.names(*npc)
                })
                .count();
            let living = u16::try_from(living).unwrap_or(u16::MAX);
            (entry, spawn.count.saturating_sub(living))
        })
    }

    /// Adds `def` to the points, or puts it in the place it had; returns its position. Bodies may still name
    /// an entry of the old list, so a shorter list does not replace a longer one.
    fn hold_point(&mut self, def: SpawnPointDef) -> usize {
        if let Some(index) = self.by_id.get(&def.id).copied() {
            if let Some(held) = self.points.get_mut(index)
                && def.entries.len() >= held.entries.len()
            {
                *held = def;
            }
            return index;
        }
        let index = self.points.len();
        self.by_id.insert(def.id.clone(), index);
        self.points.push(def);
        index
    }

    /// Schedules one body of `entry` at `point` for `now`, without a delay or a roll.
    fn schedule_now(
        &mut self,
        point: usize,
        entry: u16,
        rng: &mut impl rand::Rng,
        now: Instant,
    ) -> bool {
        let Some(def) = self.points.get(point) else {
            return false;
        };
        let placement = placement::draw(def, rng);
        self.queue.push(
            now,
            Wake::Spawn {
                body: Body {
                    point,
                    entry,
                    boss_respawn_ms: None,
                },
                rolls: false,
                placement,
            },
        );
        true
    }
}

/// `point` with the entries `mode` can spawn; `None` when there is none. Field slots, boss points and the placed pawns
/// of the world events: every other class has rules of its own (Phase 7 Tasks 11a and 21).
fn spawnable(point: &SpawnPointDef, mode: AttachMode, content: &Content) -> Option<SpawnPointDef> {
    let is_known = match point.class {
        SpawnerClass::FieldSlot | SpawnerClass::Boss => true,
        // The pawns of the castle war, Sevenfold and the Five Clan fight stand where the level placed them (K390 (3),
        // K394).
        point_class if point_class.is_event_pawn() => true,
        // The monuments and portals stand with their level (K415 (10)), and the guard towers (Phase 11 BATCH21-M).
        point_class if point_class.stands_with_its_level() => true,
        SpawnerClass::BossHourWindow => matches!(mode, AttachMode::Window { .. }),
        _ => false,
    };
    if !point.is_enabled || !is_known {
        return None;
    }
    let mut kept = point.clone();
    match mode {
        // A boss that is neither of the map nor of a dungeon never comes by itself (`npc::boss`, rule 1).
        AttachMode::AsPlaced => {
            if point.class == SpawnerClass::Boss && !point.is_map_npc && !point.is_dungeon {
                return None;
            }
        }
        // After the timed entries, so an entry has the same number in both modes.
        AttachMode::Once { corpse_ms } | AttachMode::Window { corpse_ms, .. } => {
            kept.entries
                .extend(point.untimed_entries.iter().map(|npc| SpawnEntryDef {
                    npc: *npc,
                    count: 1,
                    respawn_min_ms: 0,
                    respawn_max_ms: 0,
                    corpse_ms,
                }));
        }
    }
    kept.untimed_entries.clear();
    kept.entries
        .retain(|entry| content.npc_stats.is_combat_ready(entry.npc));
    (!kept.entries.is_empty()).then_some(kept)
}
