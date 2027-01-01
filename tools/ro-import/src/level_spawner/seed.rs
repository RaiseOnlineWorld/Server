//! The seed: the rows the level export translates to (`spawn_point.md` section 7). Pure.
//!
//! Every actor of a spawner class becomes one `spawn_point` with its entries and candidate locations.
//! Time bosses (`TimeBos`) go to a group `<level>/time_boss_<hour>` of their own and become daily
//! events (decision 3, `events.rs`); hour-window bosses go to `<level>/hour_window`; every other actor
//! to `<level>/level`, which `zone_spawn_group` attaches to every zone of the level in 14f `zone_map`.
//! Slots of a season's monsters go to the season's group ([`SEASONS`]), which only its event brings.
//!
//! Seed errors (`spawn_point.md` section 7 "Errors") are listed and their actors skipped: a level
//! without a `zone_map` row, an NPC that is neither in `npc_template` nor in `npc_server_template`, an
//! unknown spawner class, a value a table check would refuse.

use std::collections::{BTreeMap, BTreeSet};

use super::events::{self, EventSeed};
use super::export::{LevelSpawners, SlotEntry, Spawner, SpawnerClass, Spawns, level_name};
use super::room_events::{self, CalendarRow};
use super::rows::{
    Provenance, RowStatus, SpawnEntry, SpawnGroup, SpawnLocation, SpawnPoint, ZoneSpawnGroup,
};
use crate::extract::EnumCatalog;

/// The snapshot file every seeded row comes from, for `row_basis`.
const SOURCE_FILE: &str = "data/levels/level-actors.jsonl";
/// The group suffixes (`spawn_group.md` section "Rows").
const LEVEL_GROUP: &str = "level";
const HOUR_WINDOW_GROUP: &str = "hour_window";
/// The zone whose levels keep their monuments and portals (K423 (4), user 2027-01-01): Death Valley
/// (`content.zone_definition`, `content.zone_map`).
pub(super) const PERSISTENT_MONUMENT_ZONE: i32 = 6000;
/// The end of the `row_basis` of a monument or portal the seed writes off ([`PERSISTENT_MONUMENT_ZONE`]); content 1047
/// appends the same text on a database seeded before.
pub(super) const MONUMENT_OFF: &str = "; off: K423 (4), a monument or portal stands persistently (K415 (10)) only in \
     the levels of the Death Valley zone 6000";
/// Monsters that stand in a level only while an event runs. The migration of the event owns the group and its
/// `event_spawn` row (or, for Titan's Arena, the setting that names the group); nothing attaches the group to a zone.
const SEASONS: [Season; 3] = [
    Season {
        level_path: "/Game/Maps/Dorion/L_Dorion",
        // Snowman and Chestmunch: 15 slots each, new in the client of patch 17.0.0 (migration content/0542).
        npcs: &[62_002, 62_006],
        group: "L_Dorion/christmas",
        replaced: None,
    },
    Season {
        level_path: "/Game/Maps/Narungard/L_Narungard",
        // The level's only spawner, a boss point of Santa Claus (migration content/0552).
        npcs: &[62_005],
        group: "L_Narungard/santa",
        replaced: Some(Replaced {
            level_npc: 62_005,
            npc: 62_018,
            why: "K331: the boss of Narungard's 23:00 event (patch 17.0.0) is Ayaz Ata 62018 at the level's Santa \
                  Claus point, guessed (62018 and 62020 are the same client row; no level places either)",
        }),
    },
    Season {
        level_path: "/Game/Maps/ClanBoss5v5/L_ClanBoss_5v5",
        // Balrog 21005, the boss of Titan's Arena: it appears 5 to 7 minutes after the map opens (F20957), so only the
        // fight brings it (migration content/0985; event -105's `boss_spawn_group`).
        npcs: &[21_005],
        group: "L_ClanBoss_5v5/titan_boss",
        replaced: None,
    },
];
/// A monster the event puts at the slot in place of the level's.
struct Replaced {
    level_npc: i32,
    npc: i32,
    /// Why, for `row_basis`.
    why: &'static str,
}
/// Spawners of a level that stand in a group of their own because they spawn on the first channels only and at
/// an official interval (K302 (4)).
struct ChannelGroup {
    level_path: &'static str,
    /// The actor names (`slot_object_name`).
    slots: &'static [&'static str],
    /// The suffix of the group code after the level name.
    suffix: &'static str,
    /// The highest channel the group spawns on (`spawn_group.maximum_channel_number`).
    maximum_channel_number: i16,
    /// The respawn time of each entry, seconds, the shortest and the longest.
    respawn_seconds: f32,
    /// How long a body lies, seconds.
    disappear_seconds: f32,
    /// Why, for `row_basis`.
    why: &'static str,
}

const CHANNEL_GROUPS: [ChannelGroup; 1] = [ChannelGroup {
    level_path: "/Game/Maps/DeathValley/L_IsleOfConquest_Revize",
    // Lizardbane, Wyrmcaster, Lizardflame and Lizardblade, the four skill book bosses.
    slots: &[
        "SkillBook1_12",
        "SkillBook2_13",
        "SkillBook3_14",
        "SkillBook4_15",
    ],
    suffix: "skill_book",
    maximum_channel_number: 2,
    respawn_seconds: 240.0,
    // The level's 10 s of three of them; Lizardflame's 320 s looks shifted (Phase 7 Task 8 report, U-2).
    disappear_seconds: 10.0,
    why: "K302 (4): the four skill book bosses of Death Valley spawn on channels 1 and 2 only (PN 9.0.4) and \
          every 4 minutes, all four alike (PN 9.0.4); the body time is guessed (the level's 10 s)",
}];

/// An event-room actor whose return an official text sets in place of the level's `ActorRespawnTime`.
pub(super) struct RoomActorReturn {
    pub(super) level_path: &'static str,
    pub(super) actor: &'static str,
    /// Seconds until it comes back.
    pub(super) respawn_seconds: f32,
    /// Why, for `row_basis`.
    pub(super) why: &'static str,
}

/// The Crystals of Order and Chaos of Crystal Fortress War (K410 (9)); migration content/0961 writes the same into a
/// database that was seeded before.
pub(super) const ROOM_ACTOR_RETURNS: [RoomActorReturn; 2] = [
    RoomActorReturn {
        level_path: CRYSTAL_FORTRESS,
        actor: "TeamAactorSpawn",
        respawn_seconds: CRYSTAL_RETURN_SECONDS,
        why: CRYSTAL_RETURN_WHY,
    },
    RoomActorReturn {
        level_path: CRYSTAL_FORTRESS,
        actor: "TeamBActorSpawn",
        respawn_seconds: CRYSTAL_RETURN_SECONDS,
        why: CRYSTAL_RETURN_WHY,
    },
];
const CRYSTAL_FORTRESS: &str = "/Game/Maps/CrystalFortress/L_CrystalFortress";
/// 10 minutes.
const CRYSTAL_RETURN_SECONDS: f32 = 600.0;
const CRYSTAL_RETURN_WHY: &str = "K410 (9): the Crystal of Order and the Crystal of Chaos come back after 10 minutes, as the official guide F 12820 (2026 text) says; the level's ActorRespawnTime is 300 s";

/// The channel group of `spawner`, if it stands in one.
fn channel_group(level: &LevelSpawners, spawner: &Spawner) -> Option<&'static ChannelGroup> {
    CHANNEL_GROUPS.iter().find(|group| {
        group.level_path == level.level_path && group.slots.contains(&spawner.name.as_str())
    })
}

/// The catalog enum of `spawn_point_entry.difficulty`.
const DIFFICULTY_ENUM: &str = "EDungeonDifficulty";
/// Count of the single entry of an event-room actor or a placed tower.
const SINGLE_COUNT: i32 = 1;

struct Season {
    level_path: &'static str,
    npcs: &'static [i32],
    group: &'static str,
    replaced: Option<Replaced>,
}

/// The group of the season `spawner` belongs to: every monster of the slot is one of its monsters.
fn season_group(level: &LevelSpawners, spawner: &Spawner) -> Option<&'static Season> {
    let Spawns::Slots(lists) = &spawner.spawns else {
        return None;
    };
    let npcs: Vec<i32> = lists.iter().flatten().map(|entry| entry.npc_id).collect();
    if npcs.is_empty() {
        return None;
    }
    SEASONS.iter().find(|season| {
        season.level_path == level.level_path && npcs.iter().all(|npc| season.npcs.contains(npc))
    })
}

/// What the seed of a level export holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seed {
    pub groups: Vec<SpawnGroup>,
    pub points: Vec<SpawnPoint>,
    pub entries: Vec<SpawnEntry>,
    pub locations: Vec<SpawnLocation>,
    pub zone_groups: Vec<ZoneSpawnGroup>,
    pub events: EventSeed,
    /// `<what>: <reason>`: actors and levels that were skipped (seed errors).
    pub errors: Vec<String>,
    /// The `(level_path, slot_object_name)` of the skipped actors: rows the tables may hold for them
    /// are neither compared nor reported as removed.
    pub skipped: BTreeSet<(String, String)>,
    /// The dropped list (`spawn_point.md` section 7): `<owner>: <members>: <reason> (<n> values)`.
    pub dropped: Vec<String>,
}

/// What the seed needs besides the export.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// Level path to the zones 14f `zone_map` lists it under.
    pub zone_levels: BTreeMap<String, BTreeSet<i32>>,
    /// `npc_template` ∪ `npc_server_template`.
    pub known_npcs: BTreeSet<i32>,
    /// `content.item`.
    pub known_items: BTreeSet<i32>,
    /// `content.item` by `icon_id`: icon to its items (K88).
    pub item_icons: BTreeMap<i32, BTreeSet<i32>>,
    /// `content.item` kind (Rise Kind) by item (K90).
    pub item_kinds: BTreeMap<i32, i32>,
    /// 14g `content.event_calendar`, in key order.
    pub calendar: Vec<CalendarRow>,
    /// The calendar and room events to seed: [`room_events::EVENTS`] (empty by default).
    pub room_events: &'static [room_events::EventSpec],
}

/// The seed of the level lines, in the order given (the export's order).
pub fn seed(levels: &[LevelSpawners], context: &Context) -> Seed {
    let mut seed = Seed::default();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut time_bosses = Vec::new();
    let mut hour_window_groups = Vec::new();
    for level in levels {
        if level.spawners.is_empty() && level.unknown_classes.is_empty() {
            continue;
        }
        for (actor, class) in &level.unknown_classes {
            seed.errors.push(format!(
                "{}:{actor}: unknown spawner class {class} (spawn_point.md section 7); not seeded",
                level.level_path
            ));
        }
        if level.spawners.is_empty() {
            continue;
        }
        let name = level_name(&level.level_path).to_owned();
        if let Some(other) = names.insert(name.clone(), level.level_path.clone()) {
            seed.errors.push(format!(
                "{}: its level name {name} is also the name of {other}, so the group codes would collide; its {} actor(s) are skipped",
                level.level_path,
                level.spawners.len()
            ));
            skip_all(&mut seed, level);
            continue;
        }
        let Some(zones) = context.zone_levels.get(&level.level_path) else {
            seed.errors.push(format!(
                "{}: the level has {} spawner actor(s) but no row in content.zone_map; they are skipped",
                level.level_path,
                level.spawners.len()
            ));
            skip_all(&mut seed, level);
            continue;
        };
        let mut level_group = false;
        let mut hour_window = false;
        let mut channel_groups: Vec<&'static ChannelGroup> = Vec::new();
        for spawner in &level.spawners {
            let group = if spawner.slot.as_ref().is_some_and(|s| s.is_time_boss) {
                match events::time_boss(level, spawner) {
                    Ok(time_boss) => {
                        let code = time_boss.group_code.clone();
                        time_bosses.push(time_boss);
                        code
                    }
                    Err(reason) => {
                        skip(&mut seed, level, spawner, &reason);
                        continue;
                    }
                }
            } else if spawner.class == SpawnerClass::HourWindowBoss {
                hour_window = true;
                group_code(&name, HOUR_WINDOW_GROUP)
            } else if let Some(season) = season_group(level, spawner) {
                season.group.to_owned()
            } else if let Some(limited) = channel_group(level, spawner) {
                if !channel_groups.iter().any(|g| std::ptr::eq(*g, limited)) {
                    channel_groups.push(limited);
                }
                group_code(&name, limited.suffix)
            } else {
                level_group = true;
                group_code(&name, LEVEL_GROUP)
            };
            let unknown = season_group(level, spawner)
                .and_then(|s| s.replaced.as_ref())
                .filter(|replaced| !context.known_npcs.contains(&replaced.npc));
            if let Some(replaced) = unknown {
                let reason = format!(
                    "the event's NPC {} is neither in content.npc_template nor in content.npc_server_template",
                    replaced.npc
                );
                skip(&mut seed, level, spawner, &reason);
                continue;
            }
            if let Err(reason) = add_spawner(&mut seed, level, spawner, &group, context) {
                skip(&mut seed, level, spawner, &reason);
            } else if let Some(limited) = channel_group(level, spawner) {
                set_group_times(&mut seed, level, spawner, limited);
            } else if let Some(replaced) =
                season_group(level, spawner).and_then(|s| s.replaced.as_ref())
            {
                replace_npc(&mut seed, level, spawner, replaced);
            }
        }
        for limited in &channel_groups {
            let code = group_code(&name, limited.suffix);
            let mut row = group(
                &code,
                &level.level_path,
                format!(
                    "spawners of {} on the first {} channels (seed level_spawner)",
                    level.level_path, limited.maximum_channel_number
                ),
            );
            row.maximum_channel_number = Some(limited.maximum_channel_number);
            row.provenance =
                Provenance::new(RowStatus::Guessed, format!("server: new; {}", limited.why));
            seed.groups.push(row);
            for zone_id in zones {
                seed.zone_groups.push(ZoneSpawnGroup {
                    zone_id: *zone_id,
                    spawn_group_code: code.clone(),
                    level_path: level.level_path.clone(),
                    channel_number: None,
                    provenance: Provenance::new(
                        RowStatus::Guessed,
                        format!(
                            "server: new; content.zone_map row ({zone_id}, {}) of 14f; zone_spawn_group.md",
                            level.level_path
                        ),
                    ),
                });
            }
        }
        if level_group {
            let code = group_code(&name, LEVEL_GROUP);
            seed.groups.push(group(
                &code,
                &level.level_path,
                format!("spawners of {} (seed level_spawner)", level.level_path),
            ));
            for zone_id in zones {
                seed.zone_groups.push(ZoneSpawnGroup {
                    zone_id: *zone_id,
                    spawn_group_code: code.clone(),
                    level_path: level.level_path.clone(),
                    channel_number: None,
                    provenance: Provenance::new(
                        RowStatus::Guessed,
                        format!(
                            "server: new; content.zone_map row ({zone_id}, {}) of 14f; zone_spawn_group.md",
                            level.level_path
                        ),
                    ),
                });
            }
        }
        if hour_window {
            let code = group_code(&name, HOUR_WINDOW_GROUP);
            seed.groups.push(group(
                &code,
                &level.level_path,
                format!(
                    "hour-window bosses (bossTimeSpawner_C) of {}, switched on by the hour-window event (seed level_spawner)",
                    level.level_path
                ),
            ));
            hour_window_groups.push((code, level.level_path.clone()));
        }
    }
    for time_boss in &time_bosses {
        if !seed
            .groups
            .iter()
            .any(|g| g.spawn_group_code == time_boss.group_code)
        {
            seed.groups.push(group(
                &time_boss.group_code,
                &time_boss.level_path,
                format!(
                    "time boss {} at {:02}:00 in {}, switched on by its daily event (seed level_spawner)",
                    time_boss.actor, time_boss.hour, time_boss.level_path
                ),
            ));
        }
    }
    seed.events = events::time_boss_events(&time_bosses, &hour_window_groups, context);
    let (room_events, errors) = room_events::room_events(levels, context);
    seed.events.definitions.extend(room_events.definitions);
    seed.events.schedules.extend(room_events.schedules);
    seed.events.rewards.extend(room_events.rewards);
    seed.errors.extend(errors);
    seed.dropped = dropped_list(levels);
    seed
}

/// The members no actor of the export is read for, by owner and reason, with the number of values.
fn dropped_list(levels: &[LevelSpawners]) -> Vec<String> {
    let mut by_reason: BTreeMap<(&str, &str), (BTreeSet<&str>, usize)> = BTreeMap::new();
    let spawners = levels
        .iter()
        .flat_map(|l| &l.spawners)
        .flat_map(|s| &s.dropped);
    let rooms = levels
        .iter()
        .flat_map(|l| &l.rooms)
        .flat_map(|r| &r.dropped);
    for member in spawners.chain(rooms) {
        let entry = by_reason
            .entry((member.owner.as_str(), member.reason))
            .or_default();
        entry.0.insert(member.member.as_str());
        entry.1 = entry.1.saturating_add(1);
    }
    by_reason
        .into_iter()
        .map(|((owner, reason), (members, values))| {
            let members: Vec<&str> = members.into_iter().collect();
            format!(
                "{owner}: {}: {reason} ({values} values)",
                members.join(", ")
            )
        })
        .collect()
}

fn group_code(level_name: &str, suffix: &str) -> String {
    format!("{level_name}/{suffix}")
}

fn group(code: &str, level_path: &str, description: String) -> SpawnGroup {
    SpawnGroup {
        spawn_group_code: code.to_owned(),
        level_path: level_path.to_owned(),
        description,
        channel_number: None,
        maximum_channel_number: None,
        is_enabled: true,
        provenance: Provenance::new(
            RowStatus::Guessed,
            "server: new; grouping of the seed level_spawner (spawn_group.md)",
        ),
    }
}

fn skip(seed: &mut Seed, level: &LevelSpawners, spawner: &Spawner, reason: &str) {
    seed.errors.push(format!(
        "{}: {reason}; not seeded",
        spawner.source_reference
    ));
    seed.skipped
        .insert((level.level_path.clone(), spawner.name.clone()));
}

fn skip_all(seed: &mut Seed, level: &LevelSpawners) {
    for spawner in &level.spawners {
        seed.skipped
            .insert((level.level_path.clone(), spawner.name.clone()));
    }
}

/// The point, entries and locations of one actor, or why it is skipped (nothing is added then).
fn add_spawner(
    seed: &mut Seed,
    level: &LevelSpawners,
    spawner: &Spawner,
    group_code: &str,
    context: &Context,
) -> Result<(), String> {
    let entries = entries(level, spawner, context)?;
    let slot = spawner.slot.as_ref();
    let radius = slot.map(|s| s.radius);
    if let Some(r) = radius
        && r <= 0.0
    {
        return Err(format!(
            "radius {r} is not positive (spawn_point_radius_check)"
        ));
    }
    let mut locations = Vec::with_capacity(spawner.points.len());
    for (number, point) in spawner.points.iter().enumerate() {
        if point.radius < 0.0 {
            return Err(format!(
                "boss point {} has the negative radius {}",
                point.name, point.radius
            ));
        }
        locations.push(SpawnLocation {
            level_path: level.level_path.clone(),
            slot_object_name: spawner.name.clone(),
            location_number: small(number)?,
            position_x: point.position[0],
            position_y: point.position[1],
            position_z: point.position[2],
            radius: point.radius,
            provenance: Provenance::new(
                RowStatus::Verified,
                format!(
                    "{SOURCE_FILE}: pointList[{number}] of {} = bossPoint_C {} (root location, Radius)",
                    spawner.source_reference, point.name
                ),
            ),
        });
    }
    let stands = monument_stands(level, spawner, context);
    let off = if stands { "" } else { MONUMENT_OFF };
    seed.points.push(SpawnPoint {
        level_path: level.level_path.clone(),
        slot_object_name: spawner.name.clone(),
        spawn_group_code: group_code.to_owned(),
        spawner_class: spawner.class.class_name().to_owned(),
        slot_name: slot.map(|s| s.slot_name.clone()),
        map_label: slot.and_then(|s| s.map_label.clone()),
        slot_zone_id: slot.map(|s| s.zone_id),
        position_x: spawner.position[0],
        position_y: spawner.position[1],
        position_z: spawner.position[2],
        yaw: spawner.yaw,
        radius,
        is_enabled: slot.is_none_or(|s| s.is_enabled) && stands,
        is_map_npc: slot.is_some_and(|s| s.is_map_npc),
        hide_on_world_map: slot.is_some_and(|s| s.hide_on_world_map),
        is_final_boss: slot.is_some_and(|s| s.is_final_boss),
        is_dungeon: slot.is_some_and(|s| s.is_dungeon),
        is_swamp_monster: slot.is_some_and(|s| s.is_swamp_monster),
        parameters: spawner.parameters.clone(),
        source_reference: Some(spawner.source_reference.clone()),
        provenance: Provenance::new(
            RowStatus::Verified,
            format!(
                "{SOURCE_FILE}: actor {} ({}), properties resolved by the export{off}",
                spawner.source_reference,
                spawner.class.class_name()
            ),
        ),
    });
    seed.entries.extend(entries);
    seed.locations.extend(locations);
    Ok(())
}

/// Whether `spawner` of `level` may stand: a monument or a portal stands persistently (K415 (10)) only in a level of the
/// Death Valley zone (K423 (4)), so Arden Valley's monument and the portals of Haddar and Hagard are written off. Every
/// other class is not judged here.
fn monument_stands(level: &LevelSpawners, spawner: &Spawner, context: &Context) -> bool {
    !matches!(spawner.class, SpawnerClass::Monument | SpawnerClass::Portal)
        || context
            .zone_levels
            .get(&level.level_path)
            .is_some_and(|zones| zones.contains(&PERSISTENT_MONUMENT_ZONE))
}

/// The monster of a season's event in place of the level's (K331); the times stay the level's.
fn replace_npc(seed: &mut Seed, level: &LevelSpawners, spawner: &Spawner, replaced: &Replaced) {
    for row in seed.entries.iter_mut().filter(|row| {
        row.level_path == level.level_path
            && row.slot_object_name == spawner.name
            && row.npc_id == replaced.level_npc
    }) {
        row.npc_id = replaced.npc;
        row.provenance = Provenance::new(
            RowStatus::Guessed,
            format!(
                "{SOURCE_FILE}: {}; monster: {}",
                spawner.source_reference, replaced.why
            ),
        );
    }
}

/// The official times of a channel group's entries (K302 (4)) in place of the level's.
fn set_group_times(
    seed: &mut Seed,
    level: &LevelSpawners,
    spawner: &Spawner,
    limited: &ChannelGroup,
) {
    for row in seed
        .entries
        .iter_mut()
        .filter(|row| row.level_path == level.level_path && row.slot_object_name == spawner.name)
    {
        row.respawn_time_seconds = Some(limited.respawn_seconds);
        row.maximum_respawn_time_seconds = Some(limited.respawn_seconds);
        row.disappear_time_seconds = Some(limited.disappear_seconds);
        row.provenance = Provenance::new(
            RowStatus::Guessed,
            format!(
                "{SOURCE_FILE}: {}; times: {}",
                spawner.source_reference, limited.why
            ),
        );
    }
}

fn small(number: usize) -> Result<i16, String> {
    i16::try_from(number).map_err(|_| format!("list position {number} exceeds smallint"))
}

/// The entries of one actor (`spawn_point.md` section 7 "Output per actor").
fn entries(
    level: &LevelSpawners,
    spawner: &Spawner,
    context: &Context,
) -> Result<Vec<SpawnEntry>, String> {
    let entry = |number: usize, npc_id: i32, count: i32| -> Result<SpawnEntry, String> {
        if !context.known_npcs.contains(&npc_id) {
            return Err(format!(
                "entry {number}: NPC {npc_id} is neither in content.npc_template nor in content.npc_server_template"
            ));
        }
        if count < 1 {
            return Err(format!("entry {number}: count {count} is below 1"));
        }
        Ok(SpawnEntry {
            level_path: level.level_path.clone(),
            slot_object_name: spawner.name.clone(),
            entry_number: small(number)?,
            npc_id,
            count,
            difficulty: None,
            respawn_time_seconds: None,
            maximum_respawn_time_seconds: None,
            disappear_time_seconds: None,
            announce_spawn: false,
            announce_death: false,
            provenance: Provenance::new(
                RowStatus::Verified,
                format!(
                    "{SOURCE_FILE}: {} has no IsLoadDB switch; the level value is the one the server uses",
                    spawner.source_reference
                ),
            ),
        })
    };
    match &spawner.spawns {
        Spawns::Tower {
            npc_id,
            respawn_time_seconds,
            disappear_time_seconds,
        } => {
            let mut row = entry(0, *npc_id, SINGLE_COUNT)?;
            row.respawn_time_seconds = Some(*respawn_time_seconds);
            row.maximum_respawn_time_seconds = Some(*respawn_time_seconds);
            row.disappear_time_seconds = Some(*disappear_time_seconds);
            row.provenance = Provenance::new(
                RowStatus::Guessed,
                format!(
                    "{SOURCE_FILE}: {}: the character's RespawnTime and OnDeathDisappearTime, read as a placed pawn's (K390 (3)); how the official server respawns a guard tower is not recorded, and its point (no slot, is_map_npc false) never respawns its body, as the level's ReSpawn false says (Phase 11 BATCH21-M)",
                    spawner.source_reference
                ),
            );
            Ok(vec![row])
        }
        Spawns::Pawn {
            npc_id,
            respawn_time_seconds,
            disappear_time_seconds,
        } => {
            let mut row = entry(0, *npc_id, SINGLE_COUNT)?;
            row.respawn_time_seconds = Some(*respawn_time_seconds);
            row.maximum_respawn_time_seconds = Some(*respawn_time_seconds);
            row.disappear_time_seconds = Some(*disappear_time_seconds);
            row.provenance = Provenance::new(
                RowStatus::Guessed,
                format!(
                    "{SOURCE_FILE}: {}: ActorRespawnTime, else the character's RespawnTime, and OnDeathDisappearTime; how the official server respawns a placed pawn of a world event is not recorded (K390 (3))",
                    spawner.source_reference
                ),
            );
            Ok(vec![row])
        }
        Spawns::EventRoomActor {
            npc_id,
            respawn_time_seconds,
            disappear_time_seconds,
        } => {
            let mut row = entry(0, *npc_id, SINGLE_COUNT)?;
            row.respawn_time_seconds = Some(*respawn_time_seconds);
            row.disappear_time_seconds = Some(*disappear_time_seconds);
            if let Some(official) = ROOM_ACTOR_RETURNS.iter().find(|official| {
                official.level_path == level.level_path && official.actor == spawner.name
            }) {
                row.respawn_time_seconds = Some(official.respawn_seconds);
                row.provenance = Provenance::new(
                    RowStatus::Guessed,
                    format!(
                        "{SOURCE_FILE}: {}; return: {}",
                        spawner.source_reference, official.why
                    ),
                );
            }
            Ok(vec![row])
        }
        Spawns::Slots(lists) => {
            let slot = spawner.slot.as_ref();
            let is_time_boss = slot.is_some_and(|s| s.is_time_boss);
            let is_load_db = slot.is_some_and(|s| s.is_load_db);
            let mut rows = Vec::new();
            for (list, members) in lists.iter().enumerate() {
                for (index, member) in members.iter().enumerate() {
                    let mut row = entry(rows.len(), member.npc_id, member.count)?;
                    row.difficulty = difficulty(spawner.class, list, index)?;
                    if !is_time_boss {
                        set_times(&mut row, member)?;
                    }
                    row.provenance = entry_provenance(spawner, is_load_db, is_time_boss);
                    rows.push(row);
                }
            }
            Ok(rows)
        }
    }
}

fn set_times(row: &mut SpawnEntry, member: &SlotEntry) -> Result<(), String> {
    for (name, value) in [
        ("RegTime", member.respawn_time_seconds),
        ("MaxRegTime", member.maximum_respawn_time_seconds),
        ("DisappearTime", member.disappear_time_seconds),
    ] {
        if value < 0.0 {
            return Err(format!(
                "entry {}: {name} {value} is negative",
                row.entry_number
            ));
        }
    }
    row.respawn_time_seconds = Some(member.respawn_time_seconds);
    row.maximum_respawn_time_seconds = Some(member.maximum_respawn_time_seconds);
    row.disappear_time_seconds = Some(member.disappear_time_seconds);
    Ok(())
}

/// The difficulty of an entry: the array index for dungeon slots, the list for the wave spawner.
fn difficulty(class: SpawnerClass, list: usize, index: usize) -> Result<Option<i16>, String> {
    let position = match class {
        SpawnerClass::Dungeon => index,
        SpawnerClass::Wave => list,
        _ => return Ok(None),
    };
    let value = small(position)?;
    let catalog = EnumCatalog::get()?;
    if catalog.has_value(DIFFICULTY_ENUM, i64::from(value))? {
        Ok(Some(value))
    } else {
        Err(format!(
            "difficulty {value} is not a value of {DIFFICULTY_ENUM}"
        ))
    }
}

fn entry_provenance(spawner: &Spawner, is_load_db: bool, is_time_boss: bool) -> Provenance {
    if is_time_boss {
        Provenance::new(
            RowStatus::Guessed,
            format!(
                "{SOURCE_FILE}: time boss {}: monster and count are level values the official server may replace (IsLoadDB {is_load_db}); its hour and delay are in event_schedule",
                spawner.source_reference
            ),
        )
    } else if is_load_db {
        Provenance::new(
            RowStatus::Guessed,
            format!(
                "{SOURCE_FILE}: level value of {}; IsLoadDB true: the official server may replace monster, count and times (LoadSlotDb)",
                spawner.source_reference
            ),
        )
    } else {
        Provenance::new(
            RowStatus::Verified,
            format!(
                "{SOURCE_FILE}: {}; IsLoadDB false: the server keeps the level values",
                spawner.source_reference
            ),
        )
    }
}
