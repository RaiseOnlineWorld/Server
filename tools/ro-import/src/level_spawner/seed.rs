//! The seed: the rows the level export translates to (`spawn_point.md` section 7). Pure.
//!
//! Every actor of a spawner class becomes one `spawn_point` with its entries and candidate locations.
//! Time bosses (`TimeBos`) go to a group `<level>/time_boss_<hour>` of their own and become daily
//! events (decision 3, `events.rs`); hour-window bosses go to `<level>/hour_window`; every other actor
//! to `<level>/level`, which `zone_spawn_group` attaches to every zone of the level in 14f `zone_map`.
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
/// The catalog enum of `spawn_point_entry.difficulty`.
const DIFFICULTY_ENUM: &str = "EDungeonDifficulty";
/// Count of the single entry of an event-room actor or a placed tower.
const SINGLE_COUNT: i32 = 1;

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
            } else {
                level_group = true;
                group_code(&name, LEVEL_GROUP)
            };
            if let Err(reason) = add_spawner(&mut seed, level, spawner, &group, context) {
                skip(&mut seed, level, spawner, &reason);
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
        is_enabled: slot.is_none_or(|s| s.is_enabled),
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
                "{SOURCE_FILE}: actor {} ({}), properties resolved by the export",
                spawner.source_reference,
                spawner.class.class_name()
            ),
        ),
    });
    seed.entries.extend(entries);
    seed.locations.extend(locations);
    Ok(())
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
        Spawns::Tower { npc_id } => Ok(vec![entry(0, *npc_id, SINGLE_COUNT)?]),
        Spawns::EventRoomActor {
            npc_id,
            respawn_time_seconds,
            disappear_time_seconds,
        } => {
            let mut row = entry(0, *npc_id, SINGLE_COUNT)?;
            row.respawn_time_seconds = Some(*respawn_time_seconds);
            row.disappear_time_seconds = Some(*disappear_time_seconds);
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
