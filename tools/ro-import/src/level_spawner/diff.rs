//! Comparing the seed with the tables, and deciding what the seed writes. Pure.
//!
//! Every seed row is, by its key: **same** (the copied columns equal the table's row), **different**
//! (they do not), **new** (the table lacks it and its owner — the point of an entry or location, the
//! group of a zone link, the event of a schedule or link — is new too, or it is its own owner), or
//! **missing** (the table lacks it but its owner exists: the operator may have removed it). A table row
//! that is not in the seed is **extra**: an operator addition, kept; a point with a
//! `source_reference` that the export no longer has is listed as **removed** (the client dropped the
//! actor). Only new rows are written: the seed never changes or deletes a row (`spawn_point.md`
//! section 7, "never overwrites").
//!
//! Events are known by `code`, because the operator may replace a provisional event number by the
//! official one: the rows of an existing event are compared and written under its number in the
//! table. A new event whose number another event already has is blocked with its rows.

use std::collections::{BTreeMap, BTreeSet};

use super::rows::{
    EventDefinition, EventReward, EventSchedule, EventSpawn, SpawnEntry, SpawnGroup, SpawnLocation,
    SpawnPoint, ZoneSpawnGroup,
};
use super::seed::Seed;
use super::seed_row::SeedRow;

/// A row whose copied columns differ from the seed.
#[derive(Debug, Clone, PartialEq)]
pub struct Changed<R> {
    pub existing: R,
    pub seed: R,
}

impl<R: SeedRow> Changed<R> {
    /// `column: table X, seed Y` for every copied column that differs.
    pub fn differences(&self) -> Vec<String> {
        self.existing
            .copied()
            .into_iter()
            .zip(self.seed.copied())
            .filter(|((_, table), (_, seed))| table != seed)
            .map(|((name, table), (_, seed))| format!("{name}: table {table}, seed {seed}"))
            .collect()
    }
}

/// The comparison of one table. `new` is what the seed writes.
#[derive(Debug, Clone, PartialEq)]
pub struct TableDiff<R> {
    pub same: usize,
    pub new: Vec<R>,
    pub missing: Vec<R>,
    pub different: Vec<Changed<R>>,
    pub extra: Vec<R>,
}

impl<R> Default for TableDiff<R> {
    fn default() -> Self {
        Self {
            same: 0,
            new: Vec::new(),
            missing: Vec::new(),
            different: Vec::new(),
            extra: Vec::new(),
        }
    }
}

/// Compares the seed rows of one table with its rows. `owner_is_new` says whether the owner of a seed
/// row has no row yet.
pub fn diff<R: SeedRow>(
    seed: &[R],
    existing: &[R],
    owner_is_new: impl Fn(&R) -> bool,
) -> TableDiff<R> {
    let mut by_key: BTreeMap<R::Key, &R> = existing.iter().map(|r| (r.key(), r)).collect();
    let mut result = TableDiff::default();
    for row in seed {
        match by_key.remove(&row.key()) {
            Some(current) if current.copied() == row.copied() => result.same += 1,
            Some(current) => result.different.push(Changed {
                existing: current.clone(),
                seed: row.clone(),
            }),
            None if owner_is_new(row) => result.new.push(row.clone()),
            None => result.missing.push(row.clone()),
        }
    }
    result.extra = by_key.into_values().cloned().collect();
    result
}

/// The rows of the seed tables, as read from the database.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tables {
    pub groups: Vec<SpawnGroup>,
    pub points: Vec<SpawnPoint>,
    pub entries: Vec<SpawnEntry>,
    pub locations: Vec<SpawnLocation>,
    pub zone_groups: Vec<ZoneSpawnGroup>,
    pub events: Vec<EventDefinition>,
    pub schedules: Vec<EventSchedule>,
    pub spawns: Vec<EventSpawn>,
    pub rewards: Vec<EventReward>,
}

/// What the seed does to each table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub groups: TableDiff<SpawnGroup>,
    pub points: TableDiff<SpawnPoint>,
    pub entries: TableDiff<SpawnEntry>,
    pub locations: TableDiff<SpawnLocation>,
    pub zone_groups: TableDiff<ZoneSpawnGroup>,
    pub events: TableDiff<EventDefinition>,
    pub schedules: TableDiff<EventSchedule>,
    pub spawns: TableDiff<EventSpawn>,
    pub rewards: TableDiff<EventReward>,
    /// `<what>: <reason>`: rows not written (seed errors and conflicts that block a write).
    pub blocked: Vec<String>,
    /// Points whose actor the export no longer has (`source_reference`), kept.
    pub removed: Vec<String>,
    /// The members of the export the seed does not read, with reasons (from the seed).
    pub dropped: Vec<String>,
}

/// Compares the seed with the tables.
pub fn plan(seed: &Seed, tables: &Tables) -> Plan {
    let mut plan = Plan {
        blocked: seed.errors.clone(),
        dropped: seed.dropped.clone(),
        ..Plan::default()
    };
    plan.groups = diff(&seed.groups, &tables.groups, |_| true);
    // a group code the operator uses in another level cannot take this level's points
    let mut unusable_groups = BTreeSet::new();
    for changed in &plan.groups.different {
        if changed.existing.level_path != changed.seed.level_path {
            unusable_groups.insert(changed.seed.spawn_group_code.clone());
        }
    }
    let mut points = diff(&seed.points, &tables.points, |_| true);
    let mut blocked_points = BTreeSet::new();
    points.new.retain(|p| {
        let usable = !unusable_groups.contains(&p.spawn_group_code);
        if !usable {
            plan.blocked.push(format!(
                "{}: its group {} belongs to another level in the table",
                p.describe_key(),
                p.spawn_group_code
            ));
            blocked_points.insert(p.key());
        }
        usable
    });
    points.extra.retain(|p| !seed.skipped.contains(&p.key()));
    plan.removed = points
        .extra
        .iter()
        .filter_map(|p| {
            p.source_reference.as_ref().map(|reference| {
                format!(
                    "{}: actor {reference} is not in the level export any more; the row is kept",
                    p.describe_key()
                )
            })
        })
        .collect();
    let new_points: BTreeSet<(String, String)> = points.new.iter().map(SeedRow::key).collect();
    plan.points = points;
    let point_is_new = |level: &str, name: &str| -> bool {
        new_points.contains(&(level.to_owned(), name.to_owned()))
    };
    let not_blocked = |level: &str, name: &str| -> bool {
        !blocked_points.contains(&(level.to_owned(), name.to_owned()))
    };
    let mut entries = diff(&seed.entries, &tables.entries, |e| {
        point_is_new(&e.level_path, &e.slot_object_name)
    });
    entries
        .new
        .retain(|e| not_blocked(&e.level_path, &e.slot_object_name));
    entries.extra.retain(|e| {
        !seed
            .skipped
            .contains(&(e.level_path.clone(), e.slot_object_name.clone()))
    });
    plan.entries = entries;
    let mut locations = diff(&seed.locations, &tables.locations, |l| {
        point_is_new(&l.level_path, &l.slot_object_name)
    });
    locations
        .new
        .retain(|l| not_blocked(&l.level_path, &l.slot_object_name));
    locations.extra.retain(|l| {
        !seed
            .skipped
            .contains(&(l.level_path.clone(), l.slot_object_name.clone()))
    });
    plan.locations = locations;
    let new_groups: BTreeSet<String> = plan.groups.new.iter().map(SeedRow::key).collect();
    let mut zone_groups = diff(&seed.zone_groups, &tables.zone_groups, |z| {
        new_groups.contains(&z.spawn_group_code)
    });
    zone_groups
        .new
        .retain(|z| !unusable_groups.contains(&z.spawn_group_code));
    plan.zone_groups = zone_groups;
    plan_events(&mut plan, seed, tables, &unusable_groups);
    plan
}

/// The events, their schedules and spawn links (see the module documentation).
fn plan_events(plan: &mut Plan, seed: &Seed, tables: &Tables, unusable_groups: &BTreeSet<String>) {
    let events = diff(&seed.events.definitions, &tables.events, |_| true);
    // the number in the table of every seed event that exists, by the seed's number
    let mut numbers: BTreeMap<i32, i32> = BTreeMap::new();
    for existing in &tables.events {
        if let Some(own) = seed
            .events
            .definitions
            .iter()
            .find(|d| d.code == existing.code)
        {
            numbers.insert(own.event_id, existing.event_id);
        }
    }
    let taken: BTreeMap<i32, &str> = tables
        .events
        .iter()
        .map(|e| (e.event_id, e.code.as_str()))
        .collect();
    let mut blocked_events = BTreeSet::new();
    let mut events = events;
    events.new.retain(|e| match taken.get(&e.event_id) {
        Some(other) => {
            plan.blocked.push(format!(
                "{}: its number is taken by event {other} in the table; the event and its schedules and links are not written",
                e.describe_key()
            ));
            blocked_events.insert(e.event_id);
            false
        }
        None => true,
    });
    let new_events: BTreeSet<i32> = events.new.iter().map(|e| e.event_id).collect();
    let renumber = |id: i32| numbers.get(&id).copied().unwrap_or(id);
    let schedules: Vec<EventSchedule> = seed
        .events
        .schedules
        .iter()
        .filter(|s| !blocked_events.contains(&s.event_id))
        .map(|s| EventSchedule {
            event_id: renumber(s.event_id),
            ..s.clone()
        })
        .collect();
    let spawns: Vec<EventSpawn> = seed
        .events
        .spawns
        .iter()
        .filter(|s| !blocked_events.contains(&s.event_id))
        .map(|s| EventSpawn {
            event_id: renumber(s.event_id),
            ..s.clone()
        })
        .collect();
    let own_numbers: BTreeSet<i32> = seed
        .events
        .definitions
        .iter()
        .map(|d| renumber(d.event_id))
        .collect();
    let mut schedule_diff = diff(&schedules, &tables.schedules, |s| {
        new_events.contains(&s.event_id)
    });
    schedule_diff
        .extra
        .retain(|s| own_numbers.contains(&s.event_id));
    let mut spawn_diff = diff(&spawns, &tables.spawns, |s| {
        new_events.contains(&s.event_id)
    });
    spawn_diff.new.retain(|s| {
        let usable = !unusable_groups.contains(&s.spawn_group_code);
        if !usable {
            plan.blocked.push(format!(
                "{}: the group belongs to another level in the table",
                s.describe_key()
            ));
        }
        usable
    });
    spawn_diff
        .extra
        .retain(|s| own_numbers.contains(&s.event_id));
    let rewards: Vec<EventReward> = seed
        .events
        .rewards
        .iter()
        .filter(|r| !blocked_events.contains(&r.event_id))
        .map(|r| EventReward {
            event_id: renumber(r.event_id),
            ..r.clone()
        })
        .collect();
    // The hunting race is a migration's event (content/0544), so it is never new here; its prizes are written
    // while it has none, as on a new database whose items came after the migration.
    let race_has_prizes = tables
        .rewards
        .iter()
        .any(|r| r.event_id == super::room_events::HUNTING_RACE_EVENT);
    let mut reward_diff = diff(&rewards, &tables.rewards, |r| {
        new_events.contains(&r.event_id)
            || (r.event_id == super::room_events::HUNTING_RACE_EVENT && !race_has_prizes)
    });
    reward_diff
        .extra
        .retain(|r| own_numbers.contains(&r.event_id));
    events.extra.clear();
    plan.events = events;
    plan.schedules = schedule_diff;
    plan.spawns = spawn_diff;
    plan.rewards = reward_diff;
}
