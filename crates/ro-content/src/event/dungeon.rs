//! The dungeons of the client's dungeon window (`content.dungeon`, `dungeon_difficulty`,
//! `dungeon_feature`) and the monsters of their levels (the `dungeonSpawner_C` rows of `content.spawn_point`,
//! Phase 7 Task 11a). Lists of drops and quests are shown by the client itself and are not loaded.

use std::collections::BTreeMap;
use std::time::Duration;

use ro_protocol::enums::EDungeonType;
use ro_util::{NpcId, ZoneId};

use super::{EventProblem, event_error};
use crate::{ContentError, Placement, SpawnPointId};

/// `level_range` of a difficulty nobody can choose.
const NOT_ACTIVE: &str = "NOT ACTIVE";
/// The experience and gold of a difficulty without a bonus text: the normal amount.
const NORMAL_PERCENT: u32 = 100;
const EXPERIENCE_SUFFIX: &str = "% XP Bonus";
const GOLD_SUFFIX: &str = "% Gold Bonus";
/// The `SlotObjeName`s of the switched-off slots that the room itself brings, in the order it brings them:
/// `EventRoom_Dungeon_C` calls `ForceSpawn` on them when the boss before them is dead (RE P9-015,
/// `docs/phase-9/re-p9-015-dungeon-2ndboss-slots.md`): `2ndBoss` in `L_KalebDungeon`, `L_Svaland` and
/// `L_ClanDungeon`, `2ndBoss2` in `L_KalebDungeon`. The order is `guessed` (the bytecode that picks the
/// slot is not traced; the names count up).
pub const HELD_BOSS_SLOTS: [&str; 2] = ["2ndBoss", "2ndBoss2"];

/// Whether the switched-off slot `slot_object_name` is one the room brings ([`HELD_BOSS_SLOTS`]).
pub fn is_held_boss_slot(slot_object_name: &str) -> bool {
    HELD_BOSS_SLOTS.contains(&slot_object_name)
}

/// The feature lists in the order of the difficulties.
const FEATURE_LISTS: [&str; 4] = [
    "EasyDungeonFeatures",
    "HardDungeonFeatures",
    "HellDungeonFeatures",
    "DeathDungeonFeatures",
];

/// `content.dungeon` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DungeonRow {
    /// The zone.
    pub zone: ZoneId,
    /// The name the client shows.
    pub title: String,
    /// The most players alone, in a group, as a clan, as a raid (`EDungeonType` 0 to 3); 0 = this
    /// kind cannot enter.
    pub maximum_players: [i32; 4],
}

/// `content.dungeon_difficulty` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DungeonDifficultyRow {
    /// The zone.
    pub zone: ZoneId,
    /// `EDungeonDifficulty`.
    pub difficulty: i16,
    /// `80-85` or `NOT ACTIVE`.
    pub level_range: String,
}

/// `content.dungeon_feature` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DungeonFeatureRow {
    /// The zone.
    pub zone: ZoneId,
    /// `EasyDungeonFeatures` … `DeathDungeonFeatures`.
    pub feature_list: String,
    /// `160% XP Bonus` or `100% Gold Bonus`.
    pub feature_text: String,
}

/// The rows of the dungeon tables as stored.
#[derive(Debug, Clone, Default)]
pub struct DungeonRows {
    /// `content.dungeon`.
    pub dungeons: Vec<DungeonRow>,
    /// `content.dungeon_difficulty`.
    pub difficulties: Vec<DungeonDifficultyRow>,
    /// `content.dungeon_feature`.
    pub features: Vec<DungeonFeatureRow>,
    /// The `dungeonSpawner_C` points of every level that is switched on, one per entry.
    pub monsters: Vec<DungeonMonster>,
    /// The wave spawners (`EgyptionEventSpawner_C`) that are switched on.
    pub waves: Vec<WaveSpawner>,
}

/// The numbers of a wave spawner (`spawn_point.parameters`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaveTimes {
    /// `NewMonsterSpawnTime`: from wave to wave.
    pub interval: Duration,
    /// `MolaEvery`: a break begins again after this long; zero = there is none.
    pub break_every: Duration,
    /// `MolaSuresi`: how long a break is.
    pub break_length: Duration,
    /// `DoorOpenAfter`: from the entry of a player to the opening of the door.
    pub door_after: Duration,
}

/// A wave spawner.
#[derive(Debug, Clone, PartialEq)]
pub struct WaveSpawner {
    /// The spawner.
    pub point: SpawnPointId,
    /// Its times.
    pub times: WaveTimes,
    /// The rows of its lists, one wave each, in their order.
    pub waves: Vec<DungeonMonster>,
}

impl WaveSpawner {
    /// The waves of `difficulty`.
    pub fn of(&self, difficulty: u8) -> impl Iterator<Item = &DungeonMonster> {
        self.waves
            .iter()
            .filter(move |wave| wave.difficulty.is_none_or(|index| index == difficulty))
    }
}

/// What one slot of a dungeon spawns in one difficulty (`content.spawn_point` and its
/// `spawn_point_entry`): the position in the slot's list is the difficulty (verified, `spawn_point_entry.md`
/// decision 4).
#[derive(Debug, Clone, PartialEq)]
pub struct DungeonMonster {
    /// The slot.
    pub point: SpawnPointId,
    /// Where.
    pub placement: Placement,
    /// Spawn radius around it, cm.
    pub radius_cm: f32,
    /// `IsFinalBoss`: it never spawns by itself.
    pub is_final_boss: bool,
    /// A switched-off slot the room brings once, when the slots before it are dead ([`HELD_BOSS_SLOTS`]).
    pub is_held: bool,
    /// `SlotName` of a slot with `IsSwampMonster`: a source of the poison.
    pub source: Option<String>,
    /// `EDungeonDifficulty`; `None` = every difficulty.
    pub difficulty: Option<u8>,
    /// The monster.
    pub npc: NpcId,
    /// How many.
    pub count: u16,
    /// How long a dead body stays, ms.
    pub corpse_ms: u32,
}

/// One difficulty of a dungeon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DungeonDifficulty {
    /// `EDungeonDifficulty`: 0 normal, 1 hard, 2 hell, 3 death, 4 heroes; the index of the lists in
    /// the dungeon's spawners.
    pub index: u8,
    /// The levels that may enter; `None` = the difficulty is not active.
    pub level_range: Option<(u8, u8)>,
    /// Experience inside, percent of the normal amount (the window's text: `160% XP Bonus`; that 100
    /// means the normal amount is guessed).
    pub exp_percent: u32,
    /// Gold inside, percent of the normal amount.
    pub gold_percent: u32,
}

/// A dungeon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dungeon {
    /// The zone.
    pub zone: ZoneId,
    /// The name the client shows.
    pub title: String,
    maximum_players: [u32; 4],
    /// The difficulties, by index.
    pub difficulties: Vec<DungeonDifficulty>,
}

impl Dungeon {
    /// The most players that enter as `kind`; 0 = this kind cannot enter.
    pub fn maximum_players(&self, kind: EDungeonType) -> u32 {
        let [solo, group, clan, raid] = self.maximum_players;
        match kind {
            EDungeonType::Solo => solo,
            EDungeonType::Group => group,
            EDungeonType::Clan => clan,
            EDungeonType::Raid => raid,
        }
    }

    /// The difficulty with this index.
    pub fn difficulty(&self, index: u8) -> Option<&DungeonDifficulty> {
        self.difficulties.iter().find(|d| d.index == index)
    }
}

/// The dungeons by zone.
#[derive(Debug, Default)]
pub struct DungeonTable {
    dungeons: BTreeMap<ZoneId, Dungeon>,
    /// By level.
    monsters: BTreeMap<String, Vec<DungeonMonster>>,
    /// By level.
    waves: BTreeMap<String, WaveSpawner>,
}

fn level_range(text: &str) -> Result<Option<(u8, u8)>, EventProblem> {
    if text == NOT_ACTIVE {
        return Ok(None);
    }
    text.split_once('-')
        .and_then(|(lowest, highest)| {
            Some((lowest.parse::<u8>().ok()?, highest.parse::<u8>().ok()?))
        })
        .filter(|(lowest, highest)| lowest <= highest)
        .map(Some)
        .ok_or_else(|| EventProblem::LevelRange(text.to_owned()))
}

/// The percent in front of `suffix`.
fn percent(text: &str, suffix: &str) -> Option<u32> {
    let digits = text.strip_suffix(suffix)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

impl DungeonTable {
    pub(crate) fn new(rows: DungeonRows) -> Result<Self, ContentError> {
        let mut dungeons = BTreeMap::new();
        for row in rows.dungeons {
            let mut maximum_players = [0; 4];
            for (target, stored) in maximum_players.iter_mut().zip(row.maximum_players) {
                *target = u32::try_from(stored).map_err(|_| {
                    event_error(
                        "dungeon",
                        format!("zone {}", row.zone.0),
                        EventProblem::OutOfRange {
                            column: "maximum_players",
                            value: i64::from(stored),
                        },
                    )
                })?;
            }
            dungeons.insert(
                row.zone,
                Dungeon {
                    zone: row.zone,
                    title: row.title,
                    maximum_players,
                    difficulties: Vec::new(),
                },
            );
        }
        for row in rows.difficulties {
            let error = |problem| {
                event_error(
                    "dungeon_difficulty",
                    format!("zone {} difficulty {}", row.zone.0, row.difficulty),
                    problem,
                )
            };
            let index = u8::try_from(row.difficulty).map_err(|_| {
                error(EventProblem::OutOfRange {
                    column: "difficulty",
                    value: i64::from(row.difficulty),
                })
            })?;
            let level_range = level_range(&row.level_range).map_err(error)?;
            // The foreign key makes the dungeon exist.
            if let Some(dungeon) = dungeons.get_mut(&row.zone) {
                dungeon.difficulties.push(DungeonDifficulty {
                    index,
                    level_range,
                    exp_percent: NORMAL_PERCENT,
                    gold_percent: NORMAL_PERCENT,
                });
            }
        }
        for row in rows.features {
            let error = |problem| {
                event_error(
                    "dungeon_feature",
                    format!("zone {} {}", row.zone.0, row.feature_list),
                    problem,
                )
            };
            let index = FEATURE_LISTS
                .iter()
                .position(|list| *list == row.feature_list)
                .and_then(|index| u8::try_from(index).ok())
                .ok_or_else(|| {
                    error(EventProblem::UnknownText {
                        column: "feature_list",
                        value: row.feature_list.clone(),
                    })
                })?;
            let experience = percent(&row.feature_text, EXPERIENCE_SUFFIX);
            let gold = percent(&row.feature_text, GOLD_SUFFIX);
            if experience.is_none() && gold.is_none() {
                return Err(error(EventProblem::FeatureText(row.feature_text.clone())));
            }
            let difficulty = dungeons
                .get_mut(&row.zone)
                .and_then(|d| d.difficulties.iter_mut().find(|d| d.index == index));
            if let Some(difficulty) = difficulty {
                difficulty.exp_percent = experience.unwrap_or(difficulty.exp_percent);
                difficulty.gold_percent = gold.unwrap_or(difficulty.gold_percent);
            }
        }
        for dungeon in dungeons.values_mut() {
            dungeon.difficulties.sort_by_key(|d| d.index);
        }
        let mut monsters: BTreeMap<String, Vec<DungeonMonster>> = BTreeMap::new();
        for monster in rows.monsters {
            monsters
                .entry(monster.point.level_path.clone())
                .or_default()
                .push(monster);
        }
        let waves = rows
            .waves
            .into_iter()
            .map(|spawner| (spawner.point.level_path.clone(), spawner))
            .collect();
        Ok(Self {
            dungeons,
            monsters,
            waves,
        })
    }

    /// The dungeon of the zone.
    pub fn dungeon(&self, zone: ZoneId) -> Option<&Dungeon> {
        self.dungeons.get(&zone)
    }

    /// The monsters of `level_path` in `difficulty`, the final boss among them.
    pub fn monsters(
        &self,
        level_path: &str,
        difficulty: u8,
    ) -> impl Iterator<Item = &DungeonMonster> {
        self.monsters
            .get(level_path)
            .into_iter()
            .flatten()
            .filter(move |monster| monster.difficulty.is_none_or(|index| index == difficulty))
    }

    /// The wave spawner of `level_path`; no level has two.
    pub fn waves(&self, level_path: &str) -> Option<&WaveSpawner> {
        self.waves.get(level_path)
    }

    /// Every dungeon, by zone.
    pub fn iter(&self) -> impl Iterator<Item = &Dungeon> {
        self.dungeons.values()
    }

    /// Number of dungeons.
    pub fn len(&self) -> usize {
        self.dungeons.len()
    }

    /// `true` without a dungeon.
    pub fn is_empty(&self) -> bool {
        self.dungeons.is_empty()
    }
}
