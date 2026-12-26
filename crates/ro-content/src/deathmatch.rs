//! The prepared characters of Deathmatch and Snowball War (`content.deathmatch_character_data`, Rise
//! `DeathMatchCharacterData`; Phase 7 Task 17): level, points, equipment, inventory and skill bar, by set,
//! job and level.
//!
//! **The set** is the number the zone announces (`death_match_preset_event_id` of the zone information);
//! the client offers the rows of that set only. The data holds four: 1 with level 85, 2 with level 65, 3 for
//! the snowballs, and 0 with six priests no captured zone names.
//!
//! **The items** are written as the client's own documents. Their serials are not read: the same ones stand
//! in many rows, so whoever makes a character of a row draws new ones.
//!
//! **The skill bar** comes in two forms, both for 8 bars of 10 slots. 45 rows hold the client's records
//! (`SKILLSHOTCUT`, RE 7-13) as a hex text: bar `u8`, slot `u8`, two bytes nobody reads, skill `i32`, little
//! endian. Three rows hold a JSON list of the same three values.

use std::collections::{BTreeMap, BTreeSet};

use ro_db::{SKILL_POINT_COLUMNS, SKILLBAR_BARS, SKILLBAR_SLOTS};
use ro_protocol::enums::{CharacterClass, ERuinType};
use ro_util::ItemId;
use serde::Deserialize;

use crate::magic::MagicId;
use crate::{ContentError, InvalidValue, ItemTable};

const TABLE: &str = "deathmatch_character_data";
/// Bytes of one record of a hex skill bar.
const BAR_RECORD_BYTES: usize = 8;
/// `job_id / 1000` is the class.
const JOBS_PER_CLASS: i32 = 1000;

/// A `content.deathmatch_character_data` row as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeathmatchRow {
    /// `deathmatch_preset_id`.
    pub set: i32,
    /// `job_id`.
    pub job: i32,
    /// `preset_name`.
    pub name: String,
    /// `level`.
    pub level: i32,
    /// `awake_level`.
    pub awake_level: i32,
    /// `skill_point_0` … `skill_point_10`.
    pub skill_points: [i32; SKILL_POINT_COLUMNS],
    /// `strength`.
    pub strength: i32,
    /// `stamina`.
    pub stamina: i32,
    /// `dexterity`.
    pub dexterity: i32,
    /// `intelligence`.
    pub intelligence: i32,
    /// `charisma`.
    pub charisma: i32,
    /// `skill_bar_data`.
    pub skill_bar: String,
    /// `inventory_slots`.
    pub inventory: String,
    /// `equipment_slots`.
    pub equipment: String,
    /// `bag_slots`: empty in every row.
    pub bags: String,
}

/// One rune socket of a prepared item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreparedRune {
    /// `isSlotEmpty`.
    pub is_empty: bool,
    /// `isSlotOpen`.
    pub is_open: bool,
    /// `slotType`.
    pub kind: ERuinType,
    /// `slotValue`.
    pub value: i32,
}

/// One item of a prepared character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreparedItem {
    /// Its slot in the inventory or the equipment.
    pub slot: u16,
    /// The item.
    pub item: ItemId,
    /// Pieces, at least 1.
    pub amount: u32,
    /// `duration`.
    pub duration: i32,
    /// The four sockets.
    pub runes: [PreparedRune; 4],
}

/// A filled place of a skill bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PreparedShortcut {
    /// The bar, 0 to 7.
    pub bar: u8,
    /// The slot, 0 to 9.
    pub slot: u8,
    /// The skill.
    pub skill: MagicId,
}

/// A prepared character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedCharacter {
    /// The set it is offered with.
    pub set: i32,
    /// `job_id`.
    pub job: i32,
    /// Its name in the client's list.
    pub name: String,
    /// Its class: the thousands of the job.
    pub class: CharacterClass,
    /// Its level.
    pub level: u8,
    /// Its awake level.
    pub awake_level: i32,
    /// The free skill points (0) and the ten pages.
    pub skill_points: [i32; SKILL_POINT_COLUMNS],
    /// Strength.
    pub strength: i32,
    /// Stamina.
    pub stamina: i32,
    /// Dexterity.
    pub dexterity: i32,
    /// Intelligence.
    pub intelligence: i32,
    /// Charisma.
    pub charisma: i32,
    /// The filled places of the skill bar, by bar and slot. **Most rows hold skills of another class**
    /// (`docs/data/tables/deathmatch_character_data.md` section 4): the reader keeps them, and whoever
    /// builds the character drops them.
    pub skill_bar: Vec<PreparedShortcut>,
    /// The inventory, in the order of the row.
    pub inventory: Vec<PreparedItem>,
    /// The equipment, in the order of the row.
    pub equipment: Vec<PreparedItem>,
}

/// Why a row is no prepared character.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
enum Problem {
    #[error("the job names no class")]
    Job,
    #[error("the level is out of range")]
    Level,
    #[error("no hex text and no list: {0}")]
    BarForm(String),
    #[error("bar {bar} slot {slot} does not exist or is filled twice")]
    BarPlace { bar: i64, slot: i64 },
    #[error("skill {0} is no skill number")]
    Skill(i32),
    #[error("no item document: {0}")]
    ItemForm(String),
    #[error("slot {0} is out of range or is filled twice")]
    ItemPlace(i32),
    #[error("item {0} is not a content.item row")]
    Item(i32),
    #[error("item {0} has no pieces")]
    Amount(i32),
    #[error("item {0} is rented, expires or has a flag")]
    ItemState(i32),
    #[error("unknown rune type {0}")]
    Rune(String),
    #[error("bag items are not read")]
    Bags,
}

/// The prepared characters.
#[derive(Debug, Clone, Default)]
pub struct DeathmatchTable {
    characters: BTreeMap<(i32, i32, u8), PreparedCharacter>,
}

impl DeathmatchTable {
    /// Reads `rows`.
    ///
    /// # Errors
    /// [`ContentError::InvalidValue`] names the row, the column and the problem: a character a player could
    /// choose and not play must not get through.
    pub fn new(rows: Vec<DeathmatchRow>, items: &ItemTable) -> Result<Self, ContentError> {
        let mut characters = BTreeMap::new();
        for row in rows {
            let character = read(&row, items).map_err(|(column, problem)| {
                let text = format!(
                    "set {}, job {}, level {}: {problem}",
                    row.set, row.job, row.level
                );
                ContentError::InvalidValue {
                    table: TABLE,
                    column,
                    value: InvalidValue::Text(text),
                }
            })?;
            characters.insert((character.set, character.job, character.level), character);
        }
        Ok(Self { characters })
    }

    /// The characters of `set` with `level`, by job: what a player may choose from.
    pub fn choices(&self, set: i32, level: u8) -> impl Iterator<Item = &PreparedCharacter> {
        self.characters
            .range((set, i32::MIN, u8::MIN)..=(set, i32::MAX, u8::MAX))
            .map(|(_, character)| character)
            .filter(move |character| character.level == level)
    }

    /// The character `job` of `set` with `level`.
    pub fn get(&self, set: i32, job: i32, level: u8) -> Option<&PreparedCharacter> {
        self.characters.get(&(set, job, level))
    }

    /// Every character, by set, job and level.
    pub fn iter(&self) -> impl Iterator<Item = &PreparedCharacter> {
        self.characters.values()
    }

    /// Number of characters.
    pub fn len(&self) -> usize {
        self.characters.len()
    }

    /// `true` if none is loaded.
    pub fn is_empty(&self) -> bool {
        self.characters.is_empty()
    }
}

fn read(
    row: &DeathmatchRow,
    items: &ItemTable,
) -> Result<PreparedCharacter, (&'static str, Problem)> {
    if !row.bags.is_empty() {
        return Err(("bag_slots", Problem::Bags));
    }
    Ok(PreparedCharacter {
        set: row.set,
        job: row.job,
        name: row.name.clone(),
        class: class_of(row.job).ok_or(("job_id", Problem::Job))?,
        level: u8::try_from(row.level)
            .ok()
            .filter(|level| *level > 0)
            .ok_or(("level", Problem::Level))?,
        awake_level: row.awake_level,
        skill_points: row.skill_points,
        strength: row.strength,
        stamina: row.stamina,
        dexterity: row.dexterity,
        intelligence: row.intelligence,
        charisma: row.charisma,
        skill_bar: read_skill_bar(&row.skill_bar).map_err(|p| ("skill_bar_data", p))?,
        inventory: read_items(&row.inventory, items).map_err(|p| ("inventory_slots", p))?,
        equipment: read_items(&row.equipment, items).map_err(|p| ("equipment_slots", p))?,
    })
}

/// The class of a job number: 1xxx warrior, 2xxx rogue, 3xxx mage, 4xxx priest, as the names of the rows
/// say.
fn class_of(job: i32) -> Option<CharacterClass> {
    match job.div_euclid(JOBS_PER_CLASS) {
        1 => Some(CharacterClass::Warrior),
        2 => Some(CharacterClass::Rogue),
        3 => Some(CharacterClass::Mage),
        4 => Some(CharacterClass::Priest),
        _ => None,
    }
}

/// The JSON form of a skill bar.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BarDocument {
    #[serde(rename = "eventSkillBar")]
    shortcuts: Vec<BarEntry>,
}

/// One entry of [`BarDocument`]; `colum` is the client's spelling.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct BarEntry {
    colum: i64,
    slot: i64,
    skill_no: i32,
}

fn read_skill_bar(text: &str) -> Result<Vec<PreparedShortcut>, Problem> {
    let entries: Vec<BarEntry> = match text.strip_prefix("0x") {
        Some(hex) => read_hex_bar(hex)?,
        None => {
            serde_json::from_str::<BarDocument>(text)
                .map_err(|e| Problem::BarForm(e.to_string()))?
                .shortcuts
        }
    };
    let mut places = BTreeSet::new();
    let mut bar = Vec::new();
    for entry in entries {
        let wrong_place = || Problem::BarPlace {
            bar: entry.colum,
            slot: entry.slot,
        };
        let inside = (0..i64::from(SKILLBAR_BARS)).contains(&entry.colum)
            && (0..i64::from(SKILLBAR_SLOTS)).contains(&entry.slot);
        let (Ok(column), Ok(slot)) = (u8::try_from(entry.colum), u8::try_from(entry.slot)) else {
            return Err(wrong_place());
        };
        if !inside || !places.insert((column, slot)) {
            return Err(wrong_place());
        }
        match entry.skill_no {
            0 => {}
            skill if skill < 0 => return Err(Problem::Skill(skill)),
            skill => bar.push(PreparedShortcut {
                bar: column,
                slot,
                skill: MagicId(skill),
            }),
        }
    }
    bar.sort_unstable();
    Ok(bar)
}

fn read_hex_bar(hex: &str) -> Result<Vec<BarEntry>, Problem> {
    let digits: Vec<u8> = hex
        .chars()
        .map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok()))
        .collect::<Option<_>>()
        .ok_or_else(|| Problem::BarForm("a character is no hex digit".to_owned()))?;
    let (pairs, odd) = digits.as_chunks::<2>();
    let bytes: Vec<u8> = pairs.iter().map(|[high, low]| (high << 4) | low).collect();
    let (records, rest) = bytes.as_chunks::<BAR_RECORD_BYTES>();
    if !odd.is_empty() || !rest.is_empty() {
        return Err(Problem::BarForm(format!(
            "{} digits are no whole records",
            digits.len()
        )));
    }
    Ok(records
        .iter()
        .map(|[bar, slot, _, _, a, b, c, d]| BarEntry {
            colum: i64::from(*bar),
            slot: i64::from(*slot),
            skill_no: i32::from_le_bytes([*a, *b, *c, *d]),
        })
        .collect())
}

/// The JSON form of an item list (`InventorySlotInfo`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemDocument {
    slots: Vec<ItemEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ItemEntry {
    item_num: i32,
    amount: u32,
    slot_number: i32,
    duration: i32,
    remaining_rental_time: i32,
    expiration_time: i32,
    ruin: RuneEntries,
    /// Present in every entry and never used (module documentation).
    #[serde(rename = "serialNum")]
    _serial: String,
    #[serde(rename = "bFlag")]
    flag: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuneEntries {
    slot1: RuneEntry,
    slot2: RuneEntry,
    slot3: RuneEntry,
    slot4: RuneEntry,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RuneEntry {
    is_slot_empty: bool,
    is_slot_open: bool,
    slot_type: String,
    slot_value: i32,
}

impl RuneEntry {
    fn read(self) -> Result<PreparedRune, Problem> {
        // The names of `ERuinType` the rows use.
        let kind = match self.slot_type.as_str() {
            "LOCK" => ERuinType::Lock,
            "STRSTAT" => ERuinType::Strstat,
            "HEALTHSTAT" => ERuinType::Healthstat,
            "DEXSTAT" => ERuinType::Dexstat,
            "MPSTAT" => ERuinType::Mpstat,
            "ATTACKBONUS" => ERuinType::Attackbonus,
            _ => return Err(Problem::Rune(self.slot_type)),
        };
        Ok(PreparedRune {
            is_empty: self.is_slot_empty,
            is_open: self.is_slot_open,
            kind,
            value: self.slot_value,
        })
    }
}

fn read_items(text: &str, items: &ItemTable) -> Result<Vec<PreparedItem>, Problem> {
    let document: ItemDocument =
        serde_json::from_str(text).map_err(|e| Problem::ItemForm(e.to_string()))?;
    let mut slots = BTreeSet::new();
    let mut out = Vec::with_capacity(document.slots.len());
    for entry in document.slots {
        let slot = u16::try_from(entry.slot_number)
            .ok()
            .filter(|slot| slots.insert(*slot))
            .ok_or(Problem::ItemPlace(entry.slot_number))?;
        let item = ItemId(entry.item_num);
        if items.get(item).is_none() {
            return Err(Problem::Item(entry.item_num));
        }
        if entry.amount == 0 {
            return Err(Problem::Amount(entry.item_num));
        }
        if (
            entry.remaining_rental_time,
            entry.expiration_time,
            entry.flag,
        ) != (0, 0, 0)
        {
            return Err(Problem::ItemState(entry.item_num));
        }
        out.push(PreparedItem {
            slot,
            item,
            amount: entry.amount,
            duration: entry.duration,
            runes: [
                entry.ruin.slot1.read()?,
                entry.ruin.slot2.read()?,
                entry.ruin.slot3.read()?,
                entry.ruin.slot4.read()?,
            ],
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
