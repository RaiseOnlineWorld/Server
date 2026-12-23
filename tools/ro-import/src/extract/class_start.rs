//! Extractor `class_start` (group 14a): one row per race the creation screen offers, with the start
//! values of a new character (`docs/data/tables/class_start.md` section 1d).
//!
//! Race, nation and class family come from the DataTable the creation screen builds its buttons from,
//! the start point from the nation's start actor in the start level. The level-1 stats, their status
//! and the start zone are parameters of the mapping, because no client file holds them (decision 4).
//! The stored class follows from nation and class family (decision 3). Maximum health and mana are
//! computed with the formulas of section 1c from the COEFFICIENT factors of the class. The captured
//! level-1 values are compared with the mapping by `tests/group_14a/extractor.rs`: they are what the
//! official server once sent and do not come from a client build.

use std::collections::{BTreeMap, BTreeSet};

use super::catalog_enum::enum_scalar;
use super::level_actor::{Actor, Level, START_POINT, drop_traces};
use super::{ExtractContext, Extractor, Node, ParamSpec, Place};
use crate::error::ImportError;
use crate::mapping::Param;
use crate::value::Scalar;

/// The registered extractor.
pub(super) const EXTRACTOR: Extractor = Extractor {
    name: "class_start",
    params: PARAMS,
    run,
};

const DATA_TABLES: &str = "data/database/pak_mmo_datatables.jsonl";
const LEVEL_ACTORS: &str = "data/levels/level-actors.jsonl";
const COEFFICIENT: &str = "dump_ram_COEFFICIENT.jsonl";

/// The DataTable with one row per race the creation screen offers.
const RACE_TABLE: &str =
    "RiseOnline/Content/MMO/DataTables/Character/DT_CharacterGenderDefineGroupDB.uasset";
/// The level a new character starts in.
const START_LEVEL_PACKAGE: &str = "RiseOnline/Content/Maps/Dorion/L_Dorion.umap";

/// A class family: its value of the catalog enum `CharacterClass` (`catalog/enums/rise/character.toml`,
/// the `classid` of the creation request) and the prefix of its parameters.
struct Family {
    character_class: i64,
    prefix: &'static str,
}

const FAMILIES: [Family; 4] = [
    Family {
        character_class: 0,
        prefix: "warrior",
    },
    Family {
        character_class: 1,
        prefix: "rogue",
    },
    Family {
        character_class: 2,
        prefix: "mage",
    },
    Family {
        character_class: 3,
        prefix: "priest",
    },
];

/// The five base stats: the parameter suffix, also the output field.
const STATS: [&str; 5] = [
    "strength",
    "stamina",
    "dexterity",
    "intelligence",
    "charisma",
];
const STAMINA: usize = 1;
const INTELLIGENCE: usize = 3;

/// The values a status parameter may have (`_format.md` section 7).
const STATUSES: [&str; 3] = ["verified", "observed", "guessed"];

const fn required(name: &'static str) -> ParamSpec {
    ParamSpec {
        name,
        required: true,
    }
}

/// The start zone, the stat total, `stat_points` and, per family, five stats and two statuses: all 31
/// are required.
const PARAMS: &[ParamSpec] = &[
    required("start_zone"),
    required("stat_total"),
    required("stat_points"),
    required("warrior_strength"),
    required("warrior_stamina"),
    required("warrior_dexterity"),
    required("warrior_intelligence"),
    required("warrior_charisma"),
    required("warrior_stat_status"),
    required("warrior_vital_status"),
    required("rogue_strength"),
    required("rogue_stamina"),
    required("rogue_dexterity"),
    required("rogue_intelligence"),
    required("rogue_charisma"),
    required("rogue_stat_status"),
    required("rogue_vital_status"),
    required("mage_strength"),
    required("mage_stamina"),
    required("mage_dexterity"),
    required("mage_intelligence"),
    required("mage_charisma"),
    required("mage_stat_status"),
    required("mage_vital_status"),
    required("priest_strength"),
    required("priest_stamina"),
    required("priest_dexterity"),
    required("priest_intelligence"),
    required("priest_charisma"),
    required("priest_stat_status"),
    required("priest_vital_status"),
];

// --- the formulas of class_start.md 1c ----------------------------------------------------------------

/// The level of a new character.
const START_LEVEL: i32 = 1;
/// max HP = trunc(health_factor·L²·STA + 0.1·L·STA + floor(STA/5) + 20)
const HEALTH_PER_LEVEL_AND_STAMINA: f64 = 0.1;
const HEALTH_BASE: f64 = 20.0;
/// The divisor of the `floor(STA/5)` and `floor(t/5)` terms.
const STAT_STEP: i32 = 5;
/// mana from intelligence: t = INT + 30; trunc(intelligence_mana_factor·L²·t + 0.2·L·t + floor(t/5) + 20)
const INTELLIGENCE_MANA_OFFSET: i32 = 30;
const MANA_PER_LEVEL_AND_INTELLIGENCE: f64 = 0.2;
const INTELLIGENCE_MANA_BASE: f64 = 20.0;
/// mana from stamina: trunc(stamina_mana_factor·L²·STA + 0.1·L·STA + floor(STA/5))
const MANA_PER_LEVEL_AND_STAMINA: f64 = 0.1;

/// The COEFFICIENT factors the formulas use. Exactly one of the two mana factors is non-zero.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Factors {
    /// `Hp` (`content.class_coefficient.health_factor`)
    pub health: f64,
    /// `Mp` (`intelligence_mana_factor`)
    pub intelligence_mana: f64,
    /// `Sp` (`stamina_mana_factor`)
    pub stamina_mana: f64,
}

/// Maximum HP without item HP; `stamina` includes item stamina. `None` outside the `i32` range.
pub(crate) fn maximum_health(factors: &Factors, level: i32, stamina: i32) -> Option<i64> {
    let l = f64::from(level);
    let sta = f64::from(stamina);
    truncate(
        factors.health * l * l * sta
            + HEALTH_PER_LEVEL_AND_STAMINA * l * sta
            + f64::from(stamina.div_euclid(STAT_STEP))
            + HEALTH_BASE,
    )
}

/// Maximum MP or SP without item MP; the stats include item bonuses. A class with an intelligence
/// factor uses the MP formula, any other the SP formula. `None` outside the `i32` range.
pub(crate) fn maximum_mana(
    factors: &Factors,
    level: i32,
    stamina: i32,
    intelligence: i32,
) -> Option<i64> {
    let l = f64::from(level);
    if factors.intelligence_mana != 0.0 {
        let t = intelligence.checked_add(INTELLIGENCE_MANA_OFFSET)?;
        let tf = f64::from(t);
        return truncate(
            factors.intelligence_mana * l * l * tf
                + MANA_PER_LEVEL_AND_INTELLIGENCE * l * tf
                + f64::from(t.div_euclid(STAT_STEP))
                + INTELLIGENCE_MANA_BASE,
        );
    }
    let sta = f64::from(stamina);
    truncate(
        factors.stamina_mana * l * l * sta
            + MANA_PER_LEVEL_AND_STAMINA * l * sta
            + f64::from(stamina.div_euclid(STAT_STEP)),
    )
}

/// Towards zero, as the formulas say.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the value is finite and inside the i32 range, checked first"
)]
fn truncate(value: f64) -> Option<i64> {
    let whole = value.trunc();
    (whole.is_finite() && whole.abs() <= f64::from(i32::MAX)).then_some(whole as i64)
}

// --- dropped input ----------------------------------------------------------------------------------------

const OTHER_TABLE: &str = "another DataTable of the file; whole record, not parsed";
const OTHER_LEVEL: &str = "another level or class defaults; whole record, not parsed";
const LOADER_INFORMATION: &str = "loader information of the DataTable";
const FOLLOWS_FROM_RACE: &str = "follows from race";
const OTHER_START_POINT: &str = "start point of another zone; content.map_start_point";
const START_POINT_REST: &str = "read by content.map_start_point";

/// COEFFICIENT keys the formulas do not use.
const COEFFICIENT_DROPPED: [&str; 12] = [
    "ShortSword",
    "Sword",
    "Axe",
    "Club",
    "Spear",
    "Pole",
    "Staff",
    "Bow",
    "Jamadar",
    "Ac",
    "Hitrate",
    "Evasionrate",
];
const IN_CLASS_COEFFICIENT: &str = "content.class_coefficient";
const CLASS_NOT_OFFERED: &str =
    "a class the creation screen does not offer; the row is in content.class_coefficient";

// --- reading ------------------------------------------------------------------------------------------------

/// An integer scalar.
fn integer(node: &Node) -> Result<i64, ImportError> {
    integer_of(node, &node.scalar()?)
}

/// A number scalar as `f64`.
fn number(node: &Node) -> Result<f64, ImportError> {
    match node.scalar()? {
        Scalar::Number(text) => text
            .parse()
            .map_err(|_| node.error(format!("{text} is not a number"))),
        other => Err(node.error(format!("expected a number, found {other:?}"))),
    }
}

/// The parameter values of one family.
struct Start {
    stats: [i32; 5],
    stat_status: String,
    vital_status: String,
}

fn integer_param(ctx: &ExtractContext<'_>, name: &str) -> Result<i32, ImportError> {
    match ctx.param(name) {
        Some(Param::Integer(value)) => i32::try_from(*value)
            .map_err(|_| ctx.fail(format!("parameter `{name}` is out of range"))),
        _ => Err(ctx.fail(format!("parameter `{name}` must be an integer"))),
    }
}

fn status_param(ctx: &ExtractContext<'_>, name: &str) -> Result<String, ImportError> {
    let status = ctx.text_param(name)?;
    if !STATUSES.contains(&status.as_str()) {
        return Err(ctx.fail(format!(
            "parameter `{name}` is `{status}`, not one of {STATUSES:?}"
        )));
    }
    Ok(status)
}

fn family_params(ctx: &ExtractContext<'_>, family: &Family) -> Result<Start, ImportError> {
    let mut stats = [0; 5];
    for (value, suffix) in stats.iter_mut().zip(STATS) {
        *value = integer_param(ctx, &format!("{}_{suffix}", family.prefix))?;
    }
    Ok(Start {
        stats,
        stat_status: status_param(ctx, &format!("{}_stat_status", family.prefix))?,
        vital_status: status_param(ctx, &format!("{}_vital_status", family.prefix))?,
    })
}

/// One race the creation screen offers.
struct Combo {
    place: Place,
    race: i64,
    nation: i64,
    character_class: i64,
    class: i64,
}

/// The stored class (`EPlayerClass`) of a new character: 106 warrior, 108 rogue, 110 mage, 112 priest
/// of nation 1, and 100 more per nation (class_start.md decision 3, guessed).
fn stored_class(nation: i64, character_class: i64) -> Option<i64> {
    let base = nation.checked_mul(100)?.checked_add(6)?;
    base.checked_add(character_class.checked_mul(2)?)
}

/// Whether a line of a file whose records begin with their path is the record of `path`.
fn is_record_of(line: &[u8], path: &str) -> bool {
    line.starts_with(format!("{{\"path\":\"{path}\",").as_bytes())
}

/// The rows of [`RACE_TABLE`], by race.
fn combos(ctx: &mut ExtractContext<'_>) -> Result<Vec<Combo>, ImportError> {
    ctx.drop_path("exports[*].Rows.*.gender", FOLLOWS_FROM_RACE);
    let mut combos = Vec::new();
    let mut records = 0;
    let wanted = |line: &[u8]| is_record_of(line, RACE_TABLE);
    ctx.for_each_wanted_line(DATA_TABLES, &wanted, OTHER_TABLE, &mut |_, record| {
        records += 1;
        record.field("path")?.scalar()?;
        let exports = record.field("exports")?;
        let [table] = exports.items()? else {
            return Err(exports.error("a DataTable record must have exactly one export"));
        };
        for (key, value) in table.entries()? {
            if key != "Rows" {
                value.drop_with(LOADER_INFORMATION);
            }
        }
        for (_, row) in table.field("Rows")?.entries()? {
            let value = |key: &str, name: &str| -> Result<i64, ImportError> {
                let node = row.field(key)?;
                integer_of(node, &enum_scalar(node, name)?)
            };
            let nation = value("Nation", "Nation")?;
            let character_class = value("Class", "CharacterClass")?;
            combos.push(Combo {
                place: row.place(),
                race: value("Race", "ClassRace")?,
                nation,
                character_class,
                class: stored_class(nation, character_class)
                    .ok_or_else(|| row.error("the stored class is out of range"))?,
            });
        }
        Ok(())
    })?;
    if records != 1 || combos.is_empty() {
        return Err(ctx.fail(format!(
            "{DATA_TABLES} must have one record of {RACE_TABLE} with rows, found {records} records and {} rows",
            combos.len()
        )));
    }
    combos.sort_by_key(|c| c.race);
    let twice = combos.windows(2).find_map(|pair| match pair {
        [a, b] if a.race == b.race => Some(a.race),
        _ => None,
    });
    if let Some(race) = twice {
        return Err(ctx.fail(format!("race {race} has two rows in {RACE_TABLE}")));
    }
    Ok(combos)
}

/// The output fields of a start location, with the numbers as the export wrote them.
type Location = [(&'static str, Scalar); 6];

/// The start location of every nation: its start actor in the start level whose `LevelNumber` is the
/// start zone. The other start actors of that level belong to other zones that load it.
fn start_locations(
    ctx: &mut ExtractContext<'_>,
    start_zone: i64,
) -> Result<BTreeMap<i64, Location>, ImportError> {
    drop_traces(ctx);
    let mut locations = BTreeMap::new();
    let wanted = |line: &[u8]| is_record_of(line, START_LEVEL_PACKAGE);
    ctx.for_each_wanted_line(LEVEL_ACTORS, &wanted, OTHER_LEVEL, &mut |ctx, line| {
        let level = Level::read(line, START_POINT)?;
        for export in level.actors(START_POINT) {
            let mut actor = Actor::new(&level, export);
            let zone = actor.scalar("LevelNumber")?;
            if zone != Scalar::integer(start_zone) {
                actor.finish_all(OTHER_START_POINT);
                continue;
            }
            let nation_node = actor.required(export, "TownNation")?;
            let nation = integer_of(nation_node, &enum_scalar(nation_node, "Nation")?)?;
            let transform = actor.transform()?;
            let part = |name: &str| {
                let found = transform.iter().find(|(key, _)| *key == name);
                found
                    .map(|(_, value)| value.clone())
                    .ok_or_else(|| ImportError::Internal(format!("no `{name}` in a transform")))
            };
            let location = [
                ("zone", zone),
                ("x", part("Location.X")?),
                ("y", part("Location.Y")?),
                ("z", part("Location.Z")?),
                ("yaw", part("Rotation.Yaw")?),
                ("randomRadius", actor.scalar("RandomRadius")?),
            ];
            actor.finish_all(START_POINT_REST);
            if locations.insert(nation, location).is_some() {
                return Err(ctx.fail(format!("nation {nation} has two start locations")));
            }
        }
        Ok(())
    })?;
    Ok(locations)
}

/// The integer in a scalar that was read from `node`.
fn integer_of(node: &Node, scalar: &Scalar) -> Result<i64, ImportError> {
    match scalar {
        Scalar::Number(text) => text
            .parse()
            .map_err(|_| node.error(format!("{text} is not an integer"))),
        other => Err(node.error(format!("expected an integer, found {other:?}"))),
    }
}

/// The COEFFICIENT factors of the given classes; the rows of other classes are dropped.
fn factors(
    ctx: &mut ExtractContext<'_>,
    classes: &BTreeSet<i64>,
) -> Result<BTreeMap<i64, Factors>, ImportError> {
    let mut factors = BTreeMap::new();
    ctx.for_each_line(COEFFICIENT, &mut |_, row| {
        let class = integer(row.field("sClassNum")?)?;
        if !classes.contains(&class) {
            row.drop_with(CLASS_NOT_OFFERED);
            return Ok(());
        }
        for key in COEFFICIENT_DROPPED {
            row.field(key)?.drop_with(IN_CLASS_COEFFICIENT);
        }
        let found = Factors {
            health: number(row.field("Hp")?)?,
            intelligence_mana: number(row.field("Mp")?)?,
            stamina_mana: number(row.field("Sp")?)?,
        };
        if (found.intelligence_mana == 0.0) == (found.stamina_mana == 0.0) {
            return Err(row.error(format!(
                "class {class}: exactly one of Mp and Sp must be non-zero"
            )));
        }
        if factors.insert(class, found).is_some() {
            return Err(row.error(format!("class {class} has a second COEFFICIENT row")));
        }
        Ok(())
    })?;
    Ok(factors)
}

fn run(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    let start_zone = integer_param(ctx, "start_zone")?;
    let stat_total = integer_param(ctx, "stat_total")?;
    let stat_points = integer_param(ctx, "stat_points")?;
    let mut starts = Vec::new();
    for family in &FAMILIES {
        let start = family_params(ctx, family)?;
        let total = start
            .stats
            .iter()
            .chain([&stat_points])
            .try_fold(0_i32, |sum, v| sum.checked_add(*v));
        if total != Some(stat_total) {
            return Err(ctx.fail(format!(
                "{}: stats and stat points add up to {total:?}, stat_total is {stat_total}",
                family.prefix
            )));
        }
        starts.push(start);
    }

    let combos = combos(ctx)?;
    let locations = start_locations(ctx, i64::from(start_zone))?;
    let classes: BTreeSet<i64> = combos.iter().map(|c| c.class).collect();
    let factors = factors(ctx, &classes)?;

    for combo in combos {
        let Some((_, start)) = FAMILIES
            .iter()
            .zip(&starts)
            .find(|(f, _)| f.character_class == combo.character_class)
        else {
            return Err(ctx.fail(format!(
                "race {}: classid {} is no class family",
                combo.race, combo.character_class
            )));
        };
        let class = combo.class;
        let Some(class_factors) = factors.get(&class) else {
            return Err(ctx.fail(format!("class {class} has no COEFFICIENT row")));
        };
        let Some(location) = locations.get(&combo.nation) else {
            return Err(ctx.fail(format!("nation {} has no start location", combo.nation)));
        };
        let stamina = start.stats[STAMINA];
        let intelligence = start.stats[INTELLIGENCE];
        let (Some(health), Some(mana)) = (
            maximum_health(class_factors, START_LEVEL, stamina),
            maximum_mana(class_factors, START_LEVEL, stamina, intelligence),
        ) else {
            return Err(ctx.fail(format!(
                "class {class}: maximum health or mana out of range"
            )));
        };

        let mut fields = vec![
            ("race", Scalar::integer(combo.race)),
            ("nation", Scalar::integer(combo.nation)),
            ("character_class", Scalar::integer(combo.character_class)),
            ("class", Scalar::integer(class)),
        ];
        for (value, suffix) in start.stats.iter().zip(STATS) {
            fields.push((suffix, Scalar::integer(i64::from(*value))));
        }
        fields.extend([
            ("stat_points", Scalar::integer(i64::from(stat_points))),
            ("stat_status", Scalar::Text(start.stat_status.clone())),
            ("maximum_health", Scalar::integer(health)),
            ("maximum_mana", Scalar::integer(mana)),
            ("vital_status", Scalar::Text(start.vital_status.clone())),
        ]);
        fields.extend(location.iter().cloned());
        ctx.emit(combo.place, fields)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "class_start_tests.rs"]
mod tests;
