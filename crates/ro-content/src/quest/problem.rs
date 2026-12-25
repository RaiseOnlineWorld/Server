//! Broken quest data (Phase 5 Task 2): every reason a quest cannot work, and the few known mistakes
//! of the official data that the server starts with anyway. Any other broken quest stops the boot
//! with the full list.

use std::fmt;

use ro_util::{ItemId, NpcId, QuestId};

/// Why a quest cannot work with the content that is loaded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuestProblem {
    /// Nothing to kill and nothing to bring.
    #[error("it has no task")]
    NoTask,
    /// Both kinds of task: the server counts one kind per quest.
    #[error("it has kill tasks and bring tasks")]
    KillAndBring,
    /// More kill tasks than the progress has counters.
    #[error("it has {0} kill tasks, but the progress counts 5")]
    TooManyKillTasks(usize),
    /// The task numbers do not run from 0 without a gap.
    #[error("its task numbers are {0:?}, not 0, 1, 2 …")]
    TaskNumbers(Vec<i16>),
    /// A kill task with six empty target columns.
    #[error("kill task {task} names no target")]
    NoTarget {
        /// `task_number`.
        task: i16,
    },
    /// A kill task that names one target twice.
    #[error("kill task {task} names a target twice")]
    RepeatedTarget {
        /// `task_number`.
        task: i16,
    },
    /// A task that would be finished from the start.
    #[error("task {task} asks for {count}")]
    Count {
        /// `task_number`.
        task: i16,
        /// `number_of_kills` or `amount_to_bring`.
        count: i32,
    },
    /// A kill target without a `content.npc_template` row.
    #[error("kill task {task} names monster {}, which does not exist", .npc.0)]
    UnknownMonster {
        /// `task_number`.
        task: i16,
        /// The number it names.
        npc: NpcId,
    },
    /// A bring item without a `content.item` row.
    #[error("bring task {task} names item {}, which does not exist", .item.0)]
    UnknownBringItem {
        /// `task_number`.
        task: i16,
        /// The number it names.
        item: ItemId,
    },
    /// A reward without a `content.item` row.
    #[error("reward {reward} names item {}, which does not exist", .item.0)]
    UnknownRewardItem {
        /// `reward_number`.
        reward: i16,
        /// The number it names.
        item: ItemId,
    },
    /// The reward numbers do not run from 0 without a gap: the client names a chosen reward by its
    /// place.
    #[error("its reward numbers are {0:?}, not 0, 1, 2 …")]
    RewardNumbers(Vec<i16>),
    /// A required piece of equipment without a `content.item` row.
    #[error("it requires item {}, which does not exist", .item.0)]
    UnknownRequiredItem {
        /// The number it names.
        item: ItemId,
    },
    /// The quests that must be finished first lead back to one of them, so none can ever start.
    #[error("the quests before it run in a circle: {}", numbers(.0))]
    Circle(Vec<QuestId>),
    /// Its path is no quest path, so it has no key for the scripts.
    #[error("its path {0:?} gives no key")]
    Path(String),
    /// An active registration names a quest without a `content.quest` row.
    #[error("registration {0} is active, but the quest has no data")]
    RegistrationWithoutQuest(i32),
}

fn numbers(quests: &[QuestId]) -> String {
    let numbers: Vec<String> = quests.iter().map(|quest| quest.0.to_string()).collect();
    numbers.join(" → ")
}

/// A quest and what is wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenQuest {
    /// The quest.
    pub quest: QuestId,
    /// Its key, or its path when it has none.
    pub key: String,
    /// What is wrong.
    pub problem: QuestProblem,
}

impl fmt::Display for BrokenQuest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "quest {} ({}): {}", self.quest.0, self.key, self.problem)
    }
}

/// Every broken quest of a load ([`crate::ContentError::Quests`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenQuests(pub Vec<BrokenQuest>);

impl fmt::Display for BrokenQuests {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, broken) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }
            write!(f, "{broken}")?;
        }
        Ok(())
    }
}

/// What the server does with a known mistake of the official data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Treatment {
    /// The quest is loaded and never offered: it cannot be finished.
    NeverOffered,
    /// The unknown monster is left out of its task; the task's other targets still count.
    LeaveTargetOut,
}

/// A known mistake of the official data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KnownError {
    /// The quest's key: our numbers are given by the import, the key is Rise's own.
    pub(crate) key: &'static str,
    /// The mistake. It must be the same one: a new mistake in the same quest stops the boot.
    pub(crate) problem: QuestProblem,
    /// What the server does with it.
    pub(crate) treatment: Treatment,
}

/// The gap row that holds the known mistakes.
pub const KNOWN_ERRORS_GAP: &str = "G-P5-07";

/// The mistakes in the quests of build 2026-12-04 (gap G-P5-07).
///
/// - `Buy_a_weapon` asks for item 120110001. The build has the base 120110000 without that grade.
///   No NPC offers the quest.
/// - Hagard's `SweepingMythicalCreatures` asks for one of four Medusas, and 900554 is one digit too
///   long: Haddar's copy of the quest names 90054. The other three are right, so it can be finished.
pub(crate) static KNOWN_ERRORS: [KnownError; 2] = [
    KnownError {
        key: "DorionQuest/Toplama/Buy_a_weapon",
        problem: QuestProblem::UnknownBringItem {
            task: 0,
            item: ItemId(120_110_001),
        },
        treatment: Treatment::NeverOffered,
    },
    KnownError {
        key: "Haggard/85Quest/Kesme/SweepingMythicalCreatures",
        problem: QuestProblem::UnknownMonster {
            task: 0,
            npc: NpcId(900_554),
        },
        treatment: Treatment::LeaveTargetOut,
    },
];

/// The treatment of `broken`, if it is a known mistake.
pub(crate) fn known(broken: &BrokenQuest) -> Option<Treatment> {
    KNOWN_ERRORS
        .iter()
        .find(|known| known.key == broken.key && known.problem == broken.problem)
        .map(|known| known.treatment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_names_every_quest_and_reason() {
        let list = BrokenQuests(vec![
            BrokenQuest {
                quest: QuestId(7),
                key: "Haddar/A".to_owned(),
                problem: QuestProblem::UnknownRewardItem {
                    reward: 2,
                    item: ItemId(5),
                },
            },
            BrokenQuest {
                quest: QuestId(9),
                key: "Haddar/B".to_owned(),
                problem: QuestProblem::Circle(vec![QuestId(9), QuestId(8), QuestId(9)]),
            },
        ]);
        assert_eq!(
            list.to_string(),
            "quest 7 (Haddar/A): reward 2 names item 5, which does not exist; \
             quest 9 (Haddar/B): the quests before it run in a circle: 9 → 8 → 9"
        );
        assert_eq!(
            QuestProblem::UnknownRequiredItem { item: ItemId(4) }.to_string(),
            "it requires item 4, which does not exist"
        );
    }

    #[test]
    fn only_the_same_mistake_of_the_same_quest_is_known() {
        let mut broken = BrokenQuest {
            quest: QuestId(281),
            key: "DorionQuest/Toplama/Buy_a_weapon".to_owned(),
            problem: QuestProblem::UnknownBringItem {
                task: 0,
                item: ItemId(120_110_001),
            },
        };
        assert_eq!(known(&broken), Some(Treatment::NeverOffered));
        broken.problem = QuestProblem::NoTask;
        assert_eq!(known(&broken), None);
        broken.problem = KNOWN_ERRORS[0].problem.clone();
        broken.key = "DorionQuest/Toplama/Buy_a_shield".to_owned();
        assert_eq!(known(&broken), None);
    }
}
