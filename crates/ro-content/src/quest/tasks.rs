//! The tasks of a quest (`content.quest_kill_task`, `content.quest_bring_task`): what must be killed
//! or brought, and the rules a task must keep so that the server can count it.

use ro_util::{ItemId, NpcId};

use super::problem::QuestProblem;
use crate::Nation;

/// The most kill tasks of a quest: the progress has the five counters `task1` … `task5`.
pub const MAXIMUM_KILL_TASKS: usize = 5;

/// The place of a kill task in its quest, from 0 (`task_number`): its counter is column
/// `task<n + 1>` of `game.quest_progress`. Always below [`MAXIMUM_KILL_TASKS`] in a loaded quest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskIndex(pub u8);

/// What a kill task counts. The stored values 1 and 2 are players, every other one is a monster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KillTarget {
    /// A monster template.
    Monster(NpcId),
    /// A player of Lunaskar (nation 1, `Nation::Karus`).
    LunaskarPlayer,
    /// A player of Protean (nation 2, `Nation::Elmorad`).
    ProteanPlayer,
}

impl KillTarget {
    /// Reads a stored `*_character_to_kill_id`; `None` for 0 (the column names no target).
    pub fn from_stored(value: i32) -> Option<Self> {
        match value {
            0 => None,
            1 => Some(Self::LunaskarPlayer),
            2 => Some(Self::ProteanPlayer),
            npc => Some(Self::Monster(NpcId(npc))),
        }
    }

    /// The target a killed player of `nation` is; `None` for the two values that are no nation of a
    /// player.
    pub fn player_of(nation: Nation) -> Option<Self> {
        match nation {
            Nation::Karus => Some(Self::LunaskarPlayer),
            Nation::Elmorad => Some(Self::ProteanPlayer),
            _ => None,
        }
    }
}

/// `is_hour_limited` with its two hours, as stored. Read as whole hours of the server's zone, the last one
/// included ([`Self::holds`], `guessed`: `quest_kill_task.md` question 1; the official note for the two
/// Ramadan quests that have one says 01:00 to 07:59, `docs/research/web/2026-12-22-quests.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawHourWindow {
    /// `minimum_hour_limit`.
    pub minimum: i32,
    /// `maximum_hour_limit`.
    pub maximum: i32,
}

impl RawHourWindow {
    /// Whether a kill in the hour `hour` (0 to 23) counts. A window whose end lies before its start runs over
    /// midnight.
    pub fn holds(&self, hour: u8) -> bool {
        let hour = i32::from(hour);
        if self.minimum <= self.maximum {
            (self.minimum..=self.maximum).contains(&hour)
        } else {
            hour >= self.minimum || hour <= self.maximum
        }
    }
}

/// One kill task: a kill of any of its targets counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillTask {
    /// The targets, in column order, without the empty columns; never empty in a loaded quest.
    pub targets: Vec<KillTarget>,
    /// `number_of_kills`: the client asks for this count whatever class and weapon the player has
    /// (0x14573D370); the four class counts are not loaded.
    pub kills: i32,
    /// The hours in which a kill counts, if the task is limited to some.
    pub hours: Option<RawHourWindow>,
    /// `quest_kill_task_slot`: the slots the slot teleport chooses from, by `SlotName` of the level's
    /// `BP_SpawnerSlot_C` actors ([`crate::SpawnTable::named_slots`]).
    pub slot_names: Vec<String>,
}

/// One bring task: the items are looked for in the bag and taken at the turn-in, so nothing is
/// counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BringTask {
    /// `item_id`: the full item number.
    pub item: ItemId,
    /// `amount_to_bring`.
    pub amount: u32,
    /// `quest_bring_task_slot`, as [`KillTask::slot_names`]; the two empty names of the data are left
    /// out.
    pub slot_names: Vec<String>,
}

/// The tasks of a quest: either kinds, never both, never none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestTasks {
    /// At most [`MAXIMUM_KILL_TASKS`], in `task_number` order.
    Kill(Vec<KillTask>),
    /// In `task_number` order (up to 11 in build 2026-12-04).
    Bring(Vec<BringTask>),
}

/// A `content.quest_kill_task` row as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillTaskRow {
    /// `task_number`.
    pub number: i16,
    /// The six target columns in order.
    pub targets: [i32; 6],
    /// `number_of_kills`.
    pub kills: i32,
    /// `minimum_hour_limit` and `maximum_hour_limit` of a row with `is_hour_limited`.
    pub hours: Option<RawHourWindow>,
    /// The slot names of the task in `slot_number` order.
    pub slot_names: Vec<String>,
}

/// A `content.quest_bring_task` row as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BringTaskRow {
    /// `task_number`.
    pub number: i16,
    /// `item_id`.
    pub item: i32,
    /// `amount_to_bring`.
    pub amount: i32,
    /// The slot names of the task in `slot_number` order.
    pub slot_names: Vec<String>,
}

impl QuestTasks {
    /// The tasks of one quest from its rows, which must be in `task_number` order. Refused, with
    /// every reason: no task or both kinds, a sixth kill task (it has no counter), numbers that do not
    /// run from 0 without a gap (a counter would belong to no task), a task without a target or with
    /// the same target twice, and a count below 1 (it would be finished from the start).
    pub fn from_rows(
        kill: Vec<KillTaskRow>,
        bring: Vec<BringTaskRow>,
    ) -> Result<Self, Vec<QuestProblem>> {
        let numbers: Vec<i16> = if bring.is_empty() {
            kill.iter().map(|row| row.number).collect()
        } else {
            bring.iter().map(|row| row.number).collect()
        };
        let mut problems = Vec::new();
        match (kill.is_empty(), bring.is_empty()) {
            (true, true) => return Err(vec![QuestProblem::NoTask]),
            (false, false) => return Err(vec![QuestProblem::KillAndBring]),
            _ => {}
        }
        if kill.len() > MAXIMUM_KILL_TASKS {
            problems.push(QuestProblem::TooManyKillTasks(kill.len()));
        }
        if !(0_i16..).zip(&numbers).all(|(place, n)| place == *n) {
            problems.push(QuestProblem::TaskNumbers(numbers));
        }
        let tasks = if bring.is_empty() {
            Self::Kill(
                kill.into_iter()
                    .map(|row| kill_task(row, &mut problems))
                    .collect(),
            )
        } else {
            Self::Bring(
                bring
                    .into_iter()
                    .map(|row| bring_task(row, &mut problems))
                    .collect(),
            )
        };
        if problems.is_empty() {
            Ok(tasks)
        } else {
            Err(problems)
        }
    }

    /// The kill tasks with their places; empty for a bring quest.
    pub fn kill_tasks(&self) -> impl Iterator<Item = (TaskIndex, &KillTask)> {
        let tasks: &[KillTask] = match self {
            Self::Kill(tasks) => tasks,
            Self::Bring(_) => &[],
        };
        (0_u8..).map(TaskIndex).zip(tasks)
    }

    /// The bring tasks; empty for a kill quest.
    pub fn bring_tasks(&self) -> &[BringTask] {
        match self {
            Self::Kill(_) => &[],
            Self::Bring(tasks) => tasks,
        }
    }
}

fn kill_task(row: KillTaskRow, problems: &mut Vec<QuestProblem>) -> KillTask {
    let targets: Vec<KillTarget> = row
        .targets
        .into_iter()
        .filter_map(KillTarget::from_stored)
        .collect();
    if targets.is_empty() {
        problems.push(QuestProblem::NoTarget { task: row.number });
    }
    let distinct: std::collections::BTreeSet<&KillTarget> = targets.iter().collect();
    if distinct.len() != targets.len() {
        problems.push(QuestProblem::RepeatedTarget { task: row.number });
    }
    if row.kills < 1 {
        problems.push(QuestProblem::Count {
            task: row.number,
            count: row.kills,
        });
    }
    KillTask {
        targets,
        kills: row.kills,
        hours: row.hours,
        slot_names: row.slot_names,
    }
}

fn bring_task(row: BringTaskRow, problems: &mut Vec<QuestProblem>) -> BringTask {
    let amount = u32::try_from(row.amount).unwrap_or(0);
    if amount == 0 {
        problems.push(QuestProblem::Count {
            task: row.number,
            count: row.amount,
        });
    }
    BringTask {
        item: ItemId(row.item),
        amount,
        slot_names: row
            .slot_names
            .into_iter()
            .filter(|name| !name.trim().is_empty())
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kill(number: i16, targets: [i32; 6], kills: i32) -> KillTaskRow {
        KillTaskRow {
            number,
            targets,
            kills,
            hours: None,
            slot_names: Vec::new(),
        }
    }

    fn bring(number: i16, amount: i32) -> BringTaskRow {
        BringTaskRow {
            number,
            item: 389_020_000,
            amount,
            slot_names: vec!["HornedBear_7".to_owned(), String::new()],
        }
    }

    #[test]
    fn targets_one_and_two_are_players() {
        assert_eq!(KillTarget::from_stored(0), None);
        assert_eq!(KillTarget::from_stored(1), Some(KillTarget::LunaskarPlayer));
        assert_eq!(KillTarget::from_stored(2), Some(KillTarget::ProteanPlayer));
        assert_eq!(
            KillTarget::from_stored(3),
            Some(KillTarget::Monster(NpcId(3)))
        );
        assert_eq!(
            KillTarget::player_of(Nation::Karus),
            Some(KillTarget::LunaskarPlayer)
        );
        assert_eq!(
            KillTarget::player_of(Nation::Elmorad),
            Some(KillTarget::ProteanPlayer)
        );
        assert_eq!(KillTarget::player_of(Nation::All), None);
        assert_eq!(KillTarget::player_of(Nation::None), None);
    }

    #[test]
    fn an_hour_window_holds_both_its_ends() {
        let window = |minimum, maximum| RawHourWindow { minimum, maximum };
        let held = |window: RawHourWindow| -> Vec<u8> {
            (0..24).filter(|hour| window.holds(*hour)).collect()
        };
        assert_eq!(held(window(1, 6)), [1, 2, 3, 4, 5, 6]);
        assert_eq!(held(window(22, 1)), [0, 1, 22, 23]);
        assert_eq!(held(window(5, 5)), [5]);
    }

    #[test]
    fn a_quest_has_kill_or_bring_tasks_never_both() {
        let one = kill(0, [70033, 0, 0, 0, 0, 0], 5);
        assert_eq!(
            QuestTasks::from_rows(vec![one.clone()], vec![bring(0, 1)]),
            Err(vec![QuestProblem::KillAndBring])
        );
        assert_eq!(
            QuestTasks::from_rows(Vec::new(), Vec::new()),
            Err(vec![QuestProblem::NoTask])
        );
        let tasks = QuestTasks::from_rows(vec![one], Vec::new()).unwrap();
        assert_eq!(tasks.kill_tasks().count(), 1);
        assert_eq!(tasks.bring_tasks(), []);
        let tasks = QuestTasks::from_rows(Vec::new(), vec![bring(0, 3)]).unwrap();
        assert_eq!(tasks.kill_tasks().count(), 0);
        assert_eq!(
            tasks.bring_tasks(),
            [BringTask {
                item: ItemId(389_020_000),
                amount: 3,
                slot_names: vec!["HornedBear_7".to_owned()],
            }]
        );
    }

    #[test]
    fn every_target_of_a_task_is_kept_in_order() {
        let row = kill(0, [90055, 90052, 90053, 0, 2, 0], 1);
        let tasks = QuestTasks::from_rows(vec![row], Vec::new()).unwrap();
        let (index, task) = tasks.kill_tasks().next().unwrap();
        assert_eq!(index, TaskIndex(0));
        assert_eq!(
            task.targets,
            [
                KillTarget::Monster(NpcId(90055)),
                KillTarget::Monster(NpcId(90052)),
                KillTarget::Monster(NpcId(90053)),
                KillTarget::ProteanPlayer,
            ]
        );
    }

    #[test]
    fn a_task_that_cannot_be_counted_is_refused_with_every_reason() {
        let target = [70033, 0, 0, 0, 0, 0];
        assert_eq!(
            QuestTasks::from_rows(
                vec![kill(0, [0; 6], 5), kill(1, target, 0), kill(3, target, -1)],
                Vec::new()
            ),
            Err(vec![
                QuestProblem::TaskNumbers(vec![0, 1, 3]),
                QuestProblem::NoTarget { task: 0 },
                QuestProblem::Count { task: 1, count: 0 },
                QuestProblem::Count { task: 3, count: -1 },
            ])
        );
        assert_eq!(
            QuestTasks::from_rows(vec![kill(0, [7, 7, 0, 0, 0, 0], 1)], Vec::new()),
            Err(vec![QuestProblem::RepeatedTarget { task: 0 }])
        );
        assert_eq!(
            QuestTasks::from_rows(Vec::new(), vec![bring(0, 0)]),
            Err(vec![QuestProblem::Count { task: 0, count: 0 }])
        );
    }

    #[test]
    fn a_sixth_kill_task_has_no_counter() {
        let rows = |n: i16| (0..n).map(|i| kill(i, [70033, 0, 0, 0, 0, 0], 1)).collect();
        let tasks = QuestTasks::from_rows(rows(5), Vec::new()).unwrap();
        assert_eq!(
            tasks.kill_tasks().last().map(|(index, _)| index),
            Some(TaskIndex(4))
        );
        assert_eq!(
            QuestTasks::from_rows(rows(6), Vec::new()),
            Err(vec![QuestProblem::TooManyKillTasks(6)])
        );
        // Bring tasks have no counter, so eleven of them are fine.
        let rows = (0..11).map(|i| bring(i, 1)).collect();
        assert_eq!(
            QuestTasks::from_rows(Vec::new(), rows)
                .unwrap()
                .bring_tasks()
                .len(),
            11
        );
    }
}
